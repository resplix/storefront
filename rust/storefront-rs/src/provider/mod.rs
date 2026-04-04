//! Storage provider implementations.

pub mod r2;
pub mod gcs;
pub mod gcs_native;
pub mod s3;
pub mod local;

pub use s3::{S3Provider, S3ProviderOptions};
pub use r2::R2Provider;
pub use gcs::GCSProvider;
pub use gcs_native::{GcsNativeProvider, GcsNativeProviderOptions};

use async_trait::async_trait;
use crate::error::Result;

/// Trait for storage provider implementations.
#[async_trait]
pub trait StorageProvider: Send + Sync {
    /// Upload data to the specified path.
    /// Upload data from an async stream to the given path.
    ///
    /// # Zero-Copy Streaming
    /// If `content_length` is provided, the provider can stream data directly to the cloud
    /// with minimal memory overhead (typically ~64KB).
    ///
    /// # Buffering Fallback
    /// If `content_length` is `None`, the provider may have to buffer the entire stream
    /// in memory to calculate the size before sending the HTTP request (S3/GCS requirement for standard PUT).
    /// Use `upload_multi_part` or the high-level `Client::upload` to automatically handle large/unknown streams
    /// via chunked multipart uploads.
    async fn upload(
        &self, 
        path: &str, 
        data: Box<dyn tokio::io::AsyncRead + Send + Unpin + 'static>,
        content_length: Option<u64>,
    ) -> Result<String>;

    /// Upload data using multipart/resumable strategy for large or unknown-size streams.
    ///
    /// This method allows fine-grained control over the `part_size` (chunk size).
    /// It ensures that only one part is held in memory at a time, making it ideal for 
    /// massive files (e.g., 100GB+) or infinite streams (e.g., database dumps).
    async fn upload_multi_part(
        &self, 
        path: &str, 
        data: Box<dyn tokio::io::AsyncRead + Send + Unpin + 'static>,
        part_size: u64,
    ) -> Result<String>;

    /// Download data from the specified path.
    async fn download(&self, path: &str) -> Result<Box<dyn tokio::io::AsyncRead + Send + Unpin>>;

    /// Delete data at the specified path.
    async fn delete(&self, path: &str) -> Result<()>;

    /// Check if object exists.
    async fn exists(&self, path: &str) -> Result<bool>;

    /// Generate a presigned URL for temporary access.
    async fn presign_url(
        &self,
        path: &str,
        method: &str,
        expires_in: u64,
    ) -> Result<String>;
}
