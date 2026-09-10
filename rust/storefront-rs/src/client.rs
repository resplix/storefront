//! Storefront client for unified storage operations.

use crate::config::{Config, GcsBackend, Provider};
use crate::error::Result;
use crate::lifecycle::{CopyRequest, ObjectInfo, ObjectMetadata, RestoreStatus};
use crate::path::{Category, DefaultResolver, PathResolver};
use crate::pipeline::BroadcastTarget;
use crate::presign::PresignedUrl;
use crate::providers::{
    AzureProvider, AzureProviderOptions, B2Provider, GCSProvider, GcsNativeProvider,
    GcsNativeProviderOptions, LocalProvider, MinioProvider, ProviderCapabilities, R2Provider,
    S3Provider, S3ProviderOptions, SpacesProvider, StorageProvider, WasabiProvider,
};
#[cfg(feature = "drive")]
pub use crate::providers::{DriveProvider, DriveProviderOptions};
#[cfg(feature = "dropbox")]
pub use crate::providers::{DropboxProvider, DropboxProviderOptions};
#[cfg(feature = "onedrive")]
pub use crate::providers::{OneDriveProvider, OneDriveProviderOptions};
use std::sync::Arc;
use tokio::io::AsyncRead;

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
    config: Config,//user provided config
    path_resolver: Arc<dyn PathResolver>,
    provider: Arc<dyn StorageProvider>,
}

impl Client {
    fn credential(config: &Config, key: &str) -> String {
        config.credentials[key].as_str().unwrap_or("").to_string()
    }

    /// Create a new Storefront client.
    pub async fn new(config: Config) -> Result<Self> {
        config.validate()?;

        //checks the provider key field i the json and matches it with the enum Provider
        //then builds the provider
        let provider = Self::build_provider(&config).await?;

        Ok(Client {
            config,
            path_resolver: Arc::new(DefaultResolver),
            provider,
        })
    }

    /// Create a client with a custom path resolver.
    pub async fn with_resolver(config: Config, resolver: Arc<dyn PathResolver>) -> Result<Self> {
        config.validate()?;

        let provider = Self::build_provider(&config).await?;

        Ok(Client {
            config,
            path_resolver: resolver,
            provider,
        })
    }

