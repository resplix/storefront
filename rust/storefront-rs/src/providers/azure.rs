/// Azure Blob Storage native provider (azure_storage_blob 1.1.0, azure_identity 1.0.0).
///
/// Uses the official Azure SDK v1.x with per-request clients:
/// - `BlobClient`: single-blob operations (upload, download, delete, get_properties, set_tier)
/// - `BlockBlobClient`: block-level operations (stage_block, commit_block_list)
/// - `BlobContainerClient`: container-level listing
///
/// SDK v1.x notes:
/// - Client constructors take a fully-qualified `Url` (container + blob baked in),
///   a `Option<Arc<dyn TokenCredential>>`, and an options struct.
/// - Range downloads use the typed `HttpRange` (not a raw `bytes=start-end` string).
/// - Response bodies are accessed via `.body` (not `.into_body()`).
/// - `upload()` takes only `(body, options)` — overwrite and content-length are
///   configured via `BlobClientUploadOptions`, and the body carries its own length.

use std::sync::Arc;

use async_trait::async_trait;
use azure_core::credentials::TokenCredential;
use azure_core::http::{RequestContent, Url};
use azure_identity::DeveloperToolsCredential;
use azure_storage_blob::{
    BlobClient, BlobClientOptions, BlobContainerClient, BlobContainerClientOptions,
};
use azure_storage_blob::clients::{BlockBlobClient, BlockBlobClientOptions};
use azure_storage_blob::models::{
    AccessTier, BlobClientGetPropertiesResultHeaders,
    BlobClientSetTierOptions, RehydratePriority,
    BlockBlobClientStageBlockOptions, BlockBlobClientCommitBlockListOptions,
    BlockLookupList, HttpRange,
};
use chrono::{DateTime, Utc};
use futures::TryStreamExt;
use tokio::io::{AsyncRead, AsyncReadExt};

use crate::error::{Error, Result};
use crate::lifecycle::{
    CopyRequest, ObjectInfo, ObjectMetadata, RestoreState, RestoreStatus, StorageTier,
};
use crate::pipeline::{MultipartSink, MultipartUploadId, MultipartPart};
use super::{ProviderCapabilities, ProviderClass, StorageProvider};
use bytes::Bytes;


/// The concrete credential type returned by `DeveloperToolsCredential::new()`.
/// Cloned cheaply into per-request clients; coerced to `Arc<dyn TokenCredential>`
/// at the SDK boundary.
type AzureCredential = Arc<DeveloperToolsCredential>;

#[derive(Debug, Clone)]
pub struct AzureProviderOptions {
    pub container: String,
    pub account_name: Option<String>,
    pub endpoint: Option<String>,
}

#[derive(Clone)]
pub struct AzureProvider {
    endpoint: String,
    container: String,
    credential: AzureCredential,
}

impl AzureProvider {
    pub async fn new(opts: AzureProviderOptions) -> Result<Self> {
        let endpoint = match (opts.endpoint, opts.account_name) {
            (Some(ep), _) => ep,
            (None, Some(account)) => format!("https://{account}.blob.core.windows.net/"),
            (None, None) => {
                return Err(Error::Config(
                    "azure requires config.endpoint or credentials.account_name".to_string(),
                ))
            }
        };

        // azure_identity 1.0: `DeveloperToolsCredential::new(None)` returns `Result<Arc<Self>>`.
        let credential =
            DeveloperToolsCredential::new(None)
                .map_err(|e| Error::Config(format!("azure credential init failed: {e}")))?;

        Ok(Self { endpoint, container: opts.container, credential })
    }

    /// Parse the account-level endpoint into a `Url`.
    /// Used as a base for building blob and container URLs.
    fn endpoint_url(&self) -> Result<Url> {
        Url::parse(&self.endpoint)
            .map_err(|e| Error::Config(format!("invalid azure endpoint '{}': {e}", self.endpoint)))
    }

    /// Coerce the concrete credential into the trait object the v1.x constructors expect.
    fn token_credential(&self) -> Arc<dyn TokenCredential> {
        self.credential.clone() as Arc<dyn TokenCredential>
    }

    /// Build and parse the full blob URL: `{endpoint}/{container}/{path}`.
    fn blob_endpoint_url(&self, container: &str, path: &str) -> Result<Url> {
        let full = self.blob_url(container, path);
        Url::parse(&full)
            .map_err(|e| Error::Config(format!("invalid azure blob url '{full}': {e}")))
    }

