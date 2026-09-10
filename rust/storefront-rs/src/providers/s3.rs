//! S3-compatible provider implementation (AWS S3, Cloudflare R2, GCS-HMAC, MinIO).

use async_trait::async_trait;
use aws_config::meta::region::RegionProviderChain;
use aws_sdk_s3::client::Client as S3Client;
use aws_sdk_s3::config::Builder as S3ConfigBuilder;
use aws_sdk_s3::config::Region;
use aws_sdk_s3::presigning::PresigningConfig;
use aws_sdk_s3::types::StorageClass;
use aws_sdk_s3::types::{GlacierJobParameters, RestoreRequest as AwsRestoreRequest, Tier};
use chrono::{DateTime, Utc};
use std::sync::Arc;

use std::time::Duration;

use crate::error::{Result, Error};
use crate::lifecycle::{CopyRequest, ObjectInfo, ObjectMetadata, RestoreState, RestoreStatus, StorageTier};
use super::{ProviderCapabilities, ProviderClass, StorageProvider};
use anyhow::Context;
use aws_sdk_s3::types::{CompletedPart, CompletedMultipartUpload};
use aws_sdk_s3::primitives::ByteStream;
use bytes::{Bytes, BytesMut};
use tokio::io::AsyncReadExt;

use crate::pipeline::{MultipartSink, MultipartUploadId, MultipartPart};

/// Config for S3-compatible provider.
#[derive(Clone)]
pub struct S3Provider {
    client: S3Client,
    bucket: String,
}

#[derive(Debug, Clone)]
pub struct S3ProviderOptions {
    pub endpoint: String,
    pub region: String,
    pub bucket: String,
    pub access_key: String,
    pub secret_key: String,
    pub force_path_style: bool,
}

impl S3Provider {
    pub async fn new(opts: S3ProviderOptions) -> Result<Self> {
        let region_provider = if opts.region.is_empty() {
            RegionProviderChain::default_provider()
        } else {
            RegionProviderChain::first_try(Region::new(opts.region.clone()))
                .or_default_provider()
        };

        let config_loader = aws_config::defaults(aws_config::BehaviorVersion::latest())
            .region(region_provider)
            .credentials_provider(aws_credential_types::Credentials::new(
                opts.access_key.clone(),
                opts.secret_key.clone(),
                None,
                None,
                "static",//todo: research this(compatibility with gcs backblaze r2 gcs minio and others), we can overide in the gcs r2 depending on their idiomatic s3 configs
            ));

        let config_loader = if opts.endpoint.is_empty() {
            config_loader
        } else {
            config_loader.endpoint_url(opts.endpoint.clone())
        };

        let shared_config = config_loader.load().await;

        let s3_config = S3ConfigBuilder::from(&shared_config)
            .force_path_style(opts.force_path_style)
            .build();

        let client = S3Client::from_conf(s3_config);

        Ok(Self {
            client,
            bucket: opts.bucket,
        })
    }
}

fn smithy_to_chrono(value: &aws_smithy_types::DateTime) -> Option<DateTime<Utc>> {
    let millis = value.to_millis().ok()?;
    DateTime::<Utc>::from_timestamp_millis(millis)
}

fn tier_to_storage_class(tier: &StorageTier) -> StorageClass {
    match tier {
        StorageTier::Hot => StorageClass::Standard,
        StorageTier::Warm => StorageClass::StandardIa,
        StorageTier::Cold => StorageClass::GlacierIr,
        StorageTier::Archive => StorageClass::DeepArchive,
    }
}

fn parse_restore_status(restore: &str) -> RestoreStatus {
    if restore.contains("ongoing-request=\"true\"") {
        RestoreStatus {
            state: RestoreState::Pending,
            message: "archive restore is in progress".to_string(),
        }
    } else if restore.contains("ongoing-request=\"false\"") {
        RestoreStatus {
            state: RestoreState::Ready,
            message: "archived object already has a restored copy available".to_string(),
        }
    } else {
        RestoreStatus {
            state: RestoreState::Pending,
            message: format!("restore status reported by provider: {}", restore),
        }
    }
}

