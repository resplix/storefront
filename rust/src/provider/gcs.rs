//! Google Cloud Storage provider implementation.

use async_trait::async_trait;
use std::io::Read;
use crate::error::Result;
use super::StorageProvider;

/// Google Cloud Storage provider.
pub struct GCSProvider {
    // Configuration to be implemented
}

#[async_trait]
impl StorageProvider for GCSProvider {
    async fn upload(&self, path: &str, data: Box<dyn Read + Send>) -> Result<String> {
        // TODO: Implement GCS upload
        Ok(format!("gcs://{}", path))
    }

    async fn download(&self, path: &str) -> Result<Vec<u8>> {
        // TODO: Implement GCS download
        Ok(Vec::new())
    }

    async fn delete(&self, path: &str) -> Result<()> {
        // TODO: Implement GCS delete
        Ok(())
    }

    async fn exists(&self, path: &str) -> Result<bool> {
        // TODO: Implement GCS exists check
        Ok(false)
    }

    async fn presign_url(
        &self,
        path: &str,
        method: &str,
        expires_in: u64,
    ) -> Result<String> {
        // TODO: Implement GCS presigning
        Ok(format!(
            "https://storage.googleapis.com/{}?method={}&expires={}",
            path, method, expires_in
        ))
    }
}
