use async_trait::async_trait;
use dropbox_sdk::files::{self, Metadata};
use dropbox_sdk::default_client::UserAuthDefaultClient;
use dropbox_sdk::oauth2::Authorization;
use chrono::{DateTime, Utc};

use crate::error::{Error, Result};
use crate::lifecycle::{ObjectInfo, ObjectMetadata};
use super::{ProviderCapabilities, StorageProvider, ProviderClass};

pub struct DropboxProviderOptions {
    pub token: String,
}

pub struct DropboxProvider {
    client: UserAuthDefaultClient,
}

impl DropboxProvider {
    pub fn new(options: DropboxProviderOptions) -> Self {
        let client = UserAuthDefaultClient::new(Authorization::from_long_lived_access_token(options.token));
        Self { client }
    }

    fn map_metadata(metadata: Metadata) -> ObjectInfo {
        match metadata {
            Metadata::File(f) => ObjectInfo {
                path: f.path_display.unwrap_or(f.name),
                size_bytes: f.size,
                last_modified: DateTime::parse_from_rfc3339(&f.server_modified).ok().map(|dt| dt.with_timezone(&Utc)),
                etag: Some(f.rev),
                storage_class: None,
            },
            Metadata::Folder(f) => ObjectInfo {
                path: f.path_display.unwrap_or(f.name),
                size_bytes: 0,
                last_modified: None,
                etag: None,
                storage_class: Some("folder".to_string()),
            },
            Metadata::Deleted(_) => ObjectInfo {
                path: "deleted".to_string(),
                size_bytes: 0,
                last_modified: None,
                etag: None,
                storage_class: Some("deleted".to_string()),
            },
        }
    }
}

#[async_trait]
impl StorageProvider for DropboxProvider {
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

        let arg = files::CommitInfo::new(path.to_string());
        match files::upload(&self.client, &arg, &buf) {
            Ok(Ok(_)) => Ok(path.to_string()),
            Ok(Err(e)) => Err(Error::Provider(format!("Dropbox upload error: {:?}", e))),
            Err(e) => Err(Error::Provider(format!("Dropbox upload failed: {:?}", e))),
        }
    }

    async fn upload_multi_part(
        &self,
        _path: &str,
        _data: Box<dyn tokio::io::AsyncRead + Send + Sync + Unpin + 'static>,
        _part_size: u64,
    ) -> Result<String> {
        Err(Error::Provider("Dropbox multipart upload not implemented yet".to_string()))
    }

    async fn download(&self, path: &str) -> Result<Box<dyn tokio::io::AsyncRead + Send + Unpin>> {
        let arg = files::DownloadArg::new(path.to_string());
        let result = match files::download(&self.client, &arg, None, None) {
            Ok(Ok(r)) => r,
            Ok(Err(e)) => return Err(Error::Provider(format!("Dropbox download error: {:?}", e))),
            Err(e) => return Err(Error::Provider(format!("Dropbox download failed: {:?}", e))),
        };
        
        let body = result.body.ok_or_else(|| Error::NotFound(path.to_string()))?;
        // Convert sync Read to AsyncRead via buffering for prototype
        let mut buf = Vec::new();
        let mut body = body;
        std::io::copy(&mut body, &mut buf)
            .map_err(|e| Error::Provider(format!("Failed to read Dropbox download body: {}", e)))?;

        Ok(Box::new(std::io::Cursor::new(buf)))
    }

    async fn delete(&self, path: &str) -> Result<()> {
        let arg = files::DeleteArg::new(path.to_string());
        match files::delete_v2(&self.client, &arg) {
            Ok(Ok(_)) => Ok(()),
            Ok(Err(e)) => Err(Error::Provider(format!("Dropbox delete error: {:?}", e))),
            Err(e) => Err(Error::Provider(format!("Dropbox delete failed: {:?}", e))),
        }
    }

    async fn exists(&self, path: &str) -> Result<bool> {
        let arg = files::GetMetadataArg::new(path.to_string());
        match files::get_metadata(&self.client, &arg) {
            Ok(Ok(_)) => Ok(true),
            Ok(Err(files::GetMetadataError::Path(files::LookupError::NotFound))) => Ok(false),
            _ => Ok(false),
        }
    }

    async fn list(&self, prefix: Option<&str>) -> Result<Vec<ObjectInfo>> {
        let path = prefix.map(|p| if p.starts_with('/') || p.is_empty() { p.to_string() } else { format!("/{}", p) })
            .unwrap_or_else(|| "".to_string());
            
        let arg = files::ListFolderArg::new(path);
        let result = match files::list_folder(&self.client, &arg) {
            Ok(Ok(r)) => r,
            Ok(Err(e)) => return Err(Error::Provider(format!("Dropbox list error: {:?}", e))),
            Err(e) => return Err(Error::Provider(format!("Dropbox list failed: {:?}", e))),
        };

        Ok(result.entries.into_iter().map(Self::map_metadata).collect())
    }

    async fn stat(&self, path: &str) -> Result<ObjectMetadata> {
        let arg = files::GetMetadataArg::new(path.to_string());
        let result = match files::get_metadata(&self.client, &arg) {
            Ok(Ok(r)) => r,
            Ok(Err(e)) => return Err(Error::Provider(format!("Dropbox stat error: {:?}", e))),
            Err(e) => return Err(Error::Provider(format!("Dropbox stat failed: {:?}", e))),
        };

        match result {
            Metadata::File(f) => Ok(ObjectMetadata {
                path: f.path_display.unwrap_or(f.name),
                size_bytes: f.size,
                etag: Some(f.rev),
                last_modified: DateTime::parse_from_rfc3339(&f.server_modified).ok().map(|dt| dt.with_timezone(&Utc)),
                storage_class: None,
                metadata: std::collections::HashMap::new(),
            }),
            _ => Err(Error::Provider("Path is not a file".to_string())),
        }
    }

    async fn presign_url(
        &self,
        path: &str,
        _method: &str,
        _expires_in: u64,
    ) -> Result<String> {
        let arg = files::GetTemporaryLinkArg::new(path.to_string());
        let result = match files::get_temporary_link(&self.client, &arg) {
            Ok(Ok(r)) => r,
            Ok(Err(e)) => return Err(Error::Provider(format!("Dropbox presign error: {:?}", e))),
            Err(e) => return Err(Error::Provider(format!("Dropbox presign failed: {:?}", e))),
        };
        Ok(result.link)
    }
}
