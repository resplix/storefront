//! Storefront client for unified storage operations.

use crate::config::Config;
use crate::error::Result;
use crate::path::{Category, PathResolver, DefaultResolver};
use crate::presign::PresignedUrl;
use std::io::Read;
use std::sync::Arc;

/// Storefront storage client.
pub struct Client {
    config: Config,
    path_resolver: Arc<dyn PathResolver>,
    // Provider will be stored here when implementations complete
}

impl Client {
    /// Create a new Storefront client.
    pub fn new(config: Config) -> Self {
        Client {
            config,
            path_resolver: Arc::new(DefaultResolver),
        }
    }

    /// Create a client with a custom path resolver.
    pub fn with_resolver(
        config: Config,
        resolver: Arc<dyn PathResolver>,
    ) -> Self {
        Client {
            config,
            path_resolver: resolver,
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
        // TODO: Route to appropriate provider based on config.provider
        Ok(format!("uploaded://{}", path))
    }

    /// Download data from storage.
    pub async fn download(&self, path: &str) -> Result<Vec<u8>> {
        // TODO: Route to appropriate provider
        Ok(Vec::new())
    }

    /// Delete data from storage.
    pub async fn delete(&self, path: &str) -> Result<()> {
        // TODO: Route to appropriate provider
        Ok(())
    }

    /// Check if an object exists.
    pub async fn exists(&self, path: &str) -> Result<bool> {
        // TODO: Route to appropriate provider
        Ok(false)
    }

    /// Generate a presigned URL for temporary access.
    pub async fn presign_url(
        &self,
        path: &str,
        method: &str,
        expires_in: u64,
    ) -> Result<PresignedUrl> {
        // TODO: Route to appropriate provider
        Ok(PresignedUrl {
            url: format!("https://example.com/{}", path),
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
