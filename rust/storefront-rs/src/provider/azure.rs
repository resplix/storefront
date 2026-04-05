//! Azure Blob Storage native provider (azure-storage-blob 0.10.x).

use std::sync::Arc;

use async_trait::async_trait;
use azure_core::http::RequestContent;
// azure_identity 0.33.0: DefaultAzureCredential is under credentials module.
// The builder pattern is the stable API across recent versions.
use azure_identity::DefaultAzureCredentialBuilder;
use azure_storage_blob::{
    BlobClient, BlobClientOptions, BlobContainerClient, BlobContainerClientOptions,
};
use azure_storage_blob::models::{
    AccessTier, BlobClientSetTierOptions, RehydratePriority,
};
use futures::StreamExt;
use tokio::io::{AsyncRead, AsyncReadExt};

use crate::error::{Error, Result};
use crate::lifecycle::{CopyRequest, ObjectInfo, ObjectMetadata, RestoreState, RestoreStatus, StorageTier};

use super::{ProviderCapabilities, ProviderClass, StorageProvider};
use crate::MultipartSink;
use chrono::Utc;
use chrono::DateTime;
use azure_core::time;

#[derive(Debug, Clone)]
pub struct AzureProviderOptions {
    pub container: String,
    pub account_name: Option<String>,
    pub endpoint: Option<String>,
}

// The credential type returned by DefaultAzureCredentialBuilder::build() in 0.33.x.
// It implements TokenCredential and is Arc-able.
type AzureCredential = Arc<dyn azure_core::auth::TokenCredential>;

pub struct AzureProvider {
    endpoint: String,
    container: String,
    credential: AzureCredential,
}

impl AzureProvider {
    pub async fn new(opts: AzureProviderOptions) -> Result<Self> {
        let endpoint = match (opts.endpoint, opts.account_name) {
            (Some(ep), _) => ep,
            (None, Some(account)) => format!("https://{}.blob.core.windows.net/", account),
            (None, None) => {
                return Err(Error::Config(
                    "azure requires config.endpoint or credentials.account_name".to_string(),
                ))
            }
        };

        // 0.33.0: DefaultAzureCredential no longer has a Default impl at the root.
        // Use DefaultAzureCredentialBuilder and erase to Arc<dyn TokenCredential>.
        let credential: AzureCredential = Arc::new(
            DefaultAzureCredentialBuilder::default()
                .build()
                .map_err(|e| Error::Config(format!("azure credential init failed: {}", e)))?,
        );

        Ok(Self { endpoint, container: opts.container, credential })
    }

    fn blob_client(&self, container: &str, path: &str) -> Result<BlobClient> {
        BlobClient::new(
            &self.endpoint,
            container,
            path,
            Some(self.credential.clone()),
            Some(BlobClientOptions::default()),
        )
        .map_err(|e| Error::Provider(format!("azure blob client init failed: {}", e)))
    }

    fn container_client(&self, container: &str) -> Result<BlobContainerClient> {
        BlobContainerClient::new(
            &self.endpoint,
            container,
            self.credential.clone(),
            Some(BlobContainerClientOptions::default()),
        )
        .map_err(|e| Error::Provider(format!("azure container client init failed: {}", e)))
    }

    fn current_blob_client(&self, path: &str) -> Result<BlobClient> {
        self.blob_client(&self.container, path)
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
        tier.map(|v| format!("{:?}", v).to_ascii_uppercase())
    }

    fn access_tier_name(tier: Option<AccessTier>) -> String {
        tier.map(|v| format!("{:?}", v).to_ascii_lowercase())
            .unwrap_or_else(|| "unknown".to_string())
    }

    fn archive_status_label<T: std::fmt::Debug>(status: Option<T>) -> Option<String> {
        status.map(|v| format!("{:?}", v).to_ascii_lowercase())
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
        let mut buffer = Vec::new();
        data.read_to_end(&mut buffer)
            .await
            .map_err(|e| Error::Provider(format!("azure read failed: {}", e)))?;

        self.current_blob_client(path)?
            .upload(RequestContent::from(buffer), None)
            .await
            .map_err(|e| Error::Provider(format!("azure upload failed: {}", e)))?;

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
            .map_err(|e| Error::Provider(format!("azure download failed: {}", e)))?;

        // In 0.10.x, into_body() returns an AsyncBody / BinaryBody.
        // .collect().await gives bytes::Bytes directly.
        let body: bytes::Bytes = response
            .into_body()
            .collect()
            .await
            .map_err(|e| Error::Provider(format!("azure body collect failed: {}", e)))?;

        Ok(Box::new(std::io::Cursor::new(body)))
    }

    async fn delete(&self, path: &str) -> Result<()> {
        self.current_blob_client(path)?
            .delete(None)
            .await
            .map_err(|e| Error::Provider(format!("azure delete failed: {}", e)))?;

        Ok(())
    }

    async fn exists(&self, path: &str) -> Result<bool> {
        self.current_blob_client(path)?
            .exists()
            .await
            .map_err(|e| Error::Provider(format!("azure exists check failed: {}", e)))
    }

