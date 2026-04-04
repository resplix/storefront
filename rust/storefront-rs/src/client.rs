//! Storefront client for unified storage operations.

use crate::config::{Config, GcsBackend, Provider};
use crate::error::Result;
use crate::path::{Category, DefaultResolver, PathResolver};
use crate::presign::PresignedUrl;
use crate::provider::{
    GCSProvider, GcsNativeProvider, GcsNativeProviderOptions, R2Provider, S3Provider,
    S3ProviderOptions, StorageProvider,
};
use tokio::io::AsyncRead;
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
        let provider = Self::build_provider(&config).await?;

        Ok(Client {
            config,
            path_resolver: Arc::new(DefaultResolver),
            provider,
        })
    }

    /// Create a client with a custom path resolver.
    pub async fn with_resolver(config: Config, resolver: Arc<dyn PathResolver>) -> Result<Self> {
        let provider = Self::build_provider(&config).await?;

        Ok(Client {
            config,
            path_resolver: resolver,
            provider,
        })
    }

    /// Build a storage provider from the given config.
    async fn build_provider(config: &Config) -> Result<Box<dyn StorageProvider>> {
        let provider: Box<dyn StorageProvider> = match config.provider {
            Provider::S3 => {
                let endpoint = config.endpoint.clone().unwrap_or_default();
                Box::new(
                    S3Provider::new(S3ProviderOptions {
                        endpoint,
                        region: config
                            .region
                            .clone()
                            .unwrap_or_else(|| "us-east-1".to_string()),
                        bucket: config.bucket.clone(),
                        access_key: config.credentials["access_key"]
                            .as_str()
                            .unwrap_or("")
                            .to_string(),
                        secret_key: config.credentials["secret_key"]
                            .as_str()
                            .unwrap_or("")
                            .to_string(),
                        force_path_style: true,
                    })
                    .await?,
                )
            }
            Provider::R2 => {
                let account_id = config.credentials["account_id"].as_str().unwrap_or("");
                let access_key = config.credentials["access_key"].as_str().unwrap_or("");
                let secret_key = config.credentials["secret_key"].as_str().unwrap_or("");
                Box::new(
                    R2Provider::new(account_id, &config.bucket, access_key, secret_key).await?,
                )
            }
            Provider::GCS => {
                if let Some(GcsBackend::GoogleNative) = config.gcs_backend {
                    let credentials_file = config.credentials["credentials_file"]
                        .as_str()
                        .map(|s| s.to_string());
                    let project_id = config.credentials["project_id"]
                        .as_str()
                        .map(|s| s.to_string());
                    Box::new(
                        GcsNativeProvider::new(GcsNativeProviderOptions {
                            bucket: config.bucket.clone(),
                            credentials_file,
                            project_id,
                        })
                        .await?,
                    )
                } else {
                    let access_key = config.credentials["access_key"].as_str().unwrap_or("");
                    let secret_key = config.credentials["secret_key"].as_str().unwrap_or("");
                    Box::new(GCSProvider::new(&config.bucket, access_key, secret_key).await?)
                }
            }
            Provider::Local => {
                Box::new(
                    S3Provider::new(S3ProviderOptions {
                        endpoint: "http://localhost:9000".to_string(),
                        region: config
                            .region
                            .clone()
                            .unwrap_or_else(|| "local".to_string()),
                        bucket: config.bucket.clone(),
                        access_key: config.credentials["access_key"]
                            .as_str()
                            .unwrap_or("")
                            .to_string(),
                        secret_key: config.credentials["secret_key"]
                            .as_str()
                            .unwrap_or("")
                            .to_string(),
                        force_path_style: true,
                    })
                    .await?,
                )
            }
        };

        Ok(provider)
    }

    /// Generate a storage path for the given parameters.
    ///
    /// Returns an error if user_id or category validation fails.
    pub fn path_for(
        &self,
        user_id: &str,
        category: Category,
        filename: Option<&str>,
    ) -> Result<String> {
        self.path_resolver
            .resolve(user_id, category, filename)
            .map_err(|e| crate::error::Error::PathGeneration(e))
    }

    /// Upload data to storage from an AsyncRead source (zero-copy streaming).
    pub async fn upload<R>(&self, path: &str, data: R, content_length: Option<u64>) -> Result<String>
    where
        R: AsyncRead + Send + Unpin + 'static,
    {
        const DEFAULT_PART_SIZE: u64 = 5 * 1024 * 1024; // 5MB
        const MAX_PART_SIZE: u64 = 5 * 1024 * 1024 * 1024; // 5GB
        tracing::info!("Uploading to path (zero-copy): {}", path);
        match content_length {
            Some(length) if length < MAX_PART_SIZE => {
                // Small file - single upload
                tracing::info!("Small file ({} bytes), using direct upload", length);
                self.provider.upload(path, Box::new(data), length).await
            }
            //if length is provided but greater than MAX_PART_SIZE (5GB)
            Some(length) if length > MAX_PART_SIZE => {
                // Large file - multipart upload
                tracing::info!("Large file ({} bytes), using multipart upload", length);
                self.provider.upload_multi_part(path, Box::new(data), DEFAULT_PART_SIZE).await
            }
            None => {
              tracing::info!("Content length is not provided, using multi-part upload for path: {}", path);
              let result = self.upload_multi_part(path, data, DEFAULT_PART_SIZE).await;
              if let Err(ref e) = result {
                    tracing::error!("Multi-part upload failed for path {}: {:?}", path, e);
                } else {
                    tracing::debug!("Multi-part upload successful for path: {}", path);
                }
                result
            }
        }
    }

    pub async fn upload_multi_part<R>(&self, path: &str, data: R, part_size: u64) -> Result<String>
    where
        R: AsyncRead + Send + Unpin + 'static,
    {
        tracing::info!("Uploading to path (zero-copy): {}", path);
        let result = self.provider.upload_multi_part(path, Box::new(data), part_size).await;
        if let Err(ref e) = result {
            tracing::error!("Upload failed for path {}: {:?}", path, e);
        } else {
            tracing::debug!("Upload successful for path: {}", path);
        }
        result
    }

    /// Upload bytes to storage (binding-friendly).
    ///
    /// This is a convenience wrapper around `upload` that accepts a `Vec<u8>`
    /// instead of `Box<dyn Read + Send>`, making it suitable for FFI/binding
    /// layers (Python, Node, etc.) where trait objects are impractical.
    pub async fn upload_bytes(&self, path: &str, data: Vec<u8>) -> Result<String> {
        let len = data.len() as u64;
        self.upload(path, std::io::Cursor::new(data), Some(len)).await
    }

    /// Download data from storage (zero-copy streaming).
    pub async fn download(&self, path: &str) -> Result<Box<dyn tokio::io::AsyncRead + Send + Unpin>> {
        self.provider.download(path).await
    }

    /// Download bytes natively from storage (binding-friendly).
    ///
    /// This is a convenience wrapper around `download` that buffers the stream
    /// natively into memory, used specifically for FFI (Python, Node).
    pub async fn download_bytes(&self, path: &str) -> Result<Vec<u8>> {
        let mut stream = self.download(path).await?;
        let mut buffer = Vec::new();
        tokio::io::AsyncReadExt::read_to_end(&mut stream, &mut buffer)
            .await
            .map_err(|e| crate::error::Error::Provider(format!("native buffer read failed: {}", e)))?;
        Ok(buffer)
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
        Err(crate::error::Error::Provider(
            "lifecycle policies not implemented for this provider".to_string(),
        ))
    }

    /// Create a client with primary and fallback providers.
    pub async fn with_fallback(primary_config: Config, fallback_config: Config) -> Result<Self> {
        let primary_client = Self::new(primary_config).await?;
        let _fallback_client = Self::new(fallback_config).await?;
        // TODO: Implement failover provider that tries primary first, then fallback on failure.
        Ok(primary_client)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Provider;

    // Note: These tests require a running local S3-compatible service (MinIO).
    // They are gated behind the `integration` cfg flag.
    // Run with: cargo test --features integration

    #[tokio::test]
    #[ignore = "requires local MinIO instance"]
    async fn test_client_creation() -> std::result::Result<(), Box<dyn std::error::Error>> {
        let config = Config::new(Provider::Local, "test-bucket");
        let client = Client::new(config).await?;
        assert_eq!(client.config().bucket, "test-bucket");
        Ok(())
    }

    #[tokio::test]
    #[ignore = "requires local MinIO instance"]
    async fn test_path_generation() -> std::result::Result<(), Box<dyn std::error::Error>> {
        let config = Config::new(Provider::Local, "test-bucket");
        let client = Client::new(config).await?;
        let path = client
            .path_for("user-123", Category::Avatars, Some("avatar.jpg"))
            .unwrap();
        assert!(path.contains("user-123"));
        assert!(path.contains("avatars"));
        Ok(())
    }
}