    /// Build and parse the container URL: `{endpoint}/{container}`.
    fn container_endpoint_url(&self, container: &str) -> Result<Url> {
        let full = format!("{}/{}", self.endpoint.trim_end_matches('/'), container);
        Url::parse(&full)
            .map_err(|e| Error::Config(format!("invalid azure container url '{full}': {e}")))
    }

    /// Construct a `BlobClient` for a single blob.
    /// v1.1.0: `new(endpoint: Url, credential: Option<Arc<dyn TokenCredential>>, options: Option<BlobClientOptions>)`
    /// The container and blob name are part of the endpoint URL.
    fn blob_client(&self, container: &str, path: &str) -> Result<BlobClient> {
        BlobClient::new(
            self.blob_endpoint_url(container, path)?,
            Some(self.token_credential()),
            Some(BlobClientOptions::default()),
        )
        .map_err(|e| Error::Provider(format!("azure blob client init failed: {e}")))
    }

    /// Construct a `BlockBlobClient` for block-level staging and commit.
    /// v1.1.0: `new(endpoint: Url, credential: Option<Arc<dyn TokenCredential>>, options: Option<BlockBlobClientOptions>)`
    fn block_blob_client(&self, container: &str, path: &str) -> Result<BlockBlobClient> {
        BlockBlobClient::new(
            self.blob_endpoint_url(container, path)?,
            Some(self.token_credential()),
            Some(BlockBlobClientOptions::default()),
        )
        .map_err(|e| Error::Provider(format!("azure block blob client init failed: {e}")))
    }

    /// Construct a `BlobContainerClient` for container-level listing.
    /// v1.1.0: `new(endpoint: Url, credential: Option<Arc<dyn TokenCredential>>, options: Option<BlobContainerClientOptions>)`
    #[allow(dead_code)]
    fn container_client(&self, container: &str) -> Result<BlobContainerClient> {
        BlobContainerClient::new(
            self.container_endpoint_url(container)?,
            Some(self.token_credential()),
            Some(BlobContainerClientOptions::default()),
        )
        .map_err(|e| Error::Provider(format!("azure container client init failed: {e}")))
    }

    fn current_blob_client(&self, path: &str) -> Result<BlobClient> {
        self.blob_client(&self.container, path)
    }

    fn current_block_blob_client(&self, path: &str) -> Result<BlockBlobClient> {
        self.block_blob_client(&self.container, path)
    }

    /// Compose the account endpoint, container, and blob path into a URL string.
    fn blob_url(&self, container: &str, path: &str) -> String {
        format!(
            "{}/{}/{}",
            self.endpoint.trim_end_matches('/'),
            container,
            path
        )
    }

    fn tier_to_access_tier(tier: &StorageTier) -> AccessTier {
        match tier {
            StorageTier::Hot => AccessTier::Hot,
            StorageTier::Warm => AccessTier::Cool,
            StorageTier::Cold => AccessTier::Cold,
            StorageTier::Archive => AccessTier::Archive,
        }
    }

    fn access_tier_label(tier: Option<AccessTier>) -> Option<String> {
        tier.map(|v| format!("{v:?}").to_ascii_uppercase())
    }

    fn access_tier_name(tier: Option<AccessTier>) -> String {
        tier.map(|v| format!("{v:?}").to_ascii_lowercase())
            .unwrap_or_else(|| "unknown".to_string())
    }
}

#[async_trait]
impl StorageProvider for AzureProvider {
    async fn upload(
        &self,
        path: &str,
        mut data: Box<dyn AsyncRead + Send + Sync + Unpin + 'static>,
        _content_length: Option<u64>,
    ) -> Result<String> {
        let mut buf = Vec::new();
        data.read_to_end(&mut buf)
            .await
            .map_err(|e| Error::Provider(format!("azure read failed: {e}")))?;

        // v1.1.0: `upload(body, options)`. The body carries its own length;
        // overwrite semantics are governed by `BlobClientUploadOptions`
        // (defaults are suitable for our "replace on upload" behavior).
        self.current_blob_client(path)?
            .upload(RequestContent::from(buf), None)
            .await
            .map_err(|e| Error::Provider(format!("azure upload failed: {e}")))?;

        Ok(path.to_string())
    }

