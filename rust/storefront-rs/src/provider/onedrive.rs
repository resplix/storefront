use async_trait::async_trait;
use onedrive_api::{OneDrive, DriveLocation};
use onedrive_api::resource::DriveItem;
use chrono::{DateTime, Utc};

use crate::error::{Error, Result};
use crate::lifecycle::{ObjectInfo, ObjectMetadata};
use super::{ProviderCapabilities, StorageProvider, ProviderClass};

pub struct OneDriveProviderOptions {
    pub access_token: String,
    pub drive_location: Option<DriveLocation>,
}

pub struct OneDriveProvider {
    client: OneDrive,
}

impl OneDriveProvider {
    pub fn new(options: OneDriveProviderOptions) -> Self {
        let location = options.drive_location.unwrap_or(DriveLocation::me());
        let client = OneDrive::new(options.access_token, location);
        Self { client }
    }

    fn map_item(item: DriveItem) -> ObjectInfo {
        ObjectInfo {
            path: item.name.unwrap_or_default(),
            size_bytes: item.size.unwrap_or(0) as u64,
            last_modified: item.last_modified_date_time.and_then(|s| DateTime::parse_from_rfc3339(&s).ok().map(|dt| dt.with_timezone(&Utc))),
            etag: item.e_tag.map(|t| t.as_str().to_string()),
            storage_class: if item.folder.is_some() { Some("folder".to_string()) } else { None },
        }
    }
}

#[async_trait]
impl StorageProvider for OneDriveProvider {
    async fn capabilities(&self) -> Result<ProviderCapabilities> {
        Ok(ProviderCapabilities {
            class: ProviderClass::Consumer,
            list_supported: true,
            stat_supported: true,
            copy_supported: true,
            delete_supported: true,
            native_tiering: false,
            restore_supported: false,
            presign_supported: false,
            multipart_upload: false,
        })
    }

    async fn upload(
        &self,
        path: &str,
        mut data: Box<dyn tokio::io::AsyncRead + Send + Sync + Unpin + 'static>,
        _content_length: Option<u64>,
    ) -> Result<String> {
        use tokio::io::AsyncReadExt;
        let mut buf = Vec::new();
        data.read_to_end(&mut buf).await
            .map_err(|e| Error::Provider(format!("Failed to read upload data: {}", e)))?;

        // Onedrive SDK v0.11 doesn't have item_by_path on OneDrive struct.
        // It has a drive() method which returns a Drive object.
        self.client
            .drive()
            .item_by_path(path)
            .upload(&buf)
            .await
            .map_err(|e| Error::Provider(format!("OneDrive upload failed: {:?}", e)))?;

        Ok(path.to_string())
    }

    async fn upload_multi_part(
        &self,
        _path: &str,
        _data: Box<dyn tokio::io::AsyncRead + Send + Sync + Unpin + 'static>,
        _part_size: u64,
    ) -> Result<String> {
        Err(Error::Provider("OneDrive multipart upload not implemented yet".to_string()))
    }

    async fn download(&self, path: &str) -> Result<Box<dyn tokio::io::AsyncRead + Send + Unpin>> {
        let url = self.client
            .drive()
            .item_by_path(path)
            .get_download_url()
            .await
            .map_err(|e| Error::Provider(format!("OneDrive download failed: {:?}", e)))?;

        let resp = reqwest::get(url)
            .await
            .map_err(|e| Error::Provider(format!("Failed to fetch OneDrive download URL: {}", e)))?;

        let bytes = resp.bytes()
            .await
            .map_err(|e| Error::Provider(format!("Failed to read OneDrive download bytes: {}", e)))?;

        Ok(Box::new(std::io::Cursor::new(bytes)))
    }

    async fn delete(&self, path: &str) -> Result<()> {
        self.client
            .drive()
            .item_by_path(path)
            .delete()
            .await
            .map_err(|e| Error::Provider(format!("OneDrive delete failed: {:?}", e)))?;
        Ok(())
    }

    async fn exists(&self, path: &str) -> Result<bool> {
        match self.client
            .drive()
            .item_by_path(path)
            .get()
            .await {
                Ok(_) => Ok(true),
                Err(_) => Ok(false),
            }
    }

    async fn list(&self, prefix: Option<&str>) -> Result<Vec<ObjectInfo>> {
        let items = if let Some(p) = prefix {
            self.client
                .drive()
                .item_by_path(p)
                .list_children()
                .await
        } else {
            self.client
                .drive()
                .root()
                .list_children()
                .await
        }.map_err(|e| Error::Provider(format!("OneDrive list failed: {:?}", e)))?;

        Ok(items.into_iter().map(Self::map_item).collect())
    }

    async fn stat(&self, path: &str) -> Result<ObjectMetadata> {
        let item = self.client
            .drive()
            .item_by_path(path)
            .get()
            .await
            .map_err(|e| Error::Provider(format!("OneDrive stat failed: {:?}", e)))?;

        Ok(ObjectMetadata {
            path: path.to_string(),
            size_bytes: item.size.unwrap_or(0) as u64,
            etag: item.e_tag.map(|t| t.as_str().to_string()),
            last_modified: item.last_modified_date_time.and_then(|s| DateTime::parse_from_rfc3339(&s).ok().map(|dt| dt.with_timezone(&Utc))),
            storage_class: if item.folder.is_some() { Some("folder".to_string()) } else { None },
            metadata: std::collections::HashMap::new(),
        })
    }

    async fn presign_url(
        &self,
        path: &str,
        _method: &str,
        _expires_in: u64,
    ) -> Result<String> {
        let url = self.client
            .drive()
            .item_by_path(path)
            .get_download_url()
            .await
            .map_err(|e| Error::Provider(format!("OneDrive presign failed: {:?}", e)))?;
        Ok(url)
    }
}
