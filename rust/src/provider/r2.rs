//! Cloudflare R2 provider implementation.

use async_trait::async_trait;
use crate::error::Result;
use super::{S3Provider, S3ProviderOptions, StorageProvider};
use bytes::Bytes;

/// R2 wrapper around the generic S3Provider
pub struct R2Provider {
    inner: S3Provider,
}

impl R2Provider {
    pub async fn new(account_id: &str, bucket: &str, access_key: &str, secret_key: &str) -> Result<Self> {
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
    async fn upload(&self, path: &str, data: Box<dyn std::io::Read + Send>) -> Result<String> {
        self.inner.upload(path, data).await
    }

    async fn download(&self, path: &str) -> Result<Bytes> {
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


            .key(path)
            .presigned(expires_in as i64)
            .await
            .context("Failed to generate presigned URL for R2")?;
            //we will use a placeholder URL for now until we implement the actual presigning logic
        Ok(format!(
            "https://r2.example.com/{}?method={}&expires={}",
            path, method, expires_in
        ))
    }
}
