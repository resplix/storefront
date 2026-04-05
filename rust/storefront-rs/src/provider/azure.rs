//! Azure Blob Storage native provider.

use std::sync::Arc;

use async_trait::async_trait;
use azure_core::http::RequestContent;
use azure_identity::DefaultAzureCredentialBuilder;
use azure_storage_blob::{
    BlobClient, BlobClientOptions, BlobContainerClient, BlobContainerClientOptions,
};
use azure_storage_blob::models::{
    AccessTier, BlobClientGetPropertiesResultHeaders, BlobClientSetTierOptions,
    RehydratePriority,
};
use futures::StreamExt;
use tokio::io::{AsyncRead, AsyncReadExt};

use crate::error::{Error, Result};
use crate::lifecycle::{CopyRequest, ObjectInfo, ObjectMetadata, RestoreState, RestoreStatus, StorageTier};

use super::{ProviderCapabilities, ProviderClass, StorageProvider};

#[derive(Debug, Clone)]
pub struct AzureProviderOptions {
    pub container: String,
    pub account_name: Option<String>,
    pub endpoint: Option<String>,
}

pub struct AzureProvider {
    endpoint: String,
    container: String,
    credential: Arc<azure_identity::DefaultAzureCredential>,
}

impl AzureProvider {
    pub async fn new(opts: AzureProviderOptions) -> Result<Self> {
        let endpoint = match (opts.endpoint, opts.account_name) {
            (Some(endpoint), _) => endpoint,
            (None, Some(account_name)) => format!("https://{}.blob.core.windows.net/", account_name),
            (None, None) => {
                return Err(Error::Config(
                    "azure requires config.endpoint or credentials.account_name".to_string(),
                ))
            }
        };

        let credential = DefaultAzureCredentialBuilder::new()
            .build()
            .map_err(|err| Error::Provider(format!("azure credential init failed: {}", err)))?;

        Ok(Self {
            endpoint,
            container: opts.container,
            credential,
        })
    }

    fn blob_client(&self, container: &str, path: &str) -> Result<BlobClient> {
        BlobClient::new(
            &self.endpoint,
            container,
            path,
            Some(self.credential.clone()),
            Some(BlobClientOptions::default()),
        )
        .map_err(|err| Error::Provider(format!("azure blob client init failed: {}", err)))
    }

    fn container_client(&self, container: &str) -> Result<BlobContainerClient> {
        BlobContainerClient::new(
            &self.endpoint,
            container.to_string(),
            self.credential.clone(),
            Some(BlobContainerClientOptions::default()),
        )
        .map_err(|err| Error::Provider(format!("azure container client init failed: {}", err)))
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
        tier.map(|value| format!("{:?}", value).to_ascii_uppercase())
    }

    fn access_tier_name(tier: Option<AccessTier>) -> String {
        tier.map(|value| format!("{:?}", value).to_ascii_lowercase())
            .unwrap_or_else(|| "unknown".to_string())
    }

    fn archive_status_label<T: std::fmt::Debug>(status: Option<T>) -> Option<String> {
        status.map(|value| format!("{:?}", value).to_ascii_lowercase())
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
            .map_err(|err| Error::Provider(format!("azure read failed: {}", err)))?;

        self.current_blob_client(path)?
            .upload(RequestContent::from(buffer), None)
            .await
            .map_err(|err| Error::Provider(format!("azure upload failed: {}", err)))?;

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
            .map_err(|err| Error::Provider(format!("azure download failed: {}", err)))?;

        let body = response
            .into_raw_response()
            .into_body()
            .collect()
            .await
            .map_err(|err| Error::Provider(format!("azure download body read failed: {}", err)))?;

        Ok(Box::new(std::io::Cursor::new(body.to_vec())))
    }

    async fn delete(&self, path: &str) -> Result<()> {
        self.current_blob_client(path)?
            .delete(None)
            .await
            .map_err(|err| Error::Provider(format!("azure delete failed: {}", err)))?;

        Ok(())
    }

