//! S3-compatible provider implementation (AWS S3, Cloudflare R2, GCS-HMAC, MinIO).

use async_trait::async_trait;
use aws_config::meta::region::RegionProviderChain;
use aws_config::Credentials;
use aws_config::retry::RetryConfig;
use aws_sdk_s3::client::Client as S3Client;
use aws_sdk_s3::config::Builder as S3ConfigBuilder;
use aws_sdk_s3::types::ByteStream;
use std::io::Read;
use tokio::io::AsyncReadExt;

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
        let region_provider = RegionProviderChain::first_try(opts.region.clone());

        let shared_config = aws_config::from_env()
            .region(region_provider)
            .credentials_provider(Credentials::new(
                opts.access_key,
                opts.secret_key,
                None,
                None,
                "static"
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
    async fn upload(&self, path: &str, mut data: Box<dyn Read + Send>) -> Result<String> {
        let mut buffer = Vec::new();
        data.read_to_end(&mut buffer)
            .map_err(|err| crate::error::Error::Provider(format!("read to end failed: {}", err)))?;

        let body = ByteStream::from(buffer);

        self.client
            .put_object()
            .bucket(&self.bucket)
            .key(path)
            .body(body)
            .send()
            .await
            .map_err(|err| crate::error::Error::Provider(format!("upload failed: {}", err)))?;

        Ok(path.to_string())
    }

    async fn download(&self, path: &str) -> Result<Vec<u8>> {
        let output = self.client
            .get_object()
            .bucket(&self.bucket)
            .key(path)
            .send()
            .await
            .map_err(|err| crate::error::Error::Provider(format!("download failed: {}", err)))?;

        let mut bytes = Vec::with_capacity(output.content_length().max(0) as usize);
        let mut reader = output.body.into_async_read();

        reader
            .read_to_end(&mut bytes)
            .await
            .map_err(|err| crate::error::Error::Provider(format!("download stream failed: {}", err)))?;

        Ok(bytes)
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
        let presigner = aws_sdk_s3::presigning::config::PresigningConfig::expires_in(std::time::Duration::from_secs(expires_in))?;

        let request = match method.to_uppercase().as_str() {
            "GET" => self.client.get_object().bucket(&self.bucket).key(path).presigned(presigner).await,
            "PUT" => self.client.put_object().bucket(&self.bucket).key(path).presigned(presigner).await,
            _ => return Err(crate::error::Error::Provider(format!("unsupported presign method: {}", method))),
        };

        let signed = request.map_err(|err| crate::error::Error::Provider(format!("presign failed: {}", err)))?;
        Ok(signed.uri().to_string())
    }
}

