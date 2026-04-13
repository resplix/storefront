/// Google Cloud Storage native provider (google-cloud-storage 1.10.0).
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use google_cloud_storage::client::{Storage, StorageControl};
use google_cloud_storage::model::Object;
use std::sync::Arc;
use tokio::io::{AsyncRead, AsyncReadExt};
use google_cloud_storage::http::resumable_upload_client::{ChunkSize, UploadStatus};
use google_cloud_storage::http::objects::upload::{Media, UploadObjectRequest, UploadType};
use google_cloud_storage::client::Client;
use google_cloud_storage::sign::{SignedURLOptions, SignedURLMethod};
use std::time::Duration;
use request;

use crate::error::{Error, Result};
use crate::lifecycle::{CopyRequest, ObjectInfo, ObjectMetadata, StorageTier};
use crate::pipeline::MultipartSink;
use super::{ProviderCapabilities, ProviderClass, StorageProvider};

#[derive(Debug, Clone)]
pub struct GcsNativeProviderOptions {
    pub bucket: String,
    pub credentials_file: Option<String>,
    pub project_id: Option<String>,
}

#[derive(Clone)]
pub struct GcsNativeProvider {
    /// Data-plane: write_object, read_object.
    storage: Storage,
    /// Admin-plane: get_object, delete_object, list_objects, rewrite_object.
    control: StorageControl,
    bucket: String,
}

impl GcsNativeProvider {
    pub async fn new(opts: GcsNativeProviderOptions) -> Result<Self> {
        if let Some(ref path) = opts.credentials_file {
            std::env::set_var("GOOGLE_APPLICATION_CREDENTIALS", path);
        }

        let storage = Storage::builder()
            .build()
            .await
            .map_err(|e| Error::Provider(format!("gcs storage client init failed: {e}")))?;

        let control = StorageControl::builder()
            .build()
            .await
            .map_err(|e| Error::Provider(format!("gcs control client init failed: {e}")))?;

        Ok(Self { storage, control, bucket: opts.bucket })
    }
        // Add a helper method to create a resumable upload client from a session URL
    fn create_resumable_client(&self, session_url: String) -> ResumableUploadClient {
        let http_client = reqwest::Client::new();
        ResumableUploadClient::new(session_url, http_client)
    }

    /// StorageControl requires bucket in "projects/_/buckets/<name>" form.
    fn bucket_resource(&self, bucket: &str) -> String {
        format!("projects/_/buckets/{bucket}")
    }

    fn current_bucket_resource(&self) -> String {
        self.bucket_resource(&self.bucket)
    }

    /// Storage::read_object / write_object take bucket in the same resource form.
    fn bucket_path(&self) -> String {
        self.current_bucket_resource()
    }

