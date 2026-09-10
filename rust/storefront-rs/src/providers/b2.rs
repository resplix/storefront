//! Backblaze B2 provider implementation via the S3-compatible API.

use std::sync::Arc;

use async_trait::async_trait;
use tokio::io::AsyncRead;

use crate::error::{Error, Result};
use crate::lifecycle::{CopyRequest, ObjectInfo, ObjectMetadata, RestoreStatus};
use crate::pipeline::{MultipartSink, MultipartUploadId, MultipartPart};

use super::{ProviderCapabilities, ProviderClass, S3Provider, S3ProviderOptions, StorageProvider};

/// Backblaze B2 wrapper around the generic S3 provider.
#[derive(Clone)]
pub struct B2Provider {
    inner: S3Provider,
}

impl B2Provider {
    pub async fn new(
        bucket: &str,
        access_key: &str,
        secret_key: &str,
        endpoint: Option<String>,
        region: Option<String>,
    ) -> Result<Self> {
        let endpoint = endpoint.ok_or_else(|| {
            Error::Config(
                "backblaze b2 requires a custom S3 endpoint in config.endpoint or credentials.s3_endpoint"
                    .to_string(),
            )
        })?;

        let inner = S3Provider::new(S3ProviderOptions {
            endpoint,
            region: region.unwrap_or_else(|| "us-west-004".to_string()),
            bucket: bucket.to_string(),
            access_key: access_key.to_string(),
            secret_key: secret_key.to_string(),
            force_path_style: true,
        })
        .await?;

        Ok(Self { inner })
    }
}

#[async_trait]
impl StorageProvider for B2Provider {
    async fn upload(
        &self,
        path: &str,
        data: Box<dyn AsyncRead + Send + Sync + Unpin + 'static>,
        content_length: Option<u64>,
    ) -> Result<String> {
        self.inner.upload(path, data, content_length).await
    }

    async fn upload_multi_part(
        &self,
        path: &str,
        data: Box<dyn AsyncRead + Send + Sync + Unpin + 'static>,
        part_size_mb: u64,
    ) -> Result<String> {
        self.inner.upload_multi_part(path, data, part_size_mb).await
    }

    async fn fetch_range(
        &self,
        path: &str,
        range: crate::providers::ByteRange,
    ) -> Result<bytes::Bytes> {
        self.inner.fetch_range(path, range).await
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

    async fn list(&self, prefix: Option<&str>) -> Result<Vec<ObjectInfo>> {
        self.inner.list(prefix).await
    }

    async fn stat(&self, path: &str) -> Result<ObjectMetadata> {
        self.inner.stat(path).await
    }

    async fn copy(&self, request: CopyRequest) -> Result<()> {
        self.inner.copy(request).await
    }

    async fn capabilities(&self) -> Result<ProviderCapabilities> {
        Ok(ProviderCapabilities {
            class: ProviderClass::S3Compatible,
            list_supported: true,
            stat_supported: true,
            copy_supported: true,
            delete_supported: true,
            native_tiering: false,
            restore_supported: false,
            presign_supported: true,
            multipart_upload: true,
            range_fetch_supported: true,
            batch_range_fetch_supported: false,
            parallel_range_fetch_supported: false,
            range_upload_supported: false,
            max_range_fetch_size: None,
            max_batch_ranges: None,
        })
    }

    async fn restore(&self, path: &str) -> Result<RestoreStatus> {
        Err(crate::error::Error::Provider(format!(
            "backblaze b2 does not expose a native restore flow through the current storefront s3-compatible preset for {}",
            path
        )))
    }

    async fn presign_url(&self, path: &str, method: &str, expires_in: u64) -> Result<String> {
        self.inner.presign_url(path, method, expires_in).await
    }

    fn as_multipart_sink(&self) -> Option<Arc<dyn MultipartSink>> {
        Some(Arc::new(self.clone()))
    }
}

#[async_trait]
impl MultipartSink for B2Provider {
    async fn begin(&self, path: &str) -> Result<MultipartUploadId> {
        self.inner.begin(path).await
    }

    async fn upload_part(
        &self,
        upload_id: &MultipartUploadId,
        part_number: u32,
        data: Arc<[u8]>,
    ) -> Result<MultipartPart> {
        self.inner.upload_part(upload_id, part_number, data).await
    }

    async fn commit(
        &self,
        upload_id: &MultipartUploadId,
        parts: Vec<MultipartPart>,
    ) -> Result<()> {
        self.inner.commit(upload_id, parts).await
    }

    async fn abort(&self, upload_id: &MultipartUploadId) -> Result<()> {
        self.inner.abort(upload_id).await
    }
}
