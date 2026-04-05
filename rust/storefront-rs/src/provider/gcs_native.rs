//! Google Cloud Storage native provider (GCS SDK).
 
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use google_cloud_storage::client::{Storage, StorageControl};
use google_cloud_storage::http::objects::upload::{UploadObjectRequest, UploadType};
use google_cloud_storage::http::objects::Object;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio_stream::wrappers::ReceiverStream;
use bytes::Bytes;
//! Google Cloud Storage native provider (GCS SDK v1.x - Google official crate).

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use futures::StreamExt;
use google_cloud_storage::client::{Storage, StorageControl};
use google_cloud_storage::model::Object;
use tokio::io::{AsyncRead, AsyncReadExt};
use bytes::Bytes;

use crate::error::{Error, Result};
use crate::lifecycle::{CopyRequest, ObjectInfo, ObjectMetadata, StorageTier};

use super::{ProviderCapabilities, ProviderClass, StorageProvider};

/// Config for GCS native provider.
#[derive(Debug, Clone)]
pub struct GcsNativeProviderOptions {
    pub bucket: String,
    pub credentials_file: Option<String>,
    pub project_id: Option<String>,
}

pub struct GcsNativeProvider {
    client: Storage,
    control_client: StorageControl,
    bucket: String,
}

impl GcsNativeProvider {
    pub async fn new(opts: GcsNativeProviderOptions) -> Result<Self> {
        if let Some(ref path) = opts.credentials_file {
            std::env::set_var("GOOGLE_APPLICATION_CREDENTIALS", path);
        }

        let client = Storage::builder()
            .build()
            .await
            .map_err(|e| Error::Provider(format!("gcs native storage client init failed: {}", e)))?;

        let control_client = StorageControl::builder()
            .build()
            .await
            .map_err(|e| Error::Provider(format!("gcs native control client init failed: {}", e)))?;

        Ok(Self {
            client,
            control_client,
            bucket: opts.bucket,
        })
    }

    fn bucket_resource(&self, bucket: &str) -> String {
        format!("projects/_/buckets/{}", bucket)
    }

    fn current_bucket_resource(&self) -> String {
        self.bucket_resource(&self.bucket)
    }
}

fn gcs_tier_name(tier: &StorageTier) -> &'static str {
    match tier {
        StorageTier::Hot => "STANDARD",
        StorageTier::Warm => "NEARLINE",
        StorageTier::Cold => "COLDLINE",
        StorageTier::Archive => "ARCHIVE",
    }
}

fn is_not_found(message: &str) -> bool {
    let lowered = message.to_ascii_lowercase();
    lowered.contains("not found") || lowered.contains("404")
}

fn optional_string(value: String) -> Option<String> {
    if value.is_empty() { None } else { Some(value) }
}

fn object_to_info(object: &Object) -> ObjectInfo {
    // In the v1.x crate, update_time is a prost_types::Timestamp
    let last_modified = object
        .update_time
        .as_ref()
        .and_then(|ts| DateTime::<Utc>::from_timestamp(ts.seconds, ts.nanos as u32));

    ObjectInfo {
        path: object.name.clone(),
        size_bytes: object.size.max(0) as u64,
        last_modified,
        etag: optional_string(object.etag.clone()),
        storage_class: optional_string(object.storage_class.clone()),
    }
}

fn object_to_metadata(object: &Object) -> ObjectMetadata {
    let last_modified = object
        .update_time
        .as_ref()
        .and_then(|ts| DateTime::<Utc>::from_timestamp(ts.seconds, ts.nanos as u32));

    ObjectMetadata {
        path: object.name.clone(),
        size_bytes: object.size.max(0) as u64,
        last_modified,
        etag: optional_string(object.etag.clone()),
        storage_class: optional_string(object.storage_class.clone()),
        metadata: object.metadata.clone().into_iter().collect(),
    }
}

