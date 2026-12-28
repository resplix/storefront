/// Google Cloud Storage native provider (google-cloud-storage v1.10.0).
///
/// Uses the official Google Cloud Rust SDK with two clients:
/// - `Storage`: data-plane operations (read_object, write_object)
/// - `StorageControl`: control-plane operations (get_object, delete_object, list_objects, compose_object, rewrite_object)

use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use google_cloud_storage::client::{Storage, StorageControl};
use google_cloud_storage::model::Object;
use tokio::io::{AsyncRead, AsyncReadExt};
use bytes::Bytes;
use futures::StreamExt;
use google_cloud_storage::model_ext::ReadRange;

use crate::error::{Error, Result};
use crate::lifecycle::{CopyRequest, ObjectInfo, ObjectMetadata, StorageTier};
use crate::pipeline::{MultipartSink, MultipartUploadId, MultipartPart};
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
    /// Control-plane: get_object, delete_object, list_objects, compose_object, rewrite_object.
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

    /// StorageControl and Storage require bucket in "projects/_/buckets/<name>" form.
    fn bucket_resource(&self) -> String {
        format!("projects/_/buckets/{}", self.bucket)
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

/// Convert a google_cloud_wkt::Timestamp to DateTime<Utc>.
/// Timestamp fields are private — use .seconds() and .nanos() accessor methods.
/// Also implements TryFrom<Timestamp> for DateTime<Utc>.
fn ts_to_datetime(ts: &google_cloud_wkt::Timestamp) -> Option<DateTime<Utc>> {
    DateTime::<Utc>::try_from(*ts).ok()
}

/// Convert a protobuf Object to our ObjectInfo.
fn to_info(obj: &Object) -> ObjectInfo {
    let last_modified = obj.update_time.as_ref().and_then(ts_to_datetime);
    ObjectInfo {
        path: obj.name.clone(),
        size_bytes: obj.size.max(0) as u64,
        last_modified,
        etag: nonempty(obj.etag.clone()),
        storage_class: nonempty(obj.storage_class.clone()),
    }
}

fn to_metadata(obj: &Object) -> ObjectMetadata {
    let last_modified = obj.update_time.as_ref().and_then(ts_to_datetime);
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
        mut data: Box<dyn AsyncRead + Send + Sync + Unpin + 'static>,
        _content_length: Option<u64>,
    ) -> Result<String> {
        let mut buf = Vec::new();
        data.read_to_end(&mut buf)
            .await
            .map_err(|e| Error::Provider(format!("gcs read failed: {e}")))?;

        let source = bytes::Bytes::from(buf);
        self.storage
            .write_object(&self.bucket_resource(), path, source)
            .send_buffered()
            .await
            .map_err(|e| Error::Provider(format!("gcs upload failed: {e}")))?;

        Ok(path.to_string())
    }

    async fn upload_multi_part(
        &self,
        path: &str,
        mut data: Box<dyn AsyncRead + Send + Sync + Unpin + 'static>,
        part_size_mb: u64,
    ) -> Result<String> {
        let part_size = part_size_mb.max(1).saturating_mul(1024 * 1024) as usize;
        let upload = MultipartSink::begin(self, path).await?;
        let mut parts = Vec::new();
        let result = async {
            let mut part_number = 1u32;
            loop {
                let mut buf = vec![0; part_size];
                let mut filled = 0;
                while filled < part_size {
                    let n = data.read(&mut buf[filled..]).await
                        .map_err(|e| Error::Provider(format!("gcs multipart read failed: {e}")))?;
                    if n == 0 { break; }
                    filled += n;
                }
                if filled == 0 { break; }
                buf.truncate(filled);
                parts.push(MultipartSink::upload_part(self, &upload, part_number, Arc::from(buf)).await?);
                part_number += 1;
                if filled < part_size { break; }
            }
            MultipartSink::commit(self, &upload, parts).await?;
            Ok(path.to_string())
        }.await;
        if result.is_err() { let _ = MultipartSink::abort(self, &upload).await; }
        result
    }

    async fn fetch_range(
        &self,
        path: &str,
        range: crate::providers::ByteRange,
    ) -> Result<Bytes> {
        let read_range = ReadRange::segment(range.start, range.end - range.start + 1);
        let mut stream = self
            .storage
            .read_object(&self.bucket_resource(), path)
            .set_read_range(read_range)
            .send()
            .await
            .map_err(|err| Error::Provider(format!("range fetch failed: {}", err)))?;

        let mut data = Vec::new();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk
                .map_err(|err| Error::Provider(format!("range body read failed: {}", err)))?;
            data.extend_from_slice(&chunk);
        }

        Ok(Bytes::from(data))
    }

    async fn download(&self, path: &str) -> Result<Box<dyn tokio::io::AsyncRead + Send + Unpin>> {
        // read_object().send() returns a ReadObjectResponse which is a stream of bytes::Bytes.\n        // We must collect all chunks into a single buffer.
        let mut stream = self
            .storage
            .read_object(&self.bucket_resource(), path)
            .send()
            .await
            .map_err(|e| Error::Provider(format!("gcs download failed: {e}")))?;

        let mut buf = Vec::new();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|e| Error::Provider(format!("gcs stream read failed: {e}")))?;
            buf.extend_from_slice(&chunk);
        }

        Ok(Box::new(std::io::Cursor::new(buf)))
    }

    async fn delete(&self, path: &str) -> Result<()> {
        self.control
            .delete_object()
            .set_bucket(&self.bucket_resource())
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
            .set_bucket(&self.bucket_resource())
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
        let mut objects = Vec::new();
        let mut page_token = String::new();

        loop {
            let mut builder = self
                .control
                .list_objects()
                .set_parent(&self.bucket_resource());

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
            .set_bucket(&self.bucket_resource())
            .set_object(path)
            .send()
            .await
            .map_err(|e| Error::Provider(format!("gcs stat failed: {e}")))?;

        Ok(to_metadata(&obj))
    }

    async fn copy(&self, request: CopyRequest) -> Result<()> {
        let src_bucket = request.source_bucket.as_deref().unwrap_or(&self.bucket);
        let dst_bucket = request.destination_bucket.as_deref().unwrap_or(&self.bucket);

        let src_resource = format!("projects/_/buckets/{src_bucket}");
        let dst_resource = format!("projects/_/buckets/{dst_bucket}");

        let mut rewrite_token = String::new();

        loop {
            let mut dest_obj = Object::default();
            dest_obj.name = request.to_path.clone();
            if let Some(tier) = request.storage_tier.as_ref() {
                dest_obj.storage_class = gcs_tier_name(tier).to_string();
            }

            let mut op = self
                .control
                .rewrite_object()
                .set_source_bucket(&src_resource)
                .set_source_object(&request.from_path)
                .set_destination_bucket(&dst_resource)
                .set_destination_name(&request.to_path);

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
            range_fetch_supported: true,
            batch_range_fetch_supported: false,
            parallel_range_fetch_supported: false,
            range_upload_supported: false,
            max_range_fetch_size: None,
            max_batch_ranges: None,
        })
    }

    async fn presign_url(&self, path: &str, _method: &str, _expires_in: u64) -> Result<String> {
        // The official google-cloud-storage gRPC SDK (v1.10.0) does not expose
        // a signed URL API — that requires the JSON API / service account key signing.
        Err(Error::Provider(format!(
            "gcs native gRPC SDK does not support presigned URLs for {path}"
        )))
    }

    fn as_multipart_sink(&self) -> Option<Arc<dyn crate::pipeline::MultipartSink>> {
        Some(Arc::new(self.clone()))
    }
}

