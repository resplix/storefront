//! # Storefront
//!
//! Polyglot storage abstraction for S3-compatible backends, Azure Blob, GCS, and local storage
//! with unified path logic.

pub mod client;
pub mod config;
pub mod error;
pub mod lifecycle;
pub mod path;
pub mod pipeline;
pub mod presign;
pub mod providers;

pub use client::Client;
pub use config::Config;
pub use error::{Error, Result};
pub use lifecycle::{
    CopyRequest, LifecycleService, ObjectInfo, ObjectMetadata, RestoreRequest, RestoreState,
    RestoreStatus, StorageTier, TierRouting, TransitionRequest,
};
pub use path::{Category, DefaultResolver, PathResolver};
pub use pipeline::{
    broadcast, BroadcastChunk, BroadcastConfig, BroadcastEvent, BroadcastMode, BroadcastReport,
    BroadcastTarget, BroadcastTargetReport, BroadcastTargetState, MultipartPart,
    MultipartSink, MultipartUploadId,
};
pub use presign::PresignedUrl;
pub use providers::{ProviderCapabilities, ProviderClass};

// Re-export core types so downstream consumers can reach them directly.
pub use storefront_core;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_works() {
        assert_eq!(2 + 2, 4);
    }
}
