//! Local filesystem provider for development and testing.

use async_trait::async_trait;
use std::io::Read;
use crate::error::Result;
use super::StorageProvider;

/// Local filesystem storage provider.
pub struct LocalProvider {
    // Configuration to be implemented
}

#[async_trait]
impl StorageProvider for LocalProvider {
    async fn upload(&self, _path: &str, _data: Box<dyn Read + Send>) -> Result<String> {
        // TODO: Implement local file write
        Ok(format!("local://{}", _path))
    }

    async fn download(&self, _path: &str) -> Result<Vec<u8>> {
        // TODO: Implement local file read
        Ok(Vec::new())
    }

    async fn delete(&self, _path: &str) -> Result<()> {
        // TODO: Implement local file delete
        Ok(())
    }

    async fn exists(&self, _path: &str) -> Result<bool> {
        // TODO: Implement local file exists check
        Ok(false)
    }

    async fn presign_url(
        &self,
        path: &str,
        _method: &str,
        _expires_in: u64,
    ) -> Result<String> {
        // Local storage doesn't need presigning in production context
        Ok(format!("file://{}", path))
    }
}