    async fn upload_multi_part(
        &self,
        path: &str,
        mut data: Box<dyn AsyncRead + Send + Sync + Unpin + 'static>,
        part_size_mb: u64,
    ) -> Result<String> {
        let part_size = part_size_mb.max(1).saturating_mul(1024 * 1024) as usize;
        let upload = MultipartSink::begin(self, path).await?;
        let mut parts = Vec::new();
        let result = async {
            let mut part_number = 1u32;
            loop {
                let mut buf = vec![0; part_size];
                let mut filled = 0;
                while filled < part_size {
                    let n = data.read(&mut buf[filled..]).await
                        .map_err(|e| Error::Provider(format!("azure multipart read failed: {e}")))?;
                    if n == 0 { break; }
                    filled += n;
                }
                if filled == 0 { break; }
                buf.truncate(filled);
                parts.push(MultipartSink::upload_part(self, &upload, part_number, Arc::from(buf)).await?);
                part_number += 1;
                if filled < part_size { break; }
            }
            MultipartSink::commit(self, &upload, parts).await?;
            Ok(path.to_string())
        }.await;
        if result.is_err() { let _ = MultipartSink::abort(self, &upload).await; }
        result
    }

    async fn fetch_range(
        &self,
        path: &str,
        range: crate::providers::ByteRange,
    ) -> Result<Bytes> {
        let start = range.start as u64;
        // `ByteRange.end` is exclusive; Azure's `HttpRange::new(offset, length)`
        // wants an offset and a byte count.
        let length = (range.end as u64).saturating_sub(start);

        // v1.x: range is an `HttpRange`, not a raw `bytes=start-end` string.
        let download_options = azure_storage_blob::models::BlobClientDownloadOptions {
            range: Some(HttpRange::new(start, length)),
            ..Default::default()
        };

        let response = self
            .current_blob_client(path)?
            .download(Some(download_options))
            .await
            .map_err(|err| Error::Provider(format!("range fetch failed: {}", err)))?;

        // v1.x: the response body is a field, not an `into_body()` method.
        let data = response
            .body
            .collect()
            .await
            .map_err(|err| Error::Provider(format!("range body read failed: {}", err)))?;

        Ok(data)
    }

    async fn download(&self, path: &str) -> Result<Box<dyn AsyncRead + Send + Unpin>> {
        let response = self
            .current_blob_client(path)?
            .download(None)
            .await
            .map_err(|e| Error::Provider(format!("azure download failed: {e}")))?;

        // v1.x: `response.body.collect()` yields `bytes::Bytes`.
        let body: bytes::Bytes = response
            .body
            .collect()
            .await
            .map_err(|e| Error::Provider(format!("azure body collect failed: {e}")))?;

        Ok(Box::new(std::io::Cursor::new(body)))
    }

    async fn delete(&self, path: &str) -> Result<()> {
        self.current_blob_client(path)?
            .delete(None)
            .await
            .map_err(|e| Error::Provider(format!("azure delete failed: {e}")))?;
        Ok(())
    }

    async fn exists(&self, path: &str) -> Result<bool> {
        self.current_blob_client(path)?
            .exists()
            .await
            .map_err(|e| Error::Provider(format!("azure exists check failed: {e}")))
    }

    async fn list(&self, prefix: Option<&str>) -> Result<Vec<ObjectInfo>> {
        let client = self.container_client(&self.container)?;
        let options = azure_storage_blob::models::BlobContainerClientListBlobsOptions {
            prefix: prefix.map(str::to_owned),
            ..Default::default()
        };
        let mut pager = client.list_blobs(Some(options))
            .map_err(|e| Error::Provider(format!("azure list request failed: {e}")))?;
        let mut objects = Vec::new();
        while let Some(item) = pager.try_next().await
            .map_err(|e| Error::Provider(format!("azure list response failed: {e}")))? {
            let Some(path) = item.name else { continue };
            let properties = item.properties;
            let size_bytes = properties.as_ref()
                .and_then(|p| p.content_length)
                .unwrap_or_default()
                .max(0) as u64;
            let etag = properties.as_ref().and_then(|p| p.etag.as_ref()).map(ToString::to_string);
            let last_modified = properties.as_ref().and_then(|p| p.last_modified)
                .and_then(|time| DateTime::<Utc>::from_timestamp(time.unix_timestamp(), time.nanosecond()));
            objects.push(ObjectInfo {
                path,
                size_bytes,
                last_modified,
                etag,
                storage_class: None,
            });
        }
        Ok(objects)
    }