/// MultipartSink implementation using GCS compose_object on StorageControl.
///
/// Strategy: upload each part as a temporary object via write_object,
/// then atomically compose them into the final object, then cleanup temps.
/// GCS compose supports up to 32 source objects per call; for >32 parts
/// we compose in a tree fashion.
#[async_trait]
impl MultipartSink for GcsNativeProvider {
    async fn begin(&self, path: &str) -> Result<MultipartUploadId> {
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
        // Upload each part as a temporary object.
        let part_path = format!("__storefront_tmp/{}/{:08}", upload_id.upload_id, part_number);
        let payload = bytes::Bytes::from(data.to_vec());

        self.storage
            .write_object(&self.bucket_resource(), &part_path, payload)
            .send_buffered()
            .await
            .map_err(|e| Error::Provider(format!("gcs upload part {part_number} failed: {e}")))?;

        Ok(MultipartPart {
            part_number,
            etag: None,
        })
    }

    async fn commit(
        &self,
        upload_id: &MultipartUploadId,
        parts: Vec<MultipartPart>,
    ) -> Result<()> {
        if parts.is_empty() {
            return Ok(());
        }

        // Build the list of source objects for compose.
        // GCS compose_object supports up to 32 source objects per call.
        let mut source_names: Vec<String> = parts
            .iter()
            .map(|p| format!("__storefront_tmp/{}/{:08}", upload_id.upload_id, p.part_number))
            .collect();

        // If we have more than 32 parts, compose in batches of 32 into intermediates,
        // then compose the intermediates into the final object.
        let mut batch_round = 0u32;
        while source_names.len() > 32 {
            let mut next_sources = Vec::new();
            for (i, chunk) in source_names.chunks(32).enumerate() {
                let intermediate_name = format!(
                    "__storefront_tmp/{}/intermediate_{}_{:04}",
                    upload_id.upload_id, batch_round, i
                );

                let mut source_objects = Vec::new();
                for name in chunk {
                    let mut src = google_cloud_storage::model::compose_object_request::SourceObject::default();
                    src.name = name.clone();
                    source_objects.push(src);
                }

                let mut dest_obj = Object::default();
                dest_obj.bucket = self.bucket_resource();
                dest_obj.name = intermediate_name.clone();

                self.control
                    .compose_object()
                    .set_destination(dest_obj)
                    .set_source_objects(source_objects)
                    .send()
                    .await
                    .map_err(|e| Error::Provider(format!("gcs compose batch failed: {e}")))?;

                // Cleanup the sources from this batch
                for name in chunk {
                    let _ = self.control
                        .delete_object()
                        .set_bucket(&self.bucket_resource())
                        .set_object(name)
                        .send()
                        .await;
                }

                next_sources.push(intermediate_name);
            }
            source_names = next_sources;
            batch_round += 1;
        }

        // Final compose into the destination object.
        let mut source_objects = Vec::new();
        for name in &source_names {
            let mut src = google_cloud_storage::model::compose_object_request::SourceObject::default();
            src.name = name.clone();
            source_objects.push(src);
        }

        let mut dest_obj = Object::default();
        dest_obj.bucket = self.bucket_resource();
        dest_obj.name = upload_id.path.clone();

        self.control
            .compose_object()
            .set_destination(dest_obj)
            .set_source_objects(source_objects)
            .send()
            .await
            .map_err(|e| Error::Provider(format!("gcs compose final failed: {e}")))?;

        // Cleanup remaining temp objects.
        for name in &source_names {
            let _ = self.control
                .delete_object()
                .set_bucket(&self.bucket_resource())
                .set_object(name)
                .send()
                .await;
        }

        Ok(())
    }

    async fn abort(&self, upload_id: &MultipartUploadId) -> Result<()> {
        // List and delete all temporary part objects.
        let prefix = format!("__storefront_tmp/{}/", upload_id.upload_id);
        let mut page_token = String::new();

        loop {
            let mut builder = self
                .control
                .list_objects()
                .set_parent(&self.bucket_resource())
                .set_prefix(&prefix);

            if !page_token.is_empty() {
                builder = builder.set_page_token(&page_token);
            }

            let response = builder
                .send()
                .await
                .map_err(|e| Error::Provider(format!("gcs abort list failed: {e}")))?;

            for obj in &response.objects {
                let _ = self.control
                    .delete_object()
                    .set_bucket(&self.bucket_resource())
                    .set_object(&obj.name)
                    .send()
                    .await;
            }

            page_token = response.next_page_token.clone();
            if page_token.is_empty() {
                break;
            }
        }

        Ok(())
    }
}
