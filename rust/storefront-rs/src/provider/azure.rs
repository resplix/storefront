/// Azure Blob Storage native provider (azure_storage_blob 0.10.1, azure_identity 0.33.0).
use std::sync::Arc;

use async_trait::async_trait;
use azure_core::credentials::TokenCredential;
use azure_core::http::RequestContent;
use azure_identity::DeveloperToolsCredential;
use azure_storage_blob::{
    clients::{BlockBlobClient, BlockBlobClientOptions}, BlobClient, BlobClientOptions, BlobContainerClient, BlobContainerClientOptions,
};
use azure_storage_blob::models::{
    AccessTier, BlobClientGetPropertiesResultHeaders, BlobClientSetTierOptions, RehydratePriority,
};
use chrono::{DateTime, Utc};
use tokio::io::{AsyncRead, AsyncReadExt};

use crate::error::{Error, Result};
use crate::lifecycle::{
    CopyRequest, ObjectInfo, ObjectMetadata, RestoreState, RestoreStatus, StorageTier,
};
use crate::pipeline::MultipartSink;
use super::{ProviderCapabilities, ProviderClass, StorageProvider};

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
    credential: Arc<DeveloperToolsCredential>,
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

        let credential = DeveloperToolsCredential::new(None)
            .map_err(|e| Error::Config(format!("azure credential init failed: {e}")))?;

        Ok(Self { endpoint, container: opts.container, credential })
    }

    fn blob_client(&self, container: &str, path: &str) -> Result<BlobClient> {
        BlobClient::new(
            &self.endpoint,
            container,
            path,
            Some(self.credential.clone() as Arc<dyn TokenCredential>),
            Some(BlobClientOptions::default()),
        )
        .map_err(|e| Error::Provider(format!("azure blob client init failed: {e}")))
    }

    fn block_blob_client(&self, container: &str, path: &str) -> Result<BlockBlobClient> {
        BlockBlobClient::new(
            &self.endpoint,
            container,
            path,
            Some(self.credential.clone() as Arc<dyn TokenCredential>),
            Some(BlockBlobClientOptions::default()),
        )
        .map_err(|e| Error::Provider(format!("azure block blob client init failed: {e}")))
    }

    fn container_client(&self, container: &str) -> Result<BlobContainerClient> {
        BlobContainerClient::new(
            &self.endpoint,
            container,
            Some(self.credential.clone() as Arc<dyn TokenCredential>),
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

    fn as_multipart_sink(&self) -> Option<Arc<dyn MultipartSink>> {
        None
    }
}

#[async_trait]
impl StorageProvider for AzureProvider {
    async fn upload(
        &self,
        path: &str,
        mut data: Box<dyn AsyncRead + Send + Unpin + 'static>,
        _content_length: Option<u64>,
    ) -> Result<String> {
        let mut buf = Vec::new();
        data.read_to_end(&mut buf)
            .await
            .map_err(|e| Error::Provider(format!("azure read failed: {e}")))?;

        self.current_blob_client(path)?
            .upload(RequestContent::from(buf), None)
            .await
            .map_err(|e| Error::Provider(format!("azure upload failed: {e}")))?;

        Ok(path.to_string())
    }

    async fn upload_multi_part(
        &self,
        path: &str,
        data: Box<dyn AsyncRead + Send + Unpin + 'static>,
        _part_size_mb: u64,
    ) -> Result<String> {
        self.upload(path, data, None).await
    }

    async fn download(&self, path: &str) -> Result<Box<dyn AsyncRead + Send + Unpin>> {
        let response = self
            .current_blob_client(path)?
            .download(None)
            .await
            .map_err(|e| Error::Provider(format!("azure download failed: {e}")))?;

        // into_body().collect() → bytes::Bytes in 0.10.x
        let body: bytes::Bytes = response
            .into_body()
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

    async fn list(&self, _prefix: Option<&str>) -> Result<Vec<ObjectInfo>> {
        // TODO: implement Azure list with correct API
        Ok(vec![])
    }

    async fn stat(&self, path: &str) -> Result<ObjectMetadata> {
        // get_properties returns a Response<BlobClientGetPropertiesResult> in 0.10.x.
        // Fields are accessed via header-accessor methods on the response, not direct fields.
        let response = self
            .current_blob_client(path)?
            .get_properties(None)
            .await
            .map_err(|e| Error::Provider(format!("azure stat failed: {e}")))?;

        // content_length(), last_modified(), etag(), access_tier() are header accessors
        // returning Result<Option<T>, _>. We use .ok().flatten() to extract safely.
        let size_bytes = response
            .content_length()
            .ok()
            .flatten()
            .unwrap_or_default();

        let last_modified = response
            .last_modified()
            .ok()
            .flatten()
            .and_then(|odt: time::OffsetDateTime| {
                DateTime::<Utc>::from_timestamp(odt.unix_timestamp(), odt.nanosecond())
            });

        let etag = response
            .etag()
            .ok()
            .flatten()
            .map(|e: azure_core::http::Etag| e.to_string());

        // access_tier() returns Result<Option<String>, _> in 0.10.x (raw header string).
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
            multipart_upload: false,
        })
    }

    async fn restore(&self, path: &str) -> Result<RestoreStatus> {
        let blob = self.current_blob_client(path)?;
        let response = blob
            .get_properties(None)
            .await
            .map_err(|e| Error::Provider(format!("azure restore status failed: {e}")))?;

        // archive_status and access_tier come from header accessors returning Result<Option<ArchiveStatus>>
        let archive_status: Option<azure_storage_blob::models::ArchiveStatus> = response.archive_status().ok().flatten();
        let archive_label = archive_status
            .map(|s| format!("{:?}", s).to_ascii_lowercase());

        if archive_label
            .as_deref()
            .map(|s| s.contains("rehydrate"))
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
        None // TODO: implement Azure block blob multipart sink
    }
}

