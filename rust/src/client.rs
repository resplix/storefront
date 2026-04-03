//! Storefront client for unified storage operations.

use crate::config::{Config, Provider, GcsBackend};
use crate::error::Result;
use crate::path::{Category, PathResolver, DefaultResolver};
use crate::presign::PresignedUrl;
use crate::provider::{StorageProvider, S3Provider, S3ProviderOptions, R2Provider, GCSProvider, GcsNativeProvider};
use std::io::Read;
use std::sync::Arc;
use bytes::Bytes;

/// Storefront storage client.
pub struct Client {
    config: Config,
    path_resolver: Arc<dyn PathResolver>,
    provider: Box<dyn StorageProvider>,
}

impl Client {
    /// Create a new Storefront client.
    pub async fn new(config: Config) -> Result<Self> {
        let provider: Box<dyn StorageProvider> = match config.provider {
            //aws s3 certainly right?
            //
            Provider::S3 => {
                let endpoint = config.endpoint.clone().unwrap_or_else(|| "".to_string());
                Box::new(S3Provider::new(S3ProviderOptions {
                    endpoint,
                    region: config.region.clone().unwrap_or_else(|| "us-east-1".to_string()),
                    bucket: config.bucket.clone(),
                    access_key: config.credentials["access_key"].as_str().unwrap_or("").to_string(),
                    secret_key: config.credentials["secret_key"].as_str().unwrap_or("").to_string(),
                    force_path_style: true,
                }).await?)
            }
            Provider::R2 => {
                let account_id = config.credentials["account_id"].as_str().unwrap_or("");
                let access_key = config.credentials["access_key"].as_str().unwrap_or("");
                let secret_key = config.credentials["secret_key"].as_str().unwrap_or("");
                // r2 wraps the s3 provider, so we can reuse the same logic for both
                Box::new(R2Provider::new(account_id, &config.bucket, access_key, secret_key).await?)
            }
            Provider::GCS => {
                if let Some(GcsBackend::GoogleNative) = config.gcs_backend {
                    let credentials_file = config.credentials["credentials_file"].as_str();
                    Box::new(GcsNativeProvider::new(&config.bucket, credentials_file).await?)
                } else {
                    let access_key = config.credentials["access_key"].as_str().unwrap_or("");
                    let secret_key = config.credentials["secret_key"].as_str().unwrap_or("");
                    Box::new(GCSProvider::new(&config.bucket, access_key, secret_key).await?)
                }
            }
            Provider::Local => {
                // Local provider not implemented yet
                Box::new(S3Provider::new(S3ProviderOptions {
                    endpoint: "http://localhost:9000".to_string(),
                    region: config.region.clone().unwrap_or_else(|| "local".to_string()),
                    bucket: config.bucket.clone(),
                    access_key: config.credentials["access_key"].as_str().unwrap_or("").to_string(),
                    secret_key: config.credentials["secret_key"].as_str().unwrap_or("").to_string(),
                    force_path_style: true,
                }).await?)
            }
        };

        Ok(Client {
            config,
            path_resolver: Arc::new(DefaultResolver),
            provider,
        })
    }

    /// Create a client with a custom path resolver.
    pub fn with_resolver(
        config: Config,
        resolver: Arc<dyn PathResolver>,
        provider: Box<dyn StorageProvider>,
    ) -> Self {
        Client {
            config,
            path_resolver: resolver,
            provider,
        }
    }

    /// Generate a storage path for the given parameters.
    pub fn path_for(
        &self,
        user_id: &str,
        category: Category,
        filename: Option<&str>,
    ) -> String {
        self.path_resolver.resolve(user_id, category, filename)
    }

    /// Upload data to storage.
    pub async fn upload(&self, path: &str, data: Box<dyn Read + Send>) -> Result<String> {
        self.provider.upload(path, data).await
    }

    /// Download data from storage.
    pub async fn download(&self, path: &str) -> Result<Bytes> {
        self.provider.download(path).await
    }

    /// Delete data from storage.
    pub async fn delete(&self, path: &str) -> Result<()> {
        self.provider.delete(path).await
    }

    /// Check if an object exists.
    pub async fn exists(&self, path: &str) -> Result<bool> {
        self.provider.exists(path).await
    }

    /// Generate a presigned URL for temporary access.
    pub async fn presign_url(
        &self,
        path: &str,
        method: &str,
        expires_in: u64,
    ) -> Result<PresignedUrl> {
        let url = self.provider.presign_url(path, method, expires_in).await?;
        Ok(PresignedUrl {
            url,
            expires_at: chrono::Utc::now() + chrono::Duration::seconds(expires_in as i64),
        })
    }

    /// Get the underlying configuration.
    pub fn config(&self) -> &Config {
        &self.config
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Provider;

    #[test]
    fn test_client_creation() {
        let config = Config::new(Provider::Local, "test-bucket");
        let client = Client::new(config);
        assert_eq!(client.config().bucket, "test-bucket");
    }

    #[test]
    fn test_path_generation() {
        let config = Config::new(Provider::Local, "test-bucket");
        let client = Client::new(config);
        let path = client.path_for("user-123", Category::Avatars, Some("avatar.jpg"));
        assert!(path.contains("user-123"));
        assert!(path.contains("avatars"));
    }
}
