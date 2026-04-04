//! S3-compatible provider implementation (AWS S3, Cloudflare R2, GCS-HMAC, MinIO).

use async_trait::async_trait;
use aws_config::meta::region::RegionProviderChain;
use aws_sdk_s3::client::Client as S3Client;
use aws_sdk_s3::config::Builder as S3ConfigBuilder;
use aws_sdk_s3::config::Region;
use aws_sdk_s3::presigning::PresigningConfig;
use tokio_util::io::ReaderStream;

use std::time::Duration;

use crate::error::Result;
use super::StorageProvider;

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
                "static",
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
    /// Upload data from an async stream to the given path.
    ///
    /// # Arguments
    /// * `content_length` - The exact size of the data in bytes.
    ///   **Always provide this when known.** Without it, the SDK may have to buffer
    ///   the entire stream (or large parts of it) in memory to calculate size before uploading.
    ///   Obtain via: `let length = file.metadata().await?.len();`
    async fn upload(
        &self, 
        path: &str, 
        data: Box<dyn tokio::io::AsyncRead + Send + Unpin + 'static>,
        content_length: Option<u64>,
    ) -> Result<String> {
        let stream = ReaderStream::new(data);
        
        let hyper_body = hyper::Body::wrap_stream(stream);
        let body = aws_sdk_s3::primitives::ByteStream::from_body_0_4(hyper_body);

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
            .map_err(|err| crate::error::Error::Provider(format!("upload failed: {}", err)))?;

        Ok(path.to_string())
    }
    
    async fn upload_multi_part(
        &self, 
        path: &str, 
        mut data: Box<dyn tokio::io::AsyncRead + Send + Unpin + 'static>,
        part_size: u64,
    ) -> Result<String> {
        let bucket = &self.bucket;
        let key = path;
        
        let multipart_res = self.client
            .create_multipart_upload()
            .bucket(bucket)
            .key(&key)
            .send()
            .await
            .map_err(|err| crate::error::Error::Provider(format!("upload failed: {}", err)))?;

        let upload_id = multipart_res.upload_id().context("No upload ID")?;
        let mut completed_parts: Vec<CompletedPart> = Vec::new();
        
        let chunk_size = part_size as usize * 1024 * 1024;
        let mut buffer = BytesMut::with_capacity(chunk_size);

        let mut part_number = 1;
        loop {
            while buffer.len() < chunk_size {
                let n = reader.read_buf(&mut buffer).await?;
                if n == 0 { break; }
            }

            if buffer.is_empty() { break; }

            let upload_size = buffer.len().min(chunk_size);
            let chunk = buffer.split_to(upload_size).freeze();
            let body = ByteStream::from(chunk);
            
            let upload_part_res = self.client
                .upload_part()
                .bucket(bucket)
                .key(&key)
                .upload_id(upload_id)
                .part_number(part_number)
                .body(body)
                .send()
                .await
                .context(format!("Failed to upload part {} to R2", part_number))?;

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
            .key(&key)
            .upload_id(upload_id)
            .multipart_upload(
                CompletedMultipartUpload::builder()
                    .set_parts(Some(completed_parts))
                    .build(),
            )
            .send()
            .await
            .context("Failed to complete multipart upload in R2")?;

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