#[async_trait]
impl StorageProvider for S3Provider {
    async fn upload(
        &self, 
        path: &str, 
        mut data: Box<dyn tokio::io::AsyncRead + Send + Sync + Unpin + 'static>,
        content_length: Option<u64>,
    ) -> Result<String> {
        let mut buf = Vec::new();
        data.read_to_end(&mut buf).await
            .map_err(|e| Error::Provider(format!("read failed: {}", e)))?;
        
        let body = ByteStream::from(buf);

        let mut req = self.client
            .put_object()
            .bucket(&self.bucket)
            .key(path)
            .body(body);
            
        if let Some(cl) = content_length {
            req = req.content_length(cl as i64);
        }

        req.send()
            .await
            .map_err(|err| Error::Provider(format!("upload failed: {}", err)))?;

        Ok(path.to_string())
    }
    
    async fn upload_multi_part(
        &self, 
        path: &str, 
        mut data: Box<dyn tokio::io::AsyncRead + Send + Sync + Unpin + 'static>,
        part_size: u64,
    ) -> Result<String> {
        let bucket = &self.bucket;
        let key = path;
        
        let multipart_res = self.client
            .create_multipart_upload()
            .bucket(bucket)
            .key(key)
            .send()
            .await
            .map_err(|err| Error::Provider(format!("upload failed: {}", err)))?;

        let upload_id = multipart_res.upload_id().context("No upload ID")
            .map_err(|e| Error::Provider(e.to_string()))?;
        let mut completed_parts: Vec<CompletedPart> = Vec::new();
        
        let chunk_size = part_size as usize * 1024 * 1024;
        let mut buffer = BytesMut::with_capacity(chunk_size);

        let mut part_number = 1;
        loop {
            while buffer.len() < chunk_size {
                let n = data.read_buf(&mut buffer).await
                    .map_err(|e| Error::Provider(format!("read failed: {}", e)))?;
                if n == 0 { break; }
            }

            if buffer.is_empty() { break; }

            // Split off the first `chunk_size` bytes or all remaining bytes.
            let upload_size = buffer.len().min(chunk_size);
            let chunk = buffer.split_to(upload_size).freeze();
            let body = ByteStream::from(chunk);
            
            let upload_part_res = self.client
                .upload_part()
                .bucket(bucket)
                .key(key)
                .upload_id(upload_id)
                .part_number(part_number)
                .body(body)
                .send()
                .await
                .map_err(|err| Error::Provider(format!("Failed to upload part {}: {}", part_number, err)))?;

            completed_parts.push(
                CompletedPart::builder()
                    .e_tag(upload_part_res.e_tag().unwrap_or_default())
                    .part_number(part_number)
                    .build(),
            );

            part_number += 1;
        }

        self.client
            .complete_multipart_upload()
            .bucket(bucket)
            .key(key)
            .upload_id(upload_id)
            .multipart_upload(
                CompletedMultipartUpload::builder()
                    .set_parts(Some(completed_parts))
                    .build(),
            )
            .send()
            .await
            .map_err(|err| Error::Provider(format!("Failed to complete multipart upload: {}", err)))?;

        Ok(path.to_string())
    }
    
    async fn fetch_range(
        &self,
        path: &str,
        range: crate::providers::ByteRange,
    ) -> Result<Bytes> {
        let output = self.client
            .get_object()
            .bucket(&self.bucket)
            .key(path)
            .range(format!("bytes={}-{}", range.start, range.end))
            .send()
            .await
            .map_err(|err| Error::Provider(format!("range fetch failed: {}", err)))?;

        let data = output
            .body
            .collect()
            .await
            .map_err(|err| Error::Provider(format!("range body read failed: {}", err)))?;

        Ok(data.into_bytes())
    }

    async fn download(&self, path: &str) -> Result<Box<dyn tokio::io::AsyncRead + Send + Unpin>> {
        let output = self.client
            .get_object()
            .bucket(&self.bucket)
            .key(path)
            .send()
            .await
            .map_err(|err| crate::error::Error::Provider(format!("download failed: {}", err)))?;

        Ok(Box::new(output.body.into_async_read()))
    }

    async fn delete(&self, path: &str) -> Result<()> {
        self.client
            .delete_object()
            .bucket(&self.bucket)
            .key(path)
            .send()
            .await
            .map_err(|err| crate::error::Error::Provider(format!("delete failed: {}", err)))?;

        Ok(())
    }

    async fn exists(&self, path: &str) -> Result<bool> {
        match self.client
            .head_object()
            .bucket(&self.bucket)
            .key(path)
            .send()
            .await
        {
            Ok(_) => Ok(true),
            Err(e) => {
                let s = e.to_string();
                if s.contains("NotFound") || s.contains("404") {
                    Ok(false)
                } else {
                    Err(crate::error::Error::Provider(format!("exists check failed: {}", e)))
                }
            }
        }
    }