    async fn stat(&self, path: &str) -> Result<ObjectMetadata> {
        // get_properties returns a Response with header-accessor methods
        // provided by the BlobClientGetPropertiesResultHeaders trait.
        let response = self
            .current_blob_client(path)?
            .get_properties(None)
            .await
            .map_err(|e| Error::Provider(format!("azure stat failed: {e}")))?;

        let size_bytes: u64 = response
            .content_length()
            .ok()
            .flatten()
            .unwrap_or_default();

        let last_modified: Option<DateTime<Utc>> = response
            .last_modified()
            .ok()
            .flatten()
            .and_then(|odt| {
                DateTime::<Utc>::from_timestamp(odt.unix_timestamp(), odt.nanosecond())
            });

        let etag: Option<String> = response
            .etag()
            .ok()
            .flatten()
            .map(|e| e.to_string());

        // access_tier() returns Result<Option<String>, _> (raw header).
        let tier_str: Option<String> = response.access_tier().ok().flatten();
        let access_tier: Option<AccessTier> = tier_str.as_deref().and_then(str_to_access_tier);

        Ok(ObjectMetadata {
            path: path.to_string(),
            size_bytes,
            last_modified,
            etag,
            storage_class: Self::access_tier_label(access_tier),
            metadata: std::collections::HashMap::new(),
        })
    }

    async fn copy(&self, request: CopyRequest) -> Result<()> {
        let src_container = request.source_bucket.as_deref().unwrap_or(&self.container);
        let dst_container = request.destination_bucket.as_deref().unwrap_or(&self.container);

        // Same-blob tier change shortcut
        if request.from_path == request.to_path
            && src_container == dst_container
            && request.storage_tier.is_some()
        {
            self.current_blob_client(&request.to_path)?
                .set_tier(
                    Self::tier_to_access_tier(request.storage_tier.as_ref().unwrap()),
                    None,
                )
                .await
                .map_err(|e| Error::Provider(format!("azure tier transition failed: {e}")))?;
            return Ok(());
        }

        let destination = self.blob_client(dst_container, &request.to_path)?;
        let source_url = self.blob_url(src_container, &request.from_path);

        destination
            .block_blob_client()
            .upload_blob_from_url(source_url, None)
            .await
            .map_err(|e| Error::Provider(format!("azure copy failed: {e}")))?;

        if let Some(tier) = request.storage_tier.as_ref() {
            destination
                .set_tier(Self::tier_to_access_tier(tier), None)
                .await
                .map_err(|e| {
                    Error::Provider(format!("azure destination tier update failed: {e}"))
                })?;
        }

        Ok(())
    }

    async fn capabilities(&self) -> Result<ProviderCapabilities> {
        Ok(ProviderCapabilities {
            class: ProviderClass::AzureNative,
            list_supported: true,
            stat_supported: true,
            copy_supported: true,
            delete_supported: true,
            native_tiering: true,
            restore_supported: true,
            presign_supported: false,
            multipart_upload: true,
            range_fetch_supported: true,
            batch_range_fetch_supported: false,
            parallel_range_fetch_supported: false,
            range_upload_supported: false,
            max_range_fetch_size: None,
            max_batch_ranges: None,
        })
    }

    async fn restore(&self, path: &str) -> Result<RestoreStatus> {
        let blob = self.current_blob_client(path)?;
        let response = blob
            .get_properties(None)
            .await
            .map_err(|e| Error::Provider(format!("azure restore status failed: {e}")))?;

        let archive_status: Option<azure_storage_blob::models::ArchiveStatus> =
            response.archive_status().ok().flatten();
        let archive_label: Option<String> = archive_status
            .map(|s| format!("{:?}", s).to_ascii_lowercase());

        if archive_label
            .as_deref()
            .map(|s: &str| s.contains("rehydrate"))
            .unwrap_or(false)
        {
            return Ok(RestoreStatus {
                state: RestoreState::Pending,
                message: format!(
                    "azure archive rehydration is already in progress ({})",
                    archive_label.unwrap_or_else(|| "pending".to_string())
                ),
            });
        }

        let tier_str: Option<String> = response.access_tier().ok().flatten();
        let access_tier: Option<AccessTier> = tier_str.as_deref().and_then(str_to_access_tier);

        if !matches!(access_tier, Some(AccessTier::Archive)) {
            return Ok(RestoreStatus {
                state: RestoreState::Ready,
                message: format!(
                    "blob is already online in the {} tier",
                    Self::access_tier_name(access_tier)
                ),
            });
        }

        blob.set_tier(
            AccessTier::Hot,
            Some(BlobClientSetTierOptions {
                rehydrate_priority: Some(RehydratePriority::Standard),
                ..Default::default()
            }),
        )
        .await
        .map_err(|e| Error::Provider(format!("azure restore request failed: {e}")))?;

        Ok(RestoreStatus {
            state: RestoreState::Pending,
            message: "azure archive rehydration requested to the hot tier".to_string(),
        })
    }