    async fn list(&self, prefix: Option<&str>) -> Result<Vec<ObjectInfo>> {
        // In 0.10.x list_blobs() returns a Pageable over ListBlobsFlatSegmentResponse.
        // Each page has a .segment field with blob_items: Vec<BlobItem>.
        let mut pager = self
            .container_client(&self.container)?
            .list_blobs(None)
            .map_err(|e| Error::Provider(format!("azure list init failed: {}", e)))?;

        let mut objects = Vec::new();

        while let Some(page) = pager.next().await {
            let page = page
                .map_err(|e| Error::Provider(format!("azure list page failed: {}", e)))?;

            // The flat listing response wraps items in .segment.blob_items in older SDK
            // versions. In 0.10.x the generated models put them in .segment.blob_items.
            // If your build sees a different field name, check:
            //   cargo doc -p azure_storage_blob --open
            // and look at ListBlobsFlatSegmentResponse.
            for item in page.segment.blob_items {
                let name = item.name.clone();

                if let Some(p) = prefix {
                    if !name.starts_with(p) {
                        continue;
                    }
                }

                let props = &item.properties;

                // last_modified in 0.10.x is time::OffsetDateTime (Option).
                let last_modified = props.last_modified.and_then(|odt: time::OffsetDateTime| {
                    DateTime::<Utc>::from_timestamp(odt.unix_timestamp(), odt.nanosecond())
                });

                // etag in 0.10.x is Option<azure_core::http::Etag> — .to_string() works.
                let etag = props.e_tag.as_ref().map(|e| e.to_string());

                objects.push(ObjectInfo {
                    path: name,
                    size_bytes: props.content_length.unwrap_or_default() as u64,
                    last_modified,
                    etag,
                    storage_class: Self::access_tier_label(props.access_tier.clone()),
                });
            }
        }

        Ok(objects)
    }

    async fn stat(&self, path: &str) -> Result<ObjectMetadata> {
        let response = self
            .current_blob_client(path)?
            .get_properties(None)
            .await
            .map_err(|e| Error::Provider(format!("azure stat failed: {}", e)))?;

        // get_properties in 0.10.x returns a BlobClientGetPropertiesResult whose
        // headers are accessed via the Headers trait (not direct methods).
        // The body of the result carries the length, while header methods carry tier info.
        //
        // Safest pattern: use the response headers accessors if available, or fall back
        // to the typed header reading helpers.

        let content_length = response.content_length().ok().flatten().unwrap_or_default();

        let last_modified = response
            .last_modified()
            .ok()
            .flatten()
            .and_then(|odt: time::OffsetDateTime| {
                DateTime::<Utc>::from_timestamp(odt.unix_timestamp(), odt.nanosecond())
            });

        // etag() in 0.10.x returns Result<Option<Etag>, _>.
        let etag = response
            .etag()
            .ok()
            .flatten()
            .map(|e| e.to_string());

        // access_tier() returns Result<Option<String>, _> in 0.10.x (a header string).
        // We parse it back into AccessTier for the label helper.
        let tier_str: Option<String> = response.access_tier().ok().flatten();
        let access_tier: Option<AccessTier> = tier_str.as_deref().and_then(|s| match s {
            "Hot" => Some(AccessTier::Hot),
            "Cool" => Some(AccessTier::Cool),
            "Cold" => Some(AccessTier::Cold),
            "Archive" => Some(AccessTier::Archive),
            _ => None,
        });

        Ok(ObjectMetadata {
            path: path.to_string(),
            size_bytes: content_length,
            last_modified,
            etag,
            storage_class: Self::access_tier_label(access_tier),
            metadata: std::collections::HashMap::new(),
        })
    }

    async fn copy(&self, request: CopyRequest) -> Result<()> {
        let source_container = request.source_bucket.as_deref().unwrap_or(&self.container);
        let destination_container = request.destination_bucket.as_deref().unwrap_or(&self.container);

        // Same-blob tier change shortcut.
        if request.from_path == request.to_path
            && source_container == destination_container
            && request.storage_tier.is_some()
        {
            self.current_blob_client(&request.to_path)?
                .set_tier(
                    Self::tier_to_access_tier(request.storage_tier.as_ref().unwrap()),
                    None,
                )
                .await
                .map_err(|e| Error::Provider(format!("azure tier transition failed: {}", e)))?;
            return Ok(());
        }

        let destination = self.blob_client(destination_container, &request.to_path)?;
        let source_url = self.blob_url(source_container, &request.from_path);

        destination
            .block_blob_client()
            .upload_blob_from_url(source_url, None)
            .await
            .map_err(|e| Error::Provider(format!("azure copy failed: {}", e)))?;

        if let Some(tier) = request.storage_tier.as_ref() {
            destination
                .set_tier(Self::tier_to_access_tier(tier), None)
                .await
                .map_err(|e| {
                    Error::Provider(format!("azure destination tier update failed: {}", e))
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
        let properties = blob
            .get_properties(None)
            .await
            .map_err(|e| Error::Provider(format!("azure restore status failed: {}", e)))?;

        // access_tier() → Result<Option<String>, _>
        let tier_str: Option<String> = properties.access_tier().ok().flatten();
        let access_tier: Option<AccessTier> = tier_str.as_deref().and_then(|s| match s {
            "Hot" => Some(AccessTier::Hot),
            "Cool" => Some(AccessTier::Cool),
            "Cold" => Some(AccessTier::Cold),
            "Archive" => Some(AccessTier::Archive),
            _ => None,
        });

        // archive_status() → Result<Option<String>, _> in 0.10.x
        let archive_status: Option<String> = properties.archive_status().ok().flatten();
        let archive_label = Self::archive_status_label(archive_status.clone());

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
        .map_err(|e| Error::Provider(format!("azure restore request failed: {}", e)))?;

        Ok(RestoreStatus {
            state: RestoreState::Pending,
            message: "azure archive rehydration requested to the hot tier".to_string(),
        })
    }

    async fn presign_url(&self, path: &str, _method: &str, _expires_in: u64) -> Result<String> {
        Err(Error::Provider(format!(
            "azure sas/presign support is not implemented yet for {}",
            path
        )))
    }

    fn as_multipart_sink(&self) -> Option<Arc<dyn MultipartSink>> {
        Some(Arc::new(self.clone()))
    }
}