    async fn list(&self, prefix: Option<&str>) -> Result<Vec<ObjectInfo>> {
        let mut request = self.client.list_objects_v2().bucket(&self.bucket);
        if let Some(prefix) = prefix {
            request = request.prefix(prefix);
        }

        let mut paginator = request.into_paginator().send();
        let mut objects = Vec::new();

        while let Some(page) = paginator.next().await {
            let page = page
                .map_err(|err| Error::Provider(format!("list failed: {}", err)))?;

            for object in page.contents() {
                if let Some(key) = object.key() {
                    objects.push(ObjectInfo {
                        path: key.to_string(),
                        size_bytes: object.size().unwrap_or_default().max(0) as u64,
                        last_modified: object.last_modified().and_then(smithy_to_chrono),
                        etag: object.e_tag().map(|value| value.to_string()),
                        storage_class: object.storage_class().map(|value| value.as_str().to_string()),
                    });
                }
            }
        }

        Ok(objects)
    }

    async fn stat(&self, path: &str) -> Result<ObjectMetadata> {
        let response = self.client
            .head_object()
            .bucket(&self.bucket)
            .key(path)
            .send()
            .await
            .map_err(|err| Error::Provider(format!("stat failed: {}", err)))?;

        let metadata = response.metadata().cloned().unwrap_or_default();

        Ok(ObjectMetadata {
            path: path.to_string(),
            size_bytes: response.content_length().unwrap_or_default().max(0) as u64,
            last_modified: response.last_modified().and_then(smithy_to_chrono),
            etag: response.e_tag().map(|value| value.to_string()),
            storage_class: response.storage_class().map(|value| value.as_str().to_string()),
            metadata,
        })
    }

    async fn copy(&self, request: CopyRequest) -> Result<()> {
        let source_bucket = request
            .source_bucket
            .unwrap_or_else(|| self.bucket.clone());
        let destination_bucket = request
            .destination_bucket
            .unwrap_or_else(|| self.bucket.clone());
        let copy_source = format!("{}/{}", source_bucket, request.from_path);

        let mut operation = self.client
            .copy_object()
            .copy_source(copy_source)
            .bucket(destination_bucket)
            .key(request.to_path);

        if let Some(tier) = request.storage_tier.as_ref() {
            operation = operation.storage_class(tier_to_storage_class(tier));
        }

        operation
            .send()
            .await
            .map_err(|err| Error::Provider(format!("copy failed: {}", err)))?;

        Ok(())
    }

    async fn capabilities(&self) -> Result<ProviderCapabilities> {
        Ok(ProviderCapabilities {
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
            batch_range_fetch_supported: false,
            parallel_range_fetch_supported: false,
            range_upload_supported: false,
            max_range_fetch_size: None,
            max_batch_ranges: None,
        })
    }

    async fn restore(&self, path: &str) -> Result<RestoreStatus> {
        let head = self.client
            .head_object()
            .bucket(&self.bucket)
            .key(path)
            .send()
            .await
            .map_err(|err| Error::Provider(format!("restore status check failed: {}", err)))?;

        if let Some(restore) = head.restore() {
            return Ok(parse_restore_status(restore));
        }

        let request = AwsRestoreRequest::builder()
            .days(7)
            .glacier_job_parameters(
                GlacierJobParameters::builder()
                    .tier(Tier::Standard)
                    .build()
                    .map_err(|err| Error::Provider(format!("restore request build failed: {}", err)))?,
            )
            .build();

        match self.client
            .restore_object()
            .bucket(&self.bucket)
            .key(path)
            .restore_request(request)
            .send()
            .await
        {
            Ok(_) => Ok(RestoreStatus {
                state: RestoreState::Pending,
                message: "archive restore requested from the provider".to_string(),
            }),
            Err(err) => {
                let message = err.to_string();
                if message.contains("ObjectAlreadyInActiveTierError") {
                    Ok(RestoreStatus {
                        state: RestoreState::Ready,
                        message: "object is already available in an active tier".to_string(),
                    })
                } else {
                    Err(Error::Provider(format!("restore failed: {}", message)))
                }
            }
        }
    }