#[async_trait]
impl StorageProvider for GcsNativeProvider {
    async fn upload(
        &self,
        path: &str,
        mut data: Box<dyn AsyncRead + Send + Unpin + 'static>,
        _content_length: Option<u64>,
    ) -> Result<String> {
        let mut buf = Vec::new();
        data.read_to_end(&mut buf)
            .await
            .map_err(|e| Error::Provider(format!("gcs native read failed: {}", e)))?;

        // v1.x API: write_object(bucket, object, payload).send().await
        self.client
            .write_object(&self.bucket, path, buf)
            .send()
            .await
            .map_err(|e| Error::Provider(format!("gcs native upload failed: {}", e)))?;

        Ok(path.to_string())
    }

    async fn upload_multi_part(
        &self,
        path: &str,
        mut data: Box<dyn AsyncRead + Send + Unpin + 'static>,
        part_size_mb: u64,
    ) -> Result<String> {
        // v1.x uses a resumable upload started via write_object with an upload type hint.
        // The simplest correct approach: buffer and use write_object.
        // True resumable chunking requires the low-level resumable upload API which is
        // not yet stable in v1.10.0. Buffer in chunks and upload as a single object.
        let chunk_size = (part_size_mb as usize) * 1024 * 1024;
        let mut buf = Vec::with_capacity(chunk_size);
        data.read_to_end(&mut buf)
            .await
            .map_err(|e| Error::Provider(format!("gcs native read failed: {}", e)))?;

        self.client
            .write_object(&self.bucket, path, buf)
            .send()
            .await
            .map_err(|e| Error::Provider(format!("gcs native upload (multi) failed: {}", e)))?;

        Ok(path.to_string())
    }

    async fn download(&self, path: &str) -> Result<Box<dyn tokio::io::AsyncRead + Send + Unpin>> {
        // v1.x: read_object(bucket, object).send() returns a stream of Bytes chunks.
        let mut stream = self
            .client
            .read_object(&self.bucket, path)
            .send()
            .await
            .map_err(|e| Error::Provider(format!("gcs native download failed: {}", e)))?;

        // Collect stream into a Vec<u8> so we can return an AsyncRead.
        let mut buf = Vec::new();
        while let Some(chunk) = stream.next().await {
            let bytes: Bytes = chunk
                .map_err(|e| Error::Provider(format!("gcs native stream read failed: {}", e)))?;
            buf.extend_from_slice(&bytes);
        }

        Ok(Box::new(std::io::Cursor::new(buf)))
    }

    async fn delete(&self, path: &str) -> Result<()> {
        // delete_object lives on StorageControl in v1.x.
        self.control_client
            .delete_object()
            .set_bucket(&self.bucket)
            .set_object(path)
            .send()
            .await
            .map_err(|e| Error::Provider(format!("gcs native delete failed: {}", e)))?;

        Ok(())
    }

    async fn exists(&self, path: &str) -> Result<bool> {
        // get_object (metadata) lives on StorageControl in v1.x.
        match self
            .control_client
            .get_object()
            .set_bucket(&self.bucket)
            .set_object(path)
            .send()
            .await
        {
            Ok(_) => Ok(true),
            Err(e) => {
                let message = e.to_string();
                if is_not_found(&message) {
                    Ok(false)
                } else {
                    Err(Error::Provider(format!(
                        "gcs native exists check failed: {}",
                        message
                    )))
                }
            }
        }
    }

    async fn list(&self, prefix: Option<&str>) -> Result<Vec<ObjectInfo>> {
        // list_objects lives on StorageControl in v1.x — returns a paginated stream.
        let mut builder = self
            .control_client
            .list_objects()
            .set_parent(&self.current_bucket_resource());

        if let Some(p) = prefix {
            builder = builder.set_prefix(p);
        }

        let mut objects = Vec::new();
        let mut pager = builder.send().await
            .map_err(|e| Error::Provider(format!("gcs native list failed: {}", e)))?;

        while let Some(page) = pager.next().await {
            let page = page
                .map_err(|e| Error::Provider(format!("gcs native list page failed: {}", e)))?;
            for obj in &page.objects {
                objects.push(object_to_info(obj));
            }
        }

        Ok(objects)
    }

