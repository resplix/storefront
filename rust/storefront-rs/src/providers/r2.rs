//! Cloudflare R2 provider implementation.

use async_trait::async_trait;
use tokio::io::AsyncRead;
use std::sync::Arc;

use crate::error::Result;
use crate::lifecycle::{CopyRequest, ObjectInfo, ObjectMetadata, RestoreStatus};
use crate::pipeline::{MultipartSink, MultipartUploadId, MultipartPart};
use super::{ProviderCapabilities, ProviderClass, S3Provider, S3ProviderOptions, StorageProvider};

/// Cloudflare R2 provider implementation.
#[derive(Clone)]
pub struct R2Provider {
    inner: S3Provider,
}

impl R2Provider {
    pub async fn new(account_id: &str, access_key: &str, secret_key: &str, bucket: &str, is_eu: bool, is_fedramp: bool) -> Result<Self> {
        //Default (Global/US) Endpoint: https://<ACCOUNT_ID>.r2.cloudflarestorage.com 
        //EU Jurisdiction Endpoint: https://<ACCOUNT_ID>.eu.r2.cloudflarestorage.com 

        //Using the wrong endpoint is a common source of errors. For example, if you create a bucket with the EU jurisdiction but continue using the default endpoint, the S3 client will fail to locate it because the bucket simply doesn't exist at that address .

        // Complete List of Jurisdiction-Specific Endpoints
        // Cloudflare supports several regional endpoints. Besides the default and EU, there is also an endpoint for FedRAMP compliance .

        // Jurisdiction / Region	Endpoint URL Format
        // Default (Global/US)	https://<ACCOUNT_ID>.r2.cloudflarestorage.com 
        // European Union (EU)	https://<ACCOUNT_ID>.eu.r2.cloudflarestorage.com 
        // FedRAMP	https://<ACCOUNT_ID>.fedramp.r2.cloudflarestorage.com 
        let endpoint = if is_eu {
            format!("https://{}.r2.eu.cloudflarestorage.com", account_id)
        } else if is_fedramp {
            format!("https://{}.r2.fedramp.cloudflarestorage.com", account_id)
        } else {
            format!("https://{}.r2.cloudflarestorage.com", account_id)
        };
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
            "r2 does not expose a native restore flow for {}",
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
impl MultipartSink for R2Provider {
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