    async fn presign_url(&self, path: &str, method: &str, expires_in: u64) -> Result<String> {
        let presigner = PresigningConfig::expires_in(Duration::from_secs(expires_in))
            .map_err(|err| crate::error::Error::Provider(format!("presigning config failed: {}", err)))?;

        let signed_url = if method.eq_ignore_ascii_case("GET") {
            let signed = self.client
                .get_object()
                .bucket(&self.bucket)
                .key(path)
                .presigned(presigner)
                .await
                .map_err(|err| crate::error::Error::Provider(format!("presign failed: {}", err)))?;
            signed.uri().to_string()
        } else if method.eq_ignore_ascii_case("PUT") {
            let signed = self.client
                .put_object()
                .bucket(&self.bucket)
                .key(path)
                .presigned(presigner)
                .await
                .map_err(|err| crate::error::Error::Provider(format!("presign failed: {}", err)))?;
            signed.uri().to_string()
        } else {
            return Err(crate::error::Error::Provider(format!("unsupported presign method: {}", method)));
        };

        Ok(signed_url)
    }

    fn as_multipart_sink(&self) -> Option<Arc<dyn MultipartSink>> {
        Some(Arc::new(self.clone()))
    }
}

#[async_trait]
impl MultipartSink for S3Provider {
    async fn begin(&self, path: &str) -> Result<MultipartUploadId> {
        let multipart_res = self.client
            .create_multipart_upload()
            .bucket(&self.bucket)
            .key(path)
            .send()
            .await
            .map_err(|err| Error::Provider(format!("multipart begin failed: {}", err)))?;

        let upload_id = multipart_res.upload_id().context("No upload ID")
            .map_err(|e| Error::Provider(e.to_string()))?;

        Ok(MultipartUploadId {
            upload_id: upload_id.to_string(),
            path: path.to_string(),
        })
    }

    async fn upload_part(
        &self,
        upload_id: &MultipartUploadId,
        part_number: u32,
        data: Arc<[u8]>,
    ) -> Result<MultipartPart> {
        let body = ByteStream::from(Bytes::copy_from_slice(&data));

        let upload_part_res = self.client
            .upload_part()
            .bucket(&self.bucket)
            .key(&upload_id.path)
            .upload_id(&upload_id.upload_id)
            .part_number(part_number as i32)
            .body(body)
            .send()
            .await
            .map_err(|err| Error::Provider(format!("multipart upload part failed: {}", err)))?;

        Ok(MultipartPart {
            part_number,
            etag: upload_part_res.e_tag().map(|value| value.to_string()),
        })
    }

    async fn commit(
        &self,
        upload_id: &MultipartUploadId,
        parts: Vec<MultipartPart>,
    ) -> Result<()> {
        if parts.is_empty() {
            self.client
                .abort_multipart_upload()
                .bucket(&self.bucket)
                .key(&upload_id.path)
                .upload_id(&upload_id.upload_id)
                .send()
                .await
                .map_err(|err| Error::Provider(format!("multipart abort failed: {}", err)))?;

            self.client
                .put_object()
                .bucket(&self.bucket)
                .key(&upload_id.path)
                .body(ByteStream::from(Bytes::new()))
                .send()
                .await
                .map_err(|err| Error::Provider(format!("empty object upload failed: {}", err)))?;

            return Ok(());
        }

        let completed_parts: Vec<CompletedPart> = parts
            .into_iter()
            .map(|part| {
                CompletedPart::builder()
                    .e_tag(part.etag.unwrap_or_default())
                    .part_number(part.part_number as i32)
                    .build()
            })
            .collect();

        self.client
            .complete_multipart_upload()
            .bucket(&self.bucket)
            .key(&upload_id.path)
            .upload_id(&upload_id.upload_id)
            .multipart_upload(
                CompletedMultipartUpload::builder()
                    .set_parts(Some(completed_parts))
                    .build(),
            )
            .send()
            .await
            .map_err(|err| Error::Provider(format!("multipart commit failed: {}", err)))?;

        Ok(())
    }

    async fn abort(&self, upload_id: &MultipartUploadId) -> Result<()> {
        self.client
            .abort_multipart_upload()
            .bucket(&self.bucket)
            .key(&upload_id.path)
            .upload_id(&upload_id.upload_id)
            .send()
            .await
            .map_err(|err| Error::Provider(format!("multipart abort failed: {}", err)))?;

        Ok(())
    }
}

