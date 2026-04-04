//! Local filesystem provider for development and testing.

use async_trait::async_trait;
// use std::io::Read;
use crate::error::Result;
use crate::lifecycle::{CopyRequest, ObjectInfo, ObjectMetadata};
use super::{ProviderCapabilities, ProviderClass, StorageProvider};

/// Local filesystem storage provider.
pub struct LocalProvider {
    // Configuration to be implemented
}
impl LocalProvider {
    pub fn new() -> Self {
        Self {}
    }
}

#[async_trait]
impl StorageProvider for LocalProvider {
    async fn upload(
        &self, 
        path: &str, 
        _data: Box<dyn tokio::io::AsyncRead + Send + Unpin + 'static>,
        _content_length: Option<u64>,
    ) -> Result<String> {
        // TODO: Implement local file write
        Ok(format!("local://{}", path))
    }

    async fn upload_multi_part(
        &self, 
        path: &str, 
        _data: Box<dyn tokio::io::AsyncRead + Send + Unpin + 'static>,
        _part_size_mb: u64,
    ) -> Result<String> {
        // TODO: Implement local multi-part
        Ok(format!("local://{}", path))
    }

    async fn download(&self, _path: &str) -> Result<Box<dyn tokio::io::AsyncRead + Send + Unpin>> {
        // TODO: Implement local file read
        Ok(Box::new(tokio::io::empty()))
    }

    async fn delete(&self, _path: &str) -> Result<()> {
        Ok(())
    }

    async fn exists(&self, _path: &str) -> Result<bool> {
        Ok(false)
    }

    async fn list(&self, _prefix: Option<&str>) -> Result<Vec<ObjectInfo>> {
        Ok(Vec::new())
    }

    async fn stat(&self, path: &str) -> Result<ObjectMetadata> {
        Err(crate::error::Error::NotFound(format!(
            "local provider metadata is not implemented for {}",
            path
        )))
    }

    async fn copy(&self, _request: CopyRequest) -> Result<()> {
        Err(crate::error::Error::Provider(
            "local provider copy is not implemented".to_string(),
        ))
    }

    async fn capabilities(&self) -> Result<ProviderCapabilities> {
        Ok(ProviderCapabilities {
            class: ProviderClass::Local,
            list_supported: false,
            stat_supported: false,
            copy_supported: false,
            delete_supported: false,
            native_tiering: false,
            restore_supported: false,
            presign_supported: false,
            multipart_upload: false,
        })
    }

    async fn presign_url(
        &self,
        path: &str,
        _method: &str,
        _expires_in: u64,
    ) -> Result<String> {
        Ok(format!("local://{}", path))
    }
}