    fn as_multipart_sink(&self) -> Option<Arc<dyn MultipartSink>> {
        None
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

fn is_not_found(msg: &str) -> bool {
    let l = msg.to_ascii_lowercase();
    l.contains("not found") || l.contains("404")
}

fn nonempty(s: String) -> Option<String> {
    if s.is_empty() { None } else { Some(s) }
}

// Timestamp fields are accessed via methods (.seconds(), .nanos()), not fields.
fn to_info(obj: &Object) -> ObjectInfo {
    let last_modified = obj
        .update_time
        .as_ref()
        .and_then(|ts| DateTime::<Utc>::from_timestamp(ts.seconds(), ts.nanos() as u32));
    ObjectInfo {
        path: obj.name.clone(),
        size_bytes: obj.size.max(0) as u64,
        last_modified,
        etag: nonempty(obj.etag.clone()),
        storage_class: nonempty(obj.storage_class.clone()),
    }
}

fn to_metadata(obj: &Object) -> ObjectMetadata {
    let last_modified = obj
        .update_time
        .as_ref()
        .and_then(|ts| DateTime::<Utc>::from_timestamp(ts.seconds(), ts.nanos() as u32));
    ObjectMetadata {
        path: obj.name.clone(),
        size_bytes: obj.size.max(0) as u64,
        last_modified,
        etag: nonempty(obj.etag.clone()),
        storage_class: nonempty(obj.storage_class.clone()),
        metadata: obj.metadata.clone().into_iter().collect(),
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
            .map_err(|e| Error::Provider(format!("gcs read failed: {e}")))?;

        // Storage::write_object(bucket_resource, object_name, payload).send_buffered()
        let source = bytes::Bytes::from(buf);
        self.storage
            .write_object(&self.bucket_path(), path, source)
            .send_buffered()
            .await
            .map_err(|e| Error::Provider(format!("gcs upload failed: {e}")))?;

        Ok(path.to_string())
    }

    async fn upload_multi_part(
        &self,
        path: &str,
        mut data: Box<dyn AsyncRead + Send + Unpin + 'static>,
        _part_size_mb: u64,
    ) -> Result<String> {
        // v1.10.0 doesn't expose a stable chunked resumable API — buffer and use buffered write.
        let mut buf = Vec::new();
        data.read_to_end(&mut buf)
            .await
            .map_err(|e| Error::Provider(format!("gcs read failed: {e}")))?;

        let source = bytes::Bytes::from(buf);
        self.storage
            .write_object(&self.bucket_path(), path, source)
            .send_buffered()
            .await
            .map_err(|e| Error::Provider(format!("gcs upload (multi) failed: {e}")))?;

        Ok(path.to_string())
    }

    async fn download(&self, path: &str) -> Result<Box<dyn tokio::io::AsyncRead + Send + Unpin>> {
        // read_object(bucket_resource, object_name).send() → stream of Bytes
        let mut stream = self
            .storage
            .read_object(&self.bucket_path(), path)
            .send()
            .await
            .map_err(|e| Error::Provider(format!("gcs download failed: {e}")))?;

        let mut buf = Vec::new();
        while let Some(chunk) = stream.next().await.transpose()
            .map_err(|e| Error::Provider(format!("gcs stream read failed: {e}")))?
        {
            buf.extend_from_slice(&chunk);
        }

        Ok(Box::new(std::io::Cursor::new(buf)))
    }

    async fn delete(&self, path: &str) -> Result<()> {
        self.control
            .delete_object()
            .set_bucket(&self.bucket)
            .set_object(path)
            .send()
            .await
            .map_err(|e| Error::Provider(format!("gcs delete failed: {e}")))?;
        Ok(())
    }

    async fn exists(&self, path: &str) -> Result<bool> {
        match self
            .control
            .get_object()
            .set_bucket(&self.bucket)
            .set_object(path)
            .send()
            .await
        {
            Ok(_) => Ok(true),
            Err(e) => {
                let msg = e.to_string();
                if is_not_found(&msg) {
                    Ok(false)
                } else {
                    Err(Error::Provider(format!("gcs exists check failed: {msg}")))
                }
            }
        }
    }

    async fn list(&self, prefix: Option<&str>) -> Result<Vec<ObjectInfo>> {
        // list_objects on StorageControl returns ListObjectsResponse directly (not a stream).
        // It has a .objects field. For pagination, check .next_page_token and loop.
        let mut objects = Vec::new();
        let mut page_token = String::new();

        loop {
            let mut builder = self
                .control
                .list_objects()
                .set_parent(&self.current_bucket_resource());

            if let Some(p) = prefix {
                builder = builder.set_prefix(p);
            }

            if !page_token.is_empty() {
                builder = builder.set_page_token(&page_token);
            }

            let response = builder
                .send()
                .await
                .map_err(|e| Error::Provider(format!("gcs list failed: {e}")))?;

            for obj in &response.objects {
                objects.push(to_info(obj));
            }

            page_token = response.next_page_token.clone();
            if page_token.is_empty() {
                break;
            }
        }

        Ok(objects)
    }

    async fn stat(&self, path: &str) -> Result<ObjectMetadata> {
        let obj = self
            .control
            .get_object()
            .set_bucket(&self.bucket)
            .set_object(path)
            .send()
            .await
            .map_err(|e| Error::Provider(format!("gcs stat failed: {e}")))?;

        Ok(to_metadata(&obj))
    }

    async fn copy(&self, request: CopyRequest) -> Result<()> {
        let src_bucket = request.source_bucket.as_deref().unwrap_or(&self.bucket);
        let dst_bucket = request.destination_bucket.as_deref().unwrap_or(&self.bucket);

        let mut rewrite_token = String::new();

        loop {
            // rewrite_object: set_source_bucket / set_source_object are the source,
            // set_destination_bucket is the dest bucket,
            // set_destination is the dest Object model (name + optional storage class).
            let mut dest_obj = Object::new().set_name(&request.to_path);
            if let Some(tier) = request.storage_tier.as_ref() {
                dest_obj = dest_obj.set_storage_class(gcs_tier_name(tier));
            }

            let mut op = self
                .control
                .rewrite_object()
                .set_source_bucket(src_bucket)
                .set_source_object(&request.from_path)
                .set_destination_bucket(dst_bucket)
                .set_destination(dest_obj);

            if !rewrite_token.is_empty() {
                op = op.set_rewrite_token(&rewrite_token);
            }

            let resp = op
                .send()
                .await
                .map_err(|e| Error::Provider(format!("gcs copy failed: {e}")))?;

            if resp.done {
                return Ok(());
            }

            rewrite_token = resp.rewrite_token;
            if rewrite_token.is_empty() {
                return Err(Error::Provider(
                    "gcs copy did not complete and returned no rewrite token".to_string(),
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

async fn presign_url(&self, path: &str, method: &str, expires_in: u64) -> Result<String> {
    // Map the HTTP method string to the crate's SignedURLMethod enum
    let method_enum = match method.to_uppercase().as_str() {
        "GET" => SignedURLMethod::GET,
        "PUT" => SignedURLMethod::PUT,
        "DELETE" => SignedURLMethod::DELETE,
        "HEAD" => SignedURLMethod::HEAD,
        _ => return Err(Error::Provider(format!("Unsupported HTTP method: {}", method))),
    };
    
    // Create signed URL options
    let options = SignedURLOptions {
        method: method_enum,
        expires: Duration::from_secs(expires_in),
        ..Default::default()
    };
    
    // Generate the signed URL
    let url = self.storage
        .signed_url(&self.bucket, path, &options)
        .await
        .map_err(|e| Error::Provider(format!("Failed to generate signed URL: {e}")))?;
    
    Ok(url)
}

    fn as_multipart_sink(&self) -> Option<Arc<dyn crate::pipeline::MultipartSink>> {
        Some(Arc::new(self.clone()))
    }
}

use google_cloud_storage::http::resumable_upload_client::{ResumableUploadClient, UploadStatus};
use reqwest;

#[async_trait]
impl MultipartSink for GcsNativeProvider {
    async fn begin(&self, path: &str) -> Result<MultipartUploadId> {
        // Generate a unique session ID
        let session_id = uuid::Uuid::new_v4().to_string();
        
        Ok(MultipartUploadId {
            upload_id: session_id,
            path: path.to_string(),
        })
    }

    async fn upload_part(
        &self,
        upload_id: &MultipartUploadId,
        part_number: u32,
        data: Arc<[u8]>,
    ) -> Result<MultipartPart> {
        // Upload each part as a temporary object
        let part_path = format!("{}.part{}", upload_id.path, part_number);
        
        self.storage
            .upload_object(
                &UploadObjectRequest {
                    bucket: self.bucket.clone(),
                    name: Some(part_path.clone()),
                    ..Default::default()
                },
                data.to_vec(),
                &UploadType::Simple(Media::new(&part_path)),
            )
            .await
            .map_err(|e| Error::Provider(format!("Failed to upload part {part_number}: {e}")))?;
        
        Ok(MultipartPart {
            part_number,
            etag: None, // GCS doesn't provide ETags for individual parts
        })
    }

    async fn commit(
        &self,
        upload_id: &MultipartUploadId,
        parts: Vec<MultipartPart>,
    ) -> Result<()> {
        // Compose all parts into the final object
        let mut source_objects = Vec::new();
        
        for part in &parts {
            source_objects.push(ComposeSourceObject {
                name: format!("{}.part{}", upload_id.path, part.part_number),
                ..Default::default()
            });
        }
        
        self.storage
            .compose_object(
                &ComposeObjectRequest {
                    bucket: self.bucket.clone(),
                    object: upload_id.path.clone(),
                    source_objects,
                    ..Default::default()
                },
            )
            .await
            .map_err(|e| Error::Provider(format!("Failed to compose parts: {e}")))?;
        
        // Clean up temporary parts
        for part in parts {
            let part_path = format!("{}.part{}", upload_id.path, part.part_number);
            let _ = self.storage
                .delete_object(&DeleteObjectRequest {
                    bucket: self.bucket.clone(),
                    object: part_path,
                    ..Default::default()
                })
                .await;
        }
        
        Ok(())
    }

    async fn abort(&self, upload_id: &MultipartUploadId) -> Result<()> {
        // List and delete all temporary parts
        let prefix = format!("{}.part", upload_id.path);
        let objects = self.storage
            .list_objects(&ListObjectsRequest {
                bucket: self.bucket.clone(),
                prefix: Some(prefix),
                ..Default::default()
            })
            .await?;
        
        for object in objects.items {
            self.storage
                .delete_object(&DeleteObjectRequest {
                    bucket: self.bucket.clone(),
                    object: object.name,
                    ..Default::default()
                })
                .await?;
        }
        
        Ok(())
    }
}