//! Local filesystem provider for development and testing.

use async_trait::async_trait;
// use std::io::Read;
use crate::error::Result;
use super::StorageProvider;

/// Local filesystem storage provider.
pub struct LocalProvider {
    // Configuration to be implemented
}
/// Upload data from an async stream to the given path.
///
/// # Arguments
/// * `content_length` - The exact size of the data in bytes.
///   **Always provide this when known.** Without it, the SDK must buffer
///   the entire stream in memory to calculate size before uploading,
///   defeating zero-copy streaming. Obtain via:
///   ```rust
///   let length = file.metadata().await?.len();
///   
#[async_trait]
impl StorageProvider for LocalProvider {
    async fn upload(
        &self, 
        _path: &str, 
        _data: Box<dyn tokio::io::AsyncRead + Send + Unpin + 'static>,
        _content_length: Option<u64>,
    ) -> Result<String> {
        // TODO: Implement local file write
        Ok(format!("local://{}", _path))
    }

    async fn download(&self, _path: &str) -> Result<Box<dyn tokio::io::AsyncRead + Send + Unpin>> {
        // TODO: Implement local file read
        // Returning empty reader as a dummy
        Ok(Box::new(tokio::io::empty()))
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
