//! Storage provider implementations.

pub mod r2;
pub mod gcs;
pub mod gcs_native;
pub mod azure;
pub mod s3;
pub mod spaces;
pub mod wasabi;
pub mod minio;
pub mod b2;
pub mod local;

#[cfg(feature = "drive")]
pub mod drive;
#[cfg(feature = "dropbox")]
pub mod dropbox;
#[cfg(feature = "onedrive")]
pub mod onedrive;

pub use s3::{S3Provider, S3ProviderOptions};
pub use r2::R2Provider;
pub use gcs::GCSProvider;
pub use gcs_native::{GcsNativeProvider, GcsNativeProviderOptions};
pub use azure::{AzureProvider, AzureProviderOptions};
pub use spaces::SpacesProvider;
pub use wasabi::WasabiProvider;
pub use minio::MinioProvider;
pub use b2::B2Provider;
pub use local::LocalProvider;

#[cfg(feature = "drive")]
pub use drive::{DriveProvider, DriveProviderOptions};
#[cfg(feature = "dropbox")]
pub use dropbox::{DropboxProvider, DropboxProviderOptions};
#[cfg(feature = "onedrive")]
pub use onedrive::{OneDriveProvider, OneDriveProviderOptions};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

use crate::error::{Error, Result};
use crate::lifecycle::{CopyRequest, ObjectInfo, ObjectMetadata as OtherObjectMetadata, RestoreStatus};
use bytes::Bytes;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderClass {
    S3Compatible,//gcs, r2, minio, ceph etc
    GcsNative,//gcs sdk, google cloud storage native api
    AzureNative,//azure blob storage native api
    Consumer,//dropbox, onedrive, google drive etc
    Local,
}

#[async_trait]
pub trait AsyncRangeStream: Send + Sync {
    /// Get the next chunk of data as a byte range.
    async fn next_chunk(&mut self) -> Result<Option<RangeData>>;
    
    /// Get total size if known.
    fn total_size(&self) -> Option<u64>;
    
    /// Get number of chunks if known.
    fn chunk_count(&self) -> Option<u64>;
}

/// Represents a byte range within an object
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ByteRange {
    pub start: u64,
    pub end: u64, // inclusive
}

impl ByteRange {
    pub fn new(start: u64, end: u64) -> Self {
        Self { start, end }
    }
    
    pub fn length(&self) -> u64 {
        self.end - self.start + 1
    }
    
    pub fn to_http_header(&self) -> String {
        format!("bytes={}-{}", self.start, self.end)
    }
}

/// Batch range request for efficient multi-range fetching
#[derive(Debug, Clone)]
pub struct BatchRangeRequest {
    pub path: String,
    pub ranges: Vec<ByteRange>,
}

/// Result of a batch range fetch
#[derive(Debug)]
pub struct BatchRangeResult {
    pub ranges: Vec<RangeData>,
}

#[derive(Debug)]
pub struct RangeData {
    pub range: ByteRange,
    pub data: Bytes,
}

