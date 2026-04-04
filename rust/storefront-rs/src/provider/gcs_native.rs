//! Google Cloud Storage native provider (GCS SDK).
 
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use google_cloud_storage::client::{Storage, StorageControl};
use google_cloud_storage::model::Object;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio_stream::wrappers::ReceiverStream;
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
            .map_err(|e| Error::Provider(format!("gcs native client init failed: {}", e)))?;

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
            .write_object(self.current_bucket_resource(), path, bytes::Bytes::from(buf))
            .send_buffered()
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
        let mut reader = self
            .client
            .read_object(self.current_bucket_resource(), path)
            .send()
            .await
            .map_err(|e| Error::Provider(format!("gcs native download failed: {}", e)))?;

        let (tx, rx) =
            tokio::sync::mpsc::channel::<std::result::Result<bytes::Bytes, std::io::Error>>(1);

        tokio::spawn(async move {
            while let Some(chunk_res) = reader.next().await {
                match chunk_res {
                    Ok(chunk) => {
                        if tx.send(Ok(chunk)).await.is_err() {
                            break;
                        }
                    }
                    Err(e) => {
                        let _ = tx.send(Err(std::io::Error::other(e.to_string()))).await;
                        break;
                    }
                }
            }
        });

        let stream = ReceiverStream::new(rx);
        Ok(Box::new(tokio_util::io::StreamReader::new(stream)))
    }

    async fn delete(&self, path: &str) -> Result<()> {
        self.control_client
            .delete_object()
            .set_bucket(self.current_bucket_resource())
            .set_object(path)
            .send()
            .await
            .map_err(|e| Error::Provider(format!("gcs native delete failed: {}", e)))?;

        Ok(())
    }

    async fn exists(&self, path: &str) -> Result<bool> {
        match self
            .control_client
            .get_object()
            .set_bucket(self.current_bucket_resource())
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
        let parent = self.current_bucket_resource();
        let mut page_token = String::new();
        let mut objects = Vec::new();

        loop {
            let mut request = self
                .control_client
                .list_objects()
                .set_parent(parent.clone())
                .set_page_size(1000);

            if let Some(prefix) = prefix {
                request = request.set_prefix(prefix);
            }

            if !page_token.is_empty() {
                request = request.set_page_token(page_token.clone());
            }

            let response = request
                .send()
                .await
                .map_err(|e| Error::Provider(format!("gcs native list failed: {}", e)))?;

            objects.extend(response.objects.into_iter().map(object_to_info));

            if response.next_page_token.is_empty() {
                break;
            }
            page_token = response.next_page_token;
        }

        Ok(objects)
    }

    async fn stat(&self, path: &str) -> Result<ObjectMetadata> {
        let object = self
            .control_client
            .get_object()
            .set_bucket(self.current_bucket_resource())
            .set_object(path)
            .send()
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
                .control_client
                .rewrite_object()
                .set_source_bucket(source_bucket.clone())
                .set_source_object(request.from_path.clone())
                .set_destination_bucket(destination_bucket.clone())
                .set_destination_name(request.to_path.clone());

            if let Some(tier) = request.storage_tier.as_ref() {
                operation = operation.set_destination(
                    Object::new()
                        .set_bucket(destination_bucket.clone())
                        .set_name(request.to_path.clone())
                        .set_storage_class(gcs_tier_name(tier)),
                );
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
}