    /// Build a storage provider from the given config.
    async fn build_provider(config: &Config) -> Result<Arc<dyn StorageProvider>> {
        let access_key = Self::credential(config, "access_key");
        let secret_key = Self::credential(config, "secret_key");

        let provider: Arc<dyn StorageProvider> = match config.provider {
            //config.provider is a string which we match with the enum Provider
            //if it matches, we build the provider
            // we just create the config matching a particular provider and pass it to the provider
            //this is not the best way to do this, but it is the simplest way to do this
            //we can overide the default values in the config
            Provider::S3 => {
                //todo: add error handling for missing fields and alerts on mismatches
                let endpoint = config.endpoint.clone().unwrap_or_default();
                Arc::new(
                    S3Provider::new(S3ProviderOptions {
                        endpoint,
                        region: config
                            .region
                            .clone()
                            .unwrap_or_else(|| "us-east-1".to_string()),
                        bucket: config.bucket.clone(),
                        access_key,
                        secret_key,
                        force_path_style: true,
                    })
                    .await?,
                )
            }
            Provider::R2 => {
                //todo: add error handling for missing fields and alerts on mismatches
                let account_id = config.credentials["account_id"].as_str().unwrap_or("");
                let is_eu = config.credentials["is_eu"].as_bool().unwrap_or(false);
                let is_fedramp = config.credentials["is_fedramp"].as_bool().unwrap_or(false);
                Arc::new(
                    R2Provider::new(account_id, &config.bucket, &access_key, &secret_key, is_eu, is_fedramp).await?,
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
                    Arc::new(
                        GcsNativeProvider::new(GcsNativeProviderOptions {
                            bucket: config.bucket.clone(),
                            credentials_file,
                            project_id,
                        })
                        .await?,
                    )
                } else {
                    Arc::new(GCSProvider::new(&config.bucket, &access_key, &secret_key).await?)
                }
            }
            Provider::Azure => {
                let account_name = config.credentials["account_name"]
                    .as_str()
                    .map(|value| value.to_string());
                Arc::new(
                    AzureProvider::new(AzureProviderOptions {
                        container: config.bucket.clone(),
                        account_name,
                        endpoint: config.endpoint.clone(),
                    })
                    .await?,
                )
            }
            Provider::DigitalOceanSpaces => {
                Arc::new(
                    SpacesProvider::new(
                        &config.bucket,
                        &access_key,
                        &secret_key,
                        config.region.as_deref().unwrap_or("nyc3"),
                        config.endpoint.clone(),
                    )
                    .await?,
                )
            }
            Provider::Wasabi => {
                Arc::new(
                    WasabiProvider::new(
                        &config.bucket,
                        &access_key,
                        &secret_key,
                        config.region.as_deref().unwrap_or("us-east-1"),
                        config.endpoint.clone(),
                    )
                    .await?,
                )
            }
            Provider::Minio => {
                Arc::new(
                    MinioProvider::new(
                        &config.bucket,
                        &access_key,
                        &secret_key,
                        config.endpoint.clone(),
                        config.region.clone(),
                    )
                    .await?,
                )
            }
            Provider::BackblazeB2 => {
                let endpoint = config
                    .endpoint
                    .clone()
                    .or_else(|| config.credentials["s3_endpoint"].as_str().map(|value| value.to_string()));

                Arc::new(
                    B2Provider::new(
                        &config.bucket,
                        &access_key,
                        &secret_key,
                        endpoint,
                        config.region.clone(),
                    )
                    .await?,
                )
            }
            Provider::Local => {
                let base_path = config.credentials["base_path"]
                    .as_str()
                    .unwrap_or("./storage-dev");
                Arc::new(LocalProvider::with_base_path_and_bucket(
                    base_path,
                    &config.bucket,
                ))
            }
            #[cfg(feature = "drive")]
            Provider::GoogleDrive => {
                let access_token = config.credentials["oauth_access_token"]
                    .as_str()
                    .ok_or_else(|| crate::error::Error::Config("missing oauth_access_token".into()))?
                    .to_string();
                let root_folder_id = config.credentials["root_folder_id"]
                    .as_str()
                    .map(|s| s.to_string());
                Arc::new(DriveProvider::new(DriveProviderOptions {
                    access_token,
                    root_folder_id,
                }).await?)
            }
            #[cfg(not(feature = "drive"))]
            Provider::GoogleDrive => return Err(crate::error::Error::Config("drive feature not enabled".into())),
            
            #[cfg(feature = "dropbox")]
            Provider::Dropbox => {
                let token = config.credentials["token"]
                    .as_str()
                    .ok_or_else(|| crate::error::Error::Config("missing dropbox token".into()))?
                    .to_string();
                Arc::new(DropboxProvider::new(DropboxProviderOptions {
                    token,
                }))
            }
            #[cfg(not(feature = "dropbox"))]
            Provider::Dropbox => return Err(crate::error::Error::Config("dropbox feature not enabled".into())),

            #[cfg(feature = "onedrive")]
            Provider::OneDrive => {
                let access_token = config.credentials["access_token"]
                    .as_str()
                    .ok_or_else(|| crate::error::Error::Config("missing onedrive access_token".into()))?
                    .to_string();
                let drive_location = config.credentials["drive_id"]
                    .as_str()
                    .map(|s| onedrive_api::DriveLocation::from_id(onedrive_api::DriveId(s.to_string())));
                Arc::new(OneDriveProvider::new(OneDriveProviderOptions {
                    access_token,
                    drive_location,
                }))
            }
            #[cfg(not(feature = "onedrive"))]
            Provider::OneDrive => return Err(crate::error::Error::Config("onedrive feature not enabled".into())),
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

    /// Create a broadcast target for this client.
    ///
    /// This allows the client to participate in high-performance broadcast pipelines.
    /// Returns an error if the underlying provider does not support multipart uploads.
    pub fn as_broadcast_target(&self, name: &str, path: &str) -> Result<BroadcastTarget> {
        let sink = self.provider.as_multipart_sink().ok_or_else(|| {
            crate::error::Error::Provider(format!(
                "provider does not support broadcast/multipart uploads for target: {}",
                name
            ))
        })?;

        Ok(BroadcastTarget {
            name: name.to_string(),
            path: path.to_string(),
            sink,
        })
    }
    //each provider is distint in memory, borrowing the same abtsraction layers, so when we call upload on the provider, we are calling the provider's upload method
    /// Upload data to storage from an AsyncRead source (zero-copy streaming).
    pub async fn upload<R>(&self, path: &str, data: R, content_length: Option<u64>) -> Result<String>
    where
        R: AsyncRead + Send + Sync + Unpin + 'static,
    {
        const DEFAULT_PART_SIZE_MB: u64 = 5; // 5MB
        const MAX_DIRECT_UPLOAD_SIZE: u64 = 100 * 1024 * 1024; // 100MB

        match content_length {
            Some(length) if length <= MAX_DIRECT_UPLOAD_SIZE => {
                // Small file or known size <= 100MB - single upload
                tracing::info!("Using direct stream upload for path: {} ({} bytes)", path, length);
                self.provider.upload(path, Box::new(data), Some(length)).await
            }
            Some(_length) => {
                // Known size > 100MB - must use multipart
                tracing::info!("Known size exceeds 100MB, using multipart upload for path: {}", path);
                self.provider.upload_multi_part(path, Box::new(data), DEFAULT_PART_SIZE_MB).await
            }
            None => {
                // Unknown size - use multipart to avoid full-file buffering
                tracing::info!("Unknown content length, using multipart upload for path: {}", path);
                self.provider.upload_multi_part(path, Box::new(data), DEFAULT_PART_SIZE_MB).await
            }
        }
    }

    /// Upload data using multipart strategy explicitly.
    pub async fn upload_multi_part<R>(&self, path: &str, data: R, part_size_mb: u64) -> Result<String>
    where
        R: AsyncRead + Send + Sync + Unpin + 'static,
    {
        tracing::info!("Starting explicit multipart upload for path: {} (part size: {}MB)", path, part_size_mb);
        self.provider.upload_multi_part(path, Box::new(data), part_size_mb).await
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

    /// List objects to support lifecycle and inventory workflows.
    pub async fn list(&self, prefix: Option<&str>) -> Result<Vec<ObjectInfo>> {
        self.provider.list(prefix).await
    }

    /// Inspect a single object to retrieve lifecycle-relevant metadata.
    pub async fn stat(&self, path: &str) -> Result<ObjectMetadata> {
        self.provider.stat(path).await
    }

    /// Copy an object, optionally across buckets or into another storage tier.
    pub async fn copy(&self, request: CopyRequest) -> Result<()> {
        self.provider.copy(request).await
    }

    /// Report the lifecycle-related capabilities of the active provider.
    pub async fn capabilities(&self) -> Result<ProviderCapabilities> {
        self.provider.capabilities().await
    }

    /// Trigger or inspect a provider-native restore flow.
    pub async fn restore(&self, path: &str) -> Result<RestoreStatus> {
        self.provider.restore(path).await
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