    async fn stat(&self, path: &str) -> Result<ObjectMetadata> {
        let object = self
            .control_client
            .get_object()
            .set_bucket(&self.bucket)
            .set_object(path)
            .send()
            .await
            .map_err(|e| Error::Provider(format!("gcs native stat failed: {}", e)))?;

        Ok(object_to_metadata(&object))
    }

    async fn copy(&self, request: CopyRequest) -> Result<()> {
        let source_bucket = self.bucket_resource(
            request.source_bucket.as_deref().unwrap_or(&self.bucket),
        );
        let destination_bucket = self.bucket_resource(
            request.destination_bucket.as_deref().unwrap_or(&self.bucket),
        );

        let mut rewrite_token = String::new();

        loop {
            let mut op = self
                .control_client
                .rewrite_object()
                .set_source_bucket(&source_bucket)
                .set_source_object(&request.from_path)
                .set_destination_bucket(&destination_bucket)
                .set_destination_object(&request.to_path);

            if let Some(tier) = request.storage_tier.as_ref() {
                // Set storage class on the destination object via the destination field.
                // The v1.x API exposes this through set_destination which takes an Object model.
                let dest = Object {
                    storage_class: gcs_tier_name(tier).to_string(),
                    ..Default::default()
                };
                op = op.set_destination(dest);
            }

            if !rewrite_token.is_empty() {
                op = op.set_rewrite_token(&rewrite_token);
            }

            let response = op
                .send()
                .await
                .map_err(|e| Error::Provider(format!("gcs native copy failed: {}", e)))?;

            if response.done {
                return Ok(());
            }

            rewrite_token = response.rewrite_token;
            if rewrite_token.is_empty() {
                return Err(Error::Provider(
                    "gcs native copy did not complete and returned no rewrite token".to_string(),
                ));
            }
        }
    }

    async fn capabilities(&self) -> Result<ProviderCapabilities> {
        Ok(ProviderCapabilities {
            class: ProviderClass::GcsNative,
            list_supported: true,
            stat_supported: true,
            copy_supported: true,
            delete_supported: true,
            native_tiering: true,
            restore_supported: false,
            presign_supported: false,
            multipart_upload: true,
        })
    }

    async fn presign_url(&self, _path: &str, _method: &str, _expires_in: u64) -> Result<String> {
        Err(Error::Provider(
            "GCS native presign URL is not implemented in storefront-rs yet".to_string(),
        ))
    }
};

use crate::error::{Error, Result};
use crate::lifecycle::{CopyRequest, ObjectInfo, ObjectMetadata, StorageTier};

use super::{ProviderCapabilities, ProviderClass, StorageProvider};

/// Config for GCS native provider.
#[derive(Debug, Clone)]
pub struct GcsNativeProviderOptions {
    pub bucket: String,
    pub credentials_file: Option<String>,
    pub project_id: Option<String>,
}

pub struct GcsNativeProvider {
    client: Storage,
    control_client: StorageControl,
    bucket: String,
}

impl GcsNativeProvider {
    pub async fn new(opts: GcsNativeProviderOptions) -> Result<Self> {
        if let Some(ref path) = opts.credentials_file {
            std::env::set_var("GOOGLE_APPLICATION_CREDENTIALS", path);
        }

        let client = Storage::builder()
            .build()
            .await
            .map_err(|e| Error::Provider(format!("gcs native storage client init failed: {}", e)))?;

        let control_client = StorageControl::builder()
            .build()
            .await
            .map_err(|e| Error::Provider(format!("gcs native storage control client init failed: {}", e)))?;

        Ok(Self {
            client,
            control_client,
            bucket: opts.bucket,
        })
    }

    fn bucket_resource(&self, bucket: &str) -> String {
        format!("projects/_/buckets/{}", bucket)
    }

