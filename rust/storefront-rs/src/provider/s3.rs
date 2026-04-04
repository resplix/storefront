//! S3-compatible provider implementation (AWS S3, Cloudflare R2, GCS-HMAC, MinIO).

use async_trait::async_trait;
use aws_config::meta::region::RegionProviderChain;
use aws_sdk_s3::client::Client as S3Client;
use aws_sdk_s3::config::Builder as S3ConfigBuilder;
use aws_sdk_s3::config::Region;
use aws_sdk_s3::presigning::PresigningConfig;
use tokio_util::io::ReaderStream;

use std::time::Duration;

use crate::error::{Result, Error};
use super::StorageProvider;
use anyhow::Context;
use aws_sdk_s3::types::{CompletedPart, CompletedMultipartUpload};
use aws_sdk_s3::primitives::ByteStream;
use bytes::BytesMut;
use tokio::io::AsyncReadExt;

/// Config for S3-compatible provider.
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

        let shared_config = aws_config::defaults(aws_config::BehaviorVersion::latest())
            .region(region_provider)
            .credentials_provider(aws_credential_types::Credentials::new(
                opts.access_key,
                opts.secret_key,
                None,
                None,
                "static",//todo: research this(compatibility with gcs backblaze r2 gcs minio and others), we can overide in the gcs r2 depending on their idiomatic s3 configs
            ))
            .endpoint_url(opts.endpoint)
            .load()
            .await;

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

#[async_trait]
impl StorageProvider for S3Provider {
    async fn upload(
        &self, 
        path: &str, 
        data: Box<dyn tokio::io::AsyncRead + Send + Unpin + 'static>,
        content_length: Option<u64>,
    ) -> Result<String> {
        let stream = ReaderStream::new(data);
        
        let hyper_body = hyper::Body::wrap_stream(stream);
        let body = ByteStream::from_body_0_4(hyper_body);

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
        mut data: Box<dyn tokio::io::AsyncRead + Send + Unpin + 'static>,
        part_size_mb: u64,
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
        
        let chunk_size = part_size_mb as usize * 1024 * 1024;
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
}