/// Metadata for an object including size and checksums
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ObjectMetadata {
    pub size: u64,
    pub etag: Option<String>,
    pub last_modified: Option<chrono::DateTime<chrono::Utc>>,
    pub content_type: Option<String>,
    pub storage_class: Option<String>,
    pub checksum: Option<ChecksumInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChecksumInfo {
    pub algorithm: ChecksumAlgorithm,
    pub value: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChecksumAlgorithm {
    Crc32,
    Crc32c,
    Sha1,
    Sha256,
    Blake3,
}


#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderCapabilities {
    pub class: ProviderClass,
    pub list_supported: bool,
    pub stat_supported: bool,
    pub copy_supported: bool,
    pub delete_supported: bool,
    pub native_tiering: bool,
    pub restore_supported: bool,
    pub presign_supported: bool,
    pub multipart_upload: bool,
    // Range operation capabilities
    pub range_fetch_supported: bool,
    pub batch_range_fetch_supported: bool,
    pub parallel_range_fetch_supported: bool,
    pub range_upload_supported: bool,
    pub max_range_fetch_size: Option<u64>,
    pub max_batch_ranges: Option<u16>,
}

impl ProviderCapabilities {
    pub fn supports_lifecycle_utility(&self) -> bool {
        self.stat_supported && self.delete_supported && (self.copy_supported || self.native_tiering)
    }
}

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
        data: Box<dyn tokio::io::AsyncRead + Send + Sync + Unpin + 'static>,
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
        data: Box<dyn tokio::io::AsyncRead + Send + Sync + Unpin + 'static>,
        part_size: u64,
    ) -> Result<String>;

    /// Download a specific byte range of an object.
    /// 
    /// # Use Cases
    /// - Merkle proof verification: Fetch only sibling hashes from manifest
    /// - Parallel restore: Multiple workers fetch different ranges simultaneously
    /// - Selective restore: Fetch only needed partitions or table data
    async fn fetch_range(
        &self,
        path: &str,
        range: ByteRange,
    ) -> Result<Bytes> {
        Err(Error::Provider(format!(
            "provider does not support range fetch for {}",
            path
        )))
    }

    /// Download multiple byte ranges from the same object in a single request.
    /// 
    /// # S3 Implementation Details
    /// S3 supports this via the `Range` header with comma-separated ranges:
    /// `Range: bytes=0-1023, 2048-4095`
    /// 
    /// # Returns
    /// A vector of `(ByteRange, Bytes)` pairs, one for each requested range.
    /// The provider may return ranges in any order; the caller should check
    /// the `range` field to identify which data corresponds to which request.
    async fn fetch_batch_ranges(
        &self,
        path: &str,
        ranges: &[ByteRange],
    ) -> Result<Vec<RangeData>> {
        // Fallback to sequential fetching if batch not supported
        let mut results = Vec::with_capacity(ranges.len());
        for range in ranges {
            let data = self.fetch_range(path, *range).await?;
            results.push(RangeData {
                range: *range,
                data,
            });
        }
        Ok(results)
    }

    /// Stream an object as a series of byte ranges for parallel processing.
    /// 
    /// This is useful for:
    /// - Parallel chunk processing across multiple workers
    /// - Streaming large manifests to multiple nodes
    async fn stream_ranges(
        &self,
        path: &str,
        chunk_size: u64,
    ) -> Result<Box<dyn AsyncRangeStream + Send + Unpin>> {
        Err(Error::Provider(format!(
            "provider does not support range streaming for {}",
            path
        )))
    }

    /// Upload an object with byte-range support (for out-of-order restores).
    /// 
    /// # Important
    /// This is NOT part of standard S3 API. It's an extension for systems
    /// that support partial object overwrites (some S3-compatible systems like Dell ECS).
    /// 
    /// # Use Case
    /// Parallel physical restore where workers write to pre-allocated file offsets.
    async fn upload_range(
        &self,
        path: &str,
        range: ByteRange,
        data: Bytes,
    ) -> Result<()> {
        Err(Error::Provider(format!(
            "provider does not support range upload for {}",
            path
        )))
    }

    /// Download data from the specified path.
    async fn download(&self, path: &str) -> Result<Box<dyn tokio::io::AsyncRead + Send + Unpin>>;

    /// Delete data at the specified path.
    async fn delete(&self, path: &str) -> Result<()>;

    /// Check if object exists.
    async fn exists(&self, path: &str) -> Result<bool>;

    /// List objects for lifecycle and inventory operations.
    async fn list(&self, _prefix: Option<&str>) -> Result<Vec<ObjectInfo>> {
        Err(Error::Provider(
            "provider does not implement list/inventory operations".to_string(),
        ))
    }

    /// Fetch object metadata for lifecycle decisions.
    async fn stat(&self, path: &str) -> Result<ObjectMetadata> {
        Err(Error::Provider(format!(
            "provider does not implement metadata inspection for {}",
            path
        )))
    }

    /// Copy an object, optionally across buckets or into another storage tier.
    async fn copy(&self, request: CopyRequest) -> Result<()> {
        Err(Error::Provider(format!(
            "provider does not implement copy for {}",
            request.from_path
        )))
    }

    /// Report the provider's lifecycle-related capabilities.
    async fn capabilities(&self) -> Result<ProviderCapabilities>;

    /// Restore an archived object when the provider supports a native restore flow.
    async fn restore(&self, path: &str) -> Result<RestoreStatus> {
        Err(Error::Provider(format!(
            "provider does not implement native restore for {}",
            path
        )))
    }

    /// Generate a presigned URL for temporary access.
    async fn presign_url(
        &self,
        path: &str,
        method: &str,
        expires_in: u64,
    ) -> Result<String>;

    /// Return the provider as a `MultipartSink` for broadcast pipelines.
    fn as_multipart_sink(&self) -> Option<Arc<dyn crate::pipeline::MultipartSink>> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::{ByteRange, ProviderCapabilities, ProviderClass};

    #[test]
    fn range_capability_contract_tracks_support() {
        let caps = ProviderCapabilities {
            class: ProviderClass::S3Compatible,
            list_supported: true,
            stat_supported: true,
            copy_supported: true,
            delete_supported: true,
            native_tiering: true,
            restore_supported: true,
            presign_supported: true,
            multipart_upload: true,
            range_fetch_supported: true,
            batch_range_fetch_supported: true,
            parallel_range_fetch_supported: false,
            range_upload_supported: false,
            max_range_fetch_size: Some(64 * 1024 * 1024),
            max_batch_ranges: Some(32),
        };

        assert!(caps.range_fetch_supported);
        assert!(caps.batch_range_fetch_supported);
        assert!(!caps.parallel_range_fetch_supported);
        assert_eq!(ByteRange::new(10, 20).length(), 11);
    }
}
