//! Storefront client for unified storage operations.

use crate::config::{Config, Provider, GcsBackend};
use crate::error::Result;
use crate::path::{Category, PathResolver, DefaultResolver};
use crate::presign::PresignedUrl;
use crate::provider::{StorageProvider, S3Provider, S3ProviderOptions, R2Provider, GCSProvider, GcsNativeProvider, GcsNativeProviderOptions};
use std::io::Read;
use std::sync::Arc;

/// Lifecycle policy for storage management
#[derive(Debug, Clone)]
pub struct LifecyclePolicy {
    pub prefix: String,
    pub action: String,
    pub days_old: i32,
    pub target_tier: Option<String>,
}

pub type LifecyclePolicies = Vec<LifecyclePolicy>;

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
                    let credentials_file = config.credentials["credentials_file"].as_str().map(|s| s.to_string());
                    let project_id = config.credentials["project_id"].as_str().map(|s| s.to_string());
                    Box::new(GcsNativeProvider::new(GcsNativeProviderOptions {
                        bucket: config.bucket.clone(),
                        credentials_file,
                        project_id,
                    }).await?)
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
    pub async fn with_resolver(config: Config, resolver: Arc<dyn PathResolver>) -> Result<Self> {
        let provider: Box<dyn StorageProvider> = match config.provider {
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
                Box::new(R2Provider::new(account_id, &config.bucket, access_key, secret_key).await?)
            }
            Provider::GCS => {
                if let Some(GcsBackend::GoogleNative) = config.gcs_backend {
                    let credentials_file = config.credentials["credentials_file"].as_str().map(|s| s.to_string());
                    let project_id = config.credentials["project_id"].as_str().map(|s| s.to_string());
                    Box::new(GcsNativeProvider::new(GcsNativeProviderOptions {
                        bucket: config.bucket.clone(),
                        credentials_file,
                        project_id,
                    }).await?)
                } else {
                    let access_key = config.credentials["access_key"].as_str().unwrap_or("");
                    let secret_key = config.credentials["secret_key"].as_str().unwrap_or("");
                    Box::new(GCSProvider::new(&config.bucket, access_key, secret_key).await?)
                }
            }
            Provider::Local => {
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
            path_resolver: resolver,
            provider,
        })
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
        tracing::info!("Uploading to path: {}", path);
        let result = self.provider.upload(path, data).await;
        if let Err(ref e) = result {
            tracing::error!("Upload failed for path {}: {:?}", path, e);
        } else {
            tracing::debug!("Upload successful for path: {}", path);
        }
        result
    }

    /// Download data from storage.
    pub async fn download(&self, path: &str) -> Result<Vec<u8>> {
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

    /// Apply lifecycle policies to the storage provider.
    pub async fn apply_policies(&self, _policies: LifecyclePolicies) -> Result<()> {
        // Note: This is a placeholder. Actual implementation depends on provider capabilities.
        // For S3-compatible providers, this would use bucket lifecycle configurations.
        // For now, return not implemented error.
        Err(crate::error::Error::Provider("lifecycle policies not implemented for this provider".to_string()))
    }

    /// Create a client with primary and fallback providers.
    pub async fn with_fallback(primary_config: Config, fallback_config: Config) -> Result<Self> {
        let primary_client = Self::new(primary_config).await?;
        let _fallback_client = Self::new(fallback_config).await?;
        // For now, return primary client. Full failover logic would require a wrapper provider.
        // TODO: Implement failover provider that tries primary first, then fallback on failure.
        Ok(primary_client)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Provider;

    #[tokio::test]
    async fn test_client_creation() -> std::result::Result<(), Box<dyn std::error::Error>> {
        let config = Config::new(Provider::Local, "test-bucket");
        let client = Client::new(config).await?;
        assert_eq!(client.config().bucket, "test-bucket");
        Ok(())
    }

    #[tokio::test]
    async fn test_path_generation() -> std::result::Result<(), Box<dyn std::error::Error>> {
        let config = Config::new(Provider::Local, "test-bucket");
        let client = Client::new(config).await?;
        let path = client.path_for("user-123", Category::Avatars, Some("avatar.jpg"));
        assert!(path.contains("user-123"));
        assert!(path.contains("avatars"));
        Ok(())
    }
}