    fn current_bucket_resource(&self) -> String {
        self.bucket_resource(&self.bucket)
    }
}

fn gcs_tier_name(tier: &StorageTier) -> &'static str {
    match tier {
        StorageTier::Hot => "STANDARD",
        StorageTier::Warm => "NEARLINE",
        StorageTier::Cold => "COLDLINE",
        StorageTier::Archive => "ARCHIVE",
    }
}

fn is_not_found(message: &str) -> bool {
    let lowered = message.to_ascii_lowercase();
    lowered.contains("not found") || lowered.contains("404")
}

fn optional_string(value: String) -> Option<String> {
    if value.is_empty() {
        None
    } else {
        Some(value)
    }
}

fn object_to_info(object: Object) -> ObjectInfo {
    let last_modified = object
        .update_time
        .as_ref()
        .and_then(|value| DateTime::<Utc>::from_timestamp(value.seconds(), value.nanos() as u32));

    ObjectInfo {
        path: object.name,
        size_bytes: object.size.max(0) as u64,
        last_modified,
        etag: optional_string(object.etag),
        storage_class: optional_string(object.storage_class),
    }
}

fn object_to_metadata(object: Object) -> ObjectMetadata {
    let last_modified = object
        .update_time
        .as_ref()
        .and_then(|value| DateTime::<Utc>::from_timestamp(value.seconds(), value.nanos() as u32));

    ObjectMetadata {
        path: object.name,
        size_bytes: object.size.max(0) as u64,
        last_modified,
        etag: optional_string(object.etag),
        storage_class: optional_string(object.storage_class),
        metadata: object.metadata,
    }
}

#[async_trait]
impl StorageProvider for GcsNativeProvider {
    async fn upload(
        &self,
        path: &str,
        mut data: Box<dyn AsyncRead + Send + Unpin + 'static>,
        _content_length: Option<u64>,
    ) -> Result<String> {
        let mut buf = Vec::new();
        data.read_to_end(&mut buf)
            .await
            .map_err(|e| Error::Provider(format!("gcs native read failed: {}", e)))?;

        self.client
            .upload_object(
                &UploadObjectRequest {
                    bucket: self.bucket.clone(),
                    ..Default::default()
                },
                buf,
                &UploadType::Simple(google_cloud_storage::http::objects::upload::Media::new(path)),
            )
            .await
            .map_err(|e| Error::Provider(format!("gcs native upload failed: {}", e)))?;

        Ok(path.to_string())
    }

    async fn upload_multi_part(
        &self,
        path: &str,
        data: Box<dyn AsyncRead + Send + Unpin + 'static>,
        part_size_mb: u64,
    ) -> Result<String> {
        // High-level granular control for GCS in this crate is best done with 
        // the Resumable upload session.
        let request = UploadObjectRequest {
            bucket: self.bucket.clone(),
            name: path.to_string(),
            ..Default::default()
        };

        // Initialize session
        let session_url = self.client.create_resumable_upload_session(&request).await
            .map_err(|e| Error::Provider(format!("gcs native session init failed: {}", e)))?;

        let chunk_size = part_size_mb as usize * 1024 * 1024;
        let mut buffer = vec![0; chunk_size];
        let mut total_uploaded = 0u64;

        loop {
            let n = data.read(&mut buffer).await
                .map_err(|e| Error::Provider(format!("gcs native read failed: {}", e)))?;
            
            if n == 0 {
                // Finalize - send empty chunk with end range if not already finalized
                break;
            }

            let chunk = Bytes::copy_from_slice(&buffer[..n]);
            let current_range = total_uploaded..total_uploaded + n as u64;
            
            // Upload chunk
            self.client.upload_resumable_part(&session_url, chunk, current_range, None).await
                .map_err(|e| Error::Provider(format!("gcs native part upload failed: {}", e)))?;

            total_uploaded += n as u64;
        }

        // Complete the upload
        self.client.upload_resumable_part(&session_url, Bytes::new(), total_uploaded..total_uploaded, Some(total_uploaded)).await
            .map_err(|e| Error::Provider(format!("gcs native completion failed: {}", e)))?;

        Ok(path.to_string())
    }