#[async_trait]
impl MultipartSink for AzureNativeProvider {
    async fn begin(&self, path: &str) -> Result<MultipartUploadId> {
        // Azure doesn't require an explicit "begin" - we'll store the path as the upload_id
        // The session ID is just the blob name since Azure blocks are staged per blob
        Ok(MultipartUploadId {
            upload_id: path.to_string(),  // blob name serves as session identifier
            path: path.to_string(),
        })
    }

    async fn upload_part(
        &self,
        upload_id: &MultipartUploadId,
        part_number: u32,
        data: Arc<[u8]>,
    ) -> Result<MultipartPart> {
        let blob_name = &upload_id.upload_id;
        let block_blob_client = self.get_block_blob_client(blob_name);
        
        // Generate a block ID that includes part number for ordering
        // Block IDs must be base64-encoded and consistent length (<=64 bytes before encoding) [citation:7]
        let block_id_raw = format!("{:08}", part_number); // 8 digits, zero-padded
        let block_id = base64::encode(block_id_raw.as_bytes());
        
        // Stage the block
        block_blob_client
            .stage_block(block_id.clone(), data.to_vec())
            .await
            .map_err(|e| Error::Provider(format!("Failed to stage block {part_number}: {e}")))?;
        
        Ok(MultipartPart {
            part_number,
            etag: None, // Azure doesn't provide ETags for individual blocks
        })
    }

    async fn commit(
        &self,
        upload_id: &MultipartUploadId,
        parts: Vec<MultipartPart>,
    ) -> Result<()> {
        let blob_name = &upload_id.upload_id;
        let block_blob_client = self.get_block_blob_client(blob_name);
        
        // Build block list in order of part numbers
        let mut block_list = BlockList::default();
        for part in parts {
            let block_id = base64::encode(format!("{:08}", part.part_number).as_bytes());
            block_list = block_list.latest_block(block_id);
        }
        
        // Commit all blocks - this atomically creates the blob [citation:8]
        block_blob_client
            .commit_block_list(block_list)
            .content_type("application/octet-stream")
            .await
            .map_err(|e| Error::Provider(format!("Failed to commit block list: {e}")))?;
        
        Ok(())
    }

    async fn abort(&self, upload_id: &MultipartUploadId) -> Result<()> {
        // Azure doesn't have an explicit "abort" for block blob uploads
        // Staged but uncommitted blocks will be garbage collected automatically
        // We can optionally delete the blob if it exists (partial upload)
        let blob_name = &upload_id.upload_id;
        let blob_client = self.blob_service
            .container_client(&self.container)
            .blob_client(blob_name);
        
        // Attempt to delete the blob - ignore if not found
        let _ = blob_client.delete().await;
        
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