//! Cloudflare R2 provider implementation.

use tokio::io::AsyncRead;
use crate::error::Result;
use super::{S3Provider, S3ProviderOptions, StorageProvider};

/// R2 wrapper around the generic S3Provider
pub struct R2Provider {
    inner: S3Provider,
}

impl R2Provider {
    pub async fn new(account_id: &str, bucket: &str, access_key: &str, secret_key: &str) -> Result<Self> {
        //can be a .eu domain so we are better of passing endpoint as a parameter
        let endpoint = format!("https://{}.r2.cloudflarestorage.com", account_id);
        let inner = S3Provider::new(S3ProviderOptions {
            endpoint,
            region: "auto".to_string(),
            bucket: bucket.to_string(),
            access_key: access_key.to_string(),
            secret_key: secret_key.to_string(),
            force_path_style: true,
        }).await?;

        Ok(Self { inner })
    }
}

#[async_trait]
impl StorageProvider for R2Provider {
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
        data: Box<dyn AsyncRead + Send + Unpin + 'static>,
        part_size_mb: u64,
    ) -> Result<String> {
        self.inner.upload_multi_part(path, data, part_size_mb).await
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