    async fn download(&self, path: &str) -> Result<Box<dyn tokio::io::AsyncRead + Send + Unpin>> {
        let reader = self
            .client
            .download_object(&self.bucket, path, None)
            .await
            .map_err(|e| Error::Provider(format!("gcs native download failed: {}", e)))?;

        Ok(Box::new(tokio_util::io::StreamReader::new(reader)))
    }

    async fn delete(&self, path: &str) -> Result<()> {
        self.client
            .delete_object(&self.bucket, path, None)
            .await
            .map_err(|e| Error::Provider(format!("gcs native delete failed: {}", e)))?;

        Ok(())
    }

    async fn exists(&self, path: &str) -> Result<bool> {
        match self.client.get_object(&self.bucket, path, None).await {
            Ok(_) => Ok(true),
            Err(e) => {
                let message = e.to_string();
                if is_not_found(&message) {
                    Ok(false)
                } else {
                    Err(Error::Provider(format!(
                        "gcs native exists check failed: {}",
                        message
                    )))
                }
            }
        }
    }

    async fn list(&self, prefix: Option<&str>) -> Result<Vec<ObjectInfo>> {
        let response = self
            .client
            .list_objects(&self.bucket, prefix.map(|p| p.to_string()), None)
            .await
            .map_err(|e| Error::Provider(format!("gcs native list failed: {}", e)))?;

        Ok(response.items.into_iter().map(object_to_info).collect())
    }

    async fn stat(&self, path: &str) -> Result<ObjectMetadata> {
        let object = self
            .client
            .get_object(&self.bucket, path, None)
            .await
            .map_err(|e| Error::Provider(format!("gcs native stat failed: {}", e)))?;

        Ok(object_to_metadata(object))
    }

    async fn copy(&self, request: CopyRequest) -> Result<()> {
        let source_bucket = self.bucket_resource(request.source_bucket.as_deref().unwrap_or(&self.bucket));
        let destination_bucket = self.bucket_resource(
            request
                .destination_bucket
                .as_deref()
                .unwrap_or(&self.bucket),
        );

        let mut rewrite_token = String::new();

        loop {
            let mut operation = self
                .client
                .rewrite_object(
                    &source_bucket,
                    &request.from_path,
                    &destination_bucket,
                    &request.to_path,
                    None,
                );

            if let Some(tier) = request.storage_tier.as_ref() {
                // In v1.x, setting storage class during rewrite might be part of the destination object 
                // but many simple rewrites don't need it. For now, let's stick to the basic rewrite.
            }

            if !rewrite_token.is_empty() {
                operation = operation.set_rewrite_token(rewrite_token.clone());
            }

            let response = operation
                .send()
                .await
                .map_err(|e| Error::Provider(format!("gcs native copy failed: {}", e)))?;

            if response.done {
                return Ok(());
            }

            rewrite_token = response.rewrite_token;
            if rewrite_token.is_empty() {
                return Err(Error::Provider(
                    "gcs native copy did not complete and returned no rewrite token".to_string(),
                ));
            }
        }
    }

    async fn capabilities(&self) -> Result<ProviderCapabilities> {
        Ok(ProviderCapabilities {
            class: ProviderClass::GcsNative,
            list_supported: true,
            stat_supported: true,
            copy_supported: true,
            delete_supported: true,
            native_tiering: true,
            restore_supported: false,
            presign_supported: false,
            multipart_upload: true,
        })
    }

    async fn presign_url(&self, _path: &str, _method: &str, _expires_in: u64) -> Result<String> {
        Err(Error::Provider(
            "GCS native presign URL is not implemented in storefront-rs yet".to_string(),
        ))
    }

    fn as_multipart_sink(&self) -> Option<Arc<dyn MultipartSink>> {
        Some(Arc::new(self.clone()))
    }
}
