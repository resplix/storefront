//! Google Cloud Storage provider (S3-compatible via HMAC credentials)

use async_trait::async_trait;
use crate::error::Result;
use super::{S3Provider, S3ProviderOptions, StorageProvider};

/// GCS wrapper around generic S3 provider.
pub struct GCSProvider {
    inner: S3Provider,
}

impl GCSProvider {
    pub async fn new(bucket: &str, access_key: &str, secret_key: &str) -> Result<Self> {
        let endpoint = "https://storage.googleapis.com".to_string();

        let inner = S3Provider::new(S3ProviderOptions {
            endpoint,
            region: "auto".to_string(),
            bucket: bucket.to_string(),
            access_key: access_key.to_string(),
            secret_key: secret_key.to_string(),
            force_path_style: false,
        }).await?;

        Ok(Self { inner })
    }
}

#[async_trait]
impl StorageProvider for GCSProvider {
    /// Upload data from an async stream to the given path.
    ///
    /// # Arguments
    /// * `content_length` - The exact size of the data in bytes.
    ///   **Always provide this when known.** Without it, the SDK may have to buffer
    ///   data in memory to calculate size before uploading.
    ///   Obtain via: `let length = file.metadata().await?.len();`
    async fn upload(
        &self, 
        path: &str, 
        data: Box<dyn AsyncRead + Send + Unpin + 'static>,
        content_length: Option<u64>,
    ) -> Result<String> {
        self.inner.upload(path, data, content_length).await
    }

    async fn upload_multi_part(
        &self, 
        path: &str, 
        data: Box<dyn tokio::io::AsyncRead + Send + Unpin + 'static>,
        part_size: u64,
    ) -> Result<String> {
        self.inner.upload_multi_part(path, data, part_size).await
    }

    async fn download(&self, path: &str) -> Result<Box<dyn tokio::io::AsyncRead + Send + Unpin>> {
        self.inner.download(path).await
    }

    async fn delete(&self, path: &str) -> Result<()> {
        self.inner.delete(path).await
    }

    async fn exists(&self, path: &str) -> Result<bool> {
        self.inner.exists(path).await
    }

    async fn presign_url(&self, path: &str, method: &str, expires_in: u64) -> Result<String> {
        self.inner.presign_url(path, method, expires_in).await
    }
}