    async fn presign_url(&self, path: &str, _method: &str, _expires_in: u64) -> Result<String> {
        Err(Error::Provider(format!(
            "azure sas/presign support is not implemented yet for {path}"
        )))
    }

    fn as_multipart_sink(&self) -> Option<Arc<dyn MultipartSink>> {
        Some(Arc::new(self.clone()))
    }
}

/// MultipartSink implementation using Azure Block Blob staging.
///
/// Strategy: stage each part as a block via BlockBlobClient.stage_block(),
/// then atomically commit the block list to create the final blob.
/// Azure automatically garbage-collects uncommitted blocks after 7 days.
#[async_trait]
impl MultipartSink for AzureProvider {
    async fn begin(&self, path: &str) -> Result<MultipartUploadId> {
        // Azure block blob uploads don't need explicit begin — the blob name is the session.
        Ok(MultipartUploadId {
            upload_id: path.to_string(),
            path: path.to_string(),
        })
    }

    async fn upload_part(
        &self,
        upload_id: &MultipartUploadId,
        part_number: u32,
        data: Arc<[u8]>,
    ) -> Result<MultipartPart> {
        let block_blob = self.current_block_blob_client(&upload_id.path)?;

        // Block IDs must be base64-encoded, consistent length, ≤64 bytes before encoding.
        // The SDK handles base64 encoding internally, so we pass the raw bytes.
        let block_id_raw = format!("{:08}", part_number);
        let block_id_bytes = block_id_raw.as_bytes();

        let data_vec = data.to_vec();
        let content_length = data_vec.len() as u64;
        let body = RequestContent::from(data_vec);

        // v1.x: `stage_block(block_id, content_length, body, options)`.
        block_blob
            .stage_block(
                block_id_bytes,
                content_length,
                body,
                Some(BlockBlobClientStageBlockOptions::default()),
            )
            .await
            .map_err(|e| Error::Provider(format!("azure stage block {part_number} failed: {e}")))?;

        Ok(MultipartPart {
            part_number,
            etag: None,
        })
    }

    async fn commit(
        &self,
        upload_id: &MultipartUploadId,
        parts: Vec<MultipartPart>,
    ) -> Result<()> {
        if parts.is_empty() {
            return Ok(());
        }

        let block_blob = self.current_block_blob_client(&upload_id.path)?;

        // Build the ordered block list from the staged blocks.
        // BlockLookupList.latest expects Option<Vec<Vec<u8>>>.
        // Block IDs are the raw bytes of the zero-padded part number string.
        let block_ids: Vec<Vec<u8>> = parts
            .iter()
            .map(|p| {
                let raw = format!("{:08}", p.part_number);
                raw.into_bytes()
            })
            .collect();

        // Build a BlockLookupList with "latest" entries.
        let block_list = BlockLookupList {
            latest: Some(block_ids),
            ..Default::default()
        };

        // v1.x: `RequestContent::try_from` uses the same `typespec_client_core` version
        // as the SDK, so the conversion compiles cleanly.
        let body = RequestContent::try_from(block_list)
            .map_err(|e| Error::Provider(format!("azure block list serialization failed: {e}")))?;

        block_blob
            .commit_block_list(
                body,
                Some(BlockBlobClientCommitBlockListOptions::default()),
            )
            .await
            .map_err(|e| Error::Provider(format!("azure commit block list failed: {e}")))?;

        Ok(())
    }

    async fn abort(&self, upload_id: &MultipartUploadId) -> Result<()> {
        // Azure doesn't have explicit upload abort for block blobs.
        // Uncommitted blocks are automatically garbage-collected after 7 days.
        // Optionally try to delete the blob if it somehow exists already.
        let _ = self.current_blob_client(&upload_id.path)?
            .delete(None)
            .await;
        Ok(())
    }
}

/// Parse the raw header string that access_tier() returns into the typed AccessTier enum.
fn str_to_access_tier(s: &str) -> Option<AccessTier> {
    match s {
        "Hot" => Some(AccessTier::Hot),
        "Cool" => Some(AccessTier::Cool),
        "Cold" => Some(AccessTier::Cold),
        "Archive" => Some(AccessTier::Archive),
        _ => None,
    }
}
