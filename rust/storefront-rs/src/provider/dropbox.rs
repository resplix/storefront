use std::sync::Arc;
use async_trait::async_trait;
use dropbox_sdk::UserAuthClient;
use dropbox_sdk::files::{self, Metadata, FileMetadata, FolderMetadata};
use dropbox_sdk::default_client::UserAuthDefaultClient;

use crate::error::{Error, Result};
use crate::lifecycle::{CopyRequest, ObjectInfo, ObjectMetadata};
use crate::pipeline::MultipartSink;
use super::{ProviderCapabilities, StorageProvider, ProviderClass};

pub struct DropboxProviderOptions {
    pub token: String,
}

pub struct DropboxProvider {
    client: UserAuthDefaultClient,
}

impl DropboxProvider {
    pub fn new(options: DropboxProviderOptions) -> Self {
        let client = UserAuthDefaultClient::new(options.token);
        Self { client }
    }

    fn map_metadata(metadata: Metadata) -> ObjectInfo {
        match metadata {
            Metadata::File(f) => ObjectInfo {
                path: f.path_display.unwrap_or(f.name),
                size: f.size,
                last_modified: Some(f.server_modified),
                etag: Some(f.rev),
                is_dir: false,
            },
            Metadata::Folder(f) => ObjectInfo {
                path: f.path_display.unwrap_or(f.name),
                size: 0,
                last_modified: None,
                etag: None,
                is_dir: true,
            },
            Metadata::Deleted(_) => ObjectInfo {
                path: "deleted".to_string(),
                size: 0,
                last_modified: None,
                etag: None,
                is_dir: false,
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
        files::upload(&self.client, &arg, &buf)
            .map_err(|e| Error::Provider(format!("Dropbox upload failed: {}", e)))?
            .map_err(|e| Error::Provider(format!("Dropbox upload error: {}", e)))?;

        Ok(path.to_string())
    }

    async fn upload_multi_part(
        &self,
        path: &str,
        _data: Box<dyn tokio::io::AsyncRead + Send + Sync + Unpin + 'static>,
        _part_size: u64,
    ) -> Result<String> {
        Err(Error::Provider("Dropbox multipart upload not implemented yet".to_string()))
    }

    async fn download(&self, path: &str) -> Result<Box<dyn tokio::io::AsyncRead + Send + Unpin>> {
        let arg = files::DownloadArg::new(path.to_string());
        let result = files::download(&self.client, &arg, None, None)
            .map_err(|e| Error::Provider(format!("Dropbox download failed: {}", e)))?
            .map_err(|e| Error::Provider(format!("Dropbox download error: {}", e)))?;

        // Dropbox SDK's download returns (FileMetadata, Option<Box<dyn Read>>)
        // We need to convert the sync Read to AsyncRead if it's not already.
        // For simplicity in this prototype, we'll read it all into memory or use a blocking wrapper.
        // Actually, the default_client might be using a sync HTTP client.
        
        let mut body = result.body.ok_or_else(|| Error::NotFound(path.to_string()))?;
        let mut buf = Vec::new();
        std::io::copy(&mut body, &mut buf)
            .map_err(|e| Error::Provider(format!("Failed to read Dropbox download body: {}", e)))?;

        Ok(Box::new(std::io::Cursor::new(buf)))
    }

    async fn delete(&self, path: &str) -> Result<()> {
        let arg = files::DeleteArg::new(path.to_string());
        files::delete_v2(&self.client, &arg)
            .map_err(|e| Error::Provider(format!("Dropbox delete failed: {}", e)))?
            .map_err(|e| Error::Provider(format!("Dropbox delete error: {}", e)))?;
        Ok(())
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
        let path = prefix.map(|p| if p.starts_with('/') { p.to_string() } else { format!("/{}", p) })
            .unwrap_or_else(|| "".to_string());
            
        let arg = files::ListFolderArg::new(path);
        let result = files::list_folder(&self.client, &arg)
            .map_err(|e| Error::Provider(format!("Dropbox list failed: {}", e)))?
            .map_err(|e| Error::Provider(format!("Dropbox list error: {}", e)))?;

        Ok(result.entries.into_iter().map(Self::map_metadata).collect())
    }

    async fn stat(&self, path: &str) -> Result<ObjectMetadata> {
        let arg = files::GetMetadataArg::new(path.to_string());
        let result = files::get_metadata(&self.client, &arg)
            .map_err(|e| Error::Provider(format!("Dropbox stat failed: {}", e)))?
            .map_err(|e| Error::Provider(format!("Dropbox stat error: {}", e)))?;

        match result {
            Metadata::File(f) => Ok(ObjectMetadata {
                size: f.size,
                content_type: None,
                etag: Some(f.rev),
                last_modified: Some(f.server_modified),
                created_at: None,
                version_id: None,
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
        let result = files::get_temporary_link(&self.client, &arg)
            .map_err(|e| Error::Provider(format!("Dropbox presign failed: {}", e)))?
            .map_err(|e| Error::Provider(format!("Dropbox presign error: {}", e)))?;
        Ok(result.link)
    }
}