    async fn exists(&self, path: &str) -> Result<bool> {
        self.current_blob_client(path)?
            .exists()
            .await
            .map_err(|err| Error::Provider(format!("azure exists check failed: {}", err)))
    }

    async fn list(&self, prefix: Option<&str>) -> Result<Vec<ObjectInfo>> {
        let mut pager = self
            .container_client(&self.container)?
            .list_blobs(None)
            .map_err(|err| Error::Provider(format!("azure list init failed: {}", err)))?;

        let mut objects = Vec::new();

        while let Some(page) = pager.next().await {
            let page = page
                .map_err(|err| Error::Provider(format!("azure list failed: {}", err)))?;

            for item in page.segment.blob_items {
                if let Some(prefix) = prefix {
                    if !item.name.starts_with(prefix) {
                        continue;
                    }
                }

                objects.push(ObjectInfo {
                    path: item.name,
                    size_bytes: item.properties.content_length.unwrap_or_default() as u64,
                    last_modified: item.properties.last_modified.and_then(|value| {
                        chrono::DateTime::<chrono::Utc>::from_timestamp(
                            value.unix_timestamp(),
                            value.nanosecond() as u32,
                        )
                    }),
                    etag: item.properties.etag,
                    storage_class: Self::access_tier_label(item.properties.access_tier),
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
            .map_err(|err| Error::Provider(format!("azure stat failed: {}", err)))?;

        Ok(ObjectMetadata {
            path: path.to_string(),
            size_bytes: response.content_length().ok().flatten().unwrap_or_default(),
            last_modified: response.last_modified().ok().flatten().and_then(|value| {
                chrono::DateTime::<chrono::Utc>::from_timestamp(
                    value.unix_timestamp(),
                    value.nanosecond() as u32,
                )
            }),
            etag: response.etag().ok().flatten(),
            storage_class: Self::access_tier_label(response.access_tier().ok().flatten()),
            metadata: std::collections::HashMap::new(),
        })
    }

    async fn copy(&self, request: CopyRequest) -> Result<()> {
        let source_container = request
            .source_bucket
            .as_deref()
            .unwrap_or(&self.container);
        let destination_container = request
            .destination_bucket
            .as_deref()
            .unwrap_or(&self.container);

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
                .map_err(|err| Error::Provider(format!("azure tier transition failed: {}", err)))?;
            return Ok(());
        }

        let destination = self.blob_client(destination_container, &request.to_path)?;
        let source_url = self.blob_url(source_container, &request.from_path);

        destination
            .block_blob_client()
            .upload_blob_from_url(source_url, None)
            .await
            .map_err(|err| Error::Provider(format!("azure copy failed: {}", err)))?;

        if let Some(tier) = request.storage_tier.as_ref() {
            destination
                .set_tier(Self::tier_to_access_tier(tier), None)
                .await
                .map_err(|err| Error::Provider(format!("azure destination tier update failed: {}", err)))?;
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
            .map_err(|err| Error::Provider(format!("azure restore status failed: {}", err)))?;

        let access_tier = properties.access_tier().ok().flatten();
        let archive_status = Self::archive_status_label(properties.archive_status().ok().flatten());

        if archive_status
            .as_deref()
            .map(|value| value.contains("rehydrate"))
            .unwrap_or(false)
        {
            return Ok(RestoreStatus {
                state: RestoreState::Pending,
                message: format!(
                    "azure archive rehydration is already in progress ({})",
                    archive_status.unwrap_or_else(|| "pending".to_string())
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
        .map_err(|err| Error::Provider(format!("azure restore request failed: {}", err)))?;

        Ok(RestoreStatus {
            state: RestoreState::Pending,
            message: "azure archive rehydration requested to the hot tier".to_string(),
        })
    }

    async fn presign_url(
        &self,
        path: &str,
        _method: &str,
        _expires_in: u64,
    ) -> Result<String> {
        Err(Error::Provider(format!(
            "azure sas/presign support is not implemented yet for {}",
            path
        )))
    }
}
