use async_trait::async_trait;
use onedrive_api::{OneDrive, DriveLocation, ItemLocation};
use onedrive_api::resource::DriveItem;
use chrono::{DateTime, Utc};

use crate::error::{Error, Result};
use crate::lifecycle::{ObjectInfo, ObjectMetadata};
use super::{ProviderCapabilities, StorageProvider, ProviderClass};
use crate::pipeline::MultipartSink;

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
            last_modified: item.last_modified_date_time.as_ref().and_then(|s| DateTime::parse_from_rfc3339(s).ok().map(|dt| dt.with_timezone(&Utc))),
            etag: item.e_tag.map(|t| t.0),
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
            range_fetch_supported: false,
            batch_range_fetch_supported: false,
            parallel_range_fetch_supported: false,
            range_upload_supported: false,
            max_range_fetch_size: None,
            max_batch_ranges: None,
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

        let loc = ItemLocation::from_path(path).ok_or_else(|| Error::Provider("Invalid path".into()))?;
        self.client
            .upload_small(loc, buf)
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
        let loc = ItemLocation::from_path(path).ok_or_else(|| Error::Provider("Invalid path".into()))?;
        
        let url = self.client.get_item_download_url(loc).await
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
        let loc = ItemLocation::from_path(path).ok_or_else(|| Error::Provider("Invalid path".into()))?;
        self.client
            .delete(loc)
            .await
            .map_err(|e| Error::Provider(format!("OneDrive delete failed: {:?}", e)))?;
        Ok(())
    }

    async fn exists(&self, path: &str) -> Result<bool> {
        let loc = ItemLocation::from_path(path).ok_or_else(|| Error::Provider("Invalid path".into()))?;
        match self.client
            .get_item(loc)
            .await {
                Ok(_) => Ok(true),
                Err(e) if e.status_code() == Some(reqwest::StatusCode::NOT_FOUND) => Ok(false),
                Err(_) => Ok(false),
            }
    }

    async fn list(&self, prefix: Option<&str>) -> Result<Vec<ObjectInfo>> {
        let loc = if let Some(p) = prefix {
            ItemLocation::from_path(p).ok_or_else(|| Error::Provider("Invalid path".into()))?
        } else {
            ItemLocation::root()
        };

        let items = self.client
            .list_children(loc)
            .await
            .map_err(|e| Error::Provider(format!("OneDrive list failed: {:?}", e)))?;

        Ok(items.into_iter().map(Self::map_item).collect())
    }

    async fn stat(&self, path: &str) -> Result<ObjectMetadata> {
        let loc = ItemLocation::from_path(path).ok_or_else(|| Error::Provider("Invalid path".into()))?;
        let item = self.client
            .get_item(loc)
            .await
            .map_err(|e| Error::Provider(format!("OneDrive stat failed: {:?}", e)))?;

        Ok(ObjectMetadata {
            path: path.to_string(),
            size_bytes: item.size.unwrap_or(0) as u64,
            etag: item.e_tag.map(|t| t.0),
            last_modified: item.last_modified_date_time.as_ref().and_then(|s| DateTime::parse_from_rfc3339(s).ok().map(|dt| dt.with_timezone(&Utc))),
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
        let loc = ItemLocation::from_path(path).ok_or_else(|| Error::Provider("Invalid path".into()))?;
        let url = self.client.get_item_download_url(loc).await
            .map_err(|e| Error::Provider(format!("OneDrive presign failed: {:?}", e)))?;
        Ok(url)
    }

    fn as_multipart_sink(&self) -> Option<std::sync::Arc<dyn MultipartSink>> {
        None
    }
}
