//! S3-compatible provider implementation (AWS S3, Cloudflare R2, GCS-HMAC, MinIO).

use async_trait::async_trait;
use aws_config::meta::region::RegionProviderChain;
use aws_config::retry::RetryConfig;
use aws_credential_types::Credentials;
use aws_sdk_s3::client::Client as S3Client;
use aws_sdk_s3::config::Builder as S3ConfigBuilder;
use aws_sdk_s3::presigning::PresigningConfig;
use aws_sdk_s3::primitives::ByteStream;
use aws_types::region::Region;
use std::time::Duration;
use tokio_util::io::{ReaderStream, StreamReader};
use log::debug;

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
            RegionProviderChain::first_try(Some(Region::new(opts.region.clone())))
                .or_default_provider()
        };

        let shared_config = aws_config::from_env()
            .region(region_provider)
            .credentials_provider(Credentials::new(
                opts.access_key,
                opts.secret_key,
                None,
                None,
                "static",
            ))
            .retry_config(RetryConfig::standard())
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
        
        // Use hyper::Body mapped to SdkBody, or just rely on ByteStream from stream
        // aws_sdk_s3 primitives provide this usually via hyper compat
        // We'll see what aws_sdk_s3 expects. Let's try aws_smithy_types::body::SdkBody::from_body_0_4
        // Since AWS SDK version often exposes this:
        let body = aws_sdk_s3::primitives::ByteStream::new(aws_smithy_types::body::SdkBody::from_body_0_4(stream));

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

    async fn download(&self, path: &str) -> Result<Box<dyn tokio::io::AsyncRead + Send + Unpin>> {
        let output = self.client
            .get_object()
            .bucket(&self.bucket)
            .key(path)
            .send()
            .await
            .map_err(|err| crate::error::Error::Provider(format!("download failed: {}", err)))?;

        use futures::StreamExt;
        let stream = output.body.map(|res| res.map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e)));
        let reader = StreamReader::new(stream);
        
        Ok(Box::new(reader))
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

