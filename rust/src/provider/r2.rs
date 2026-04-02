//! Cloudflare R2 provider implementation.

use async_trait::async_trait;
use std::io::Read;
use crate::error::Result;
use super::StorageProvider;

use anyhow::{Context, Result};
use std::pin::Pin;
use tokio::io::{AsyncRead, AsyncReadExt};
use tracing::{info};
use chrono::Utc;
use bytes::BytesMut;
use aws_sdk_s3::Client;
use aws_sdk_s3::primitives::ByteStream;
use aws_sdk_s3::config::{Region, Credentials};
use aws_sdk_s3::types::CompletedPart;
use aws_sdk_s3::types::CompletedMultipartUpload;


/// Cloudflare R2 storage provider.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct R2Provider {
    pub enabled: bool,
    pub account_id: String,
    pub access_key_id: String,
    pub secret_access_key: String,
    pub bucket_name: String,
    pub folder_prefix: String,
    pub endpoint: Option<String>,
    pub region: String,
    pub chunk_size_mb: i32,
}


pub struct R2Client {
    config: R2Provider,
    client: Client,
}

impl R2Client {
    pub async fn new(config: R2Provider) -> Result<Self> {
        let client_config = ClientConfig::default().with_auth().await.context("R2 auth failed")?;
        let client = Client::new(client_config);
        Ok(Self { config, client })
    }
}

#[async_trait]
impl StorageProvider for R2Provider {
    async fn stream(&self, object_name: &str, mut reader: Pin<Box<dyn AsyncRead + Send>>) -> Result<()> {
        let bucket = &self.config.bucket_name;
        let key = self.get_full_key(object_name);
        
        let multipart_res = self.client
            .create_multipart_upload()
            .bucket(bucket)
            .key(&key)
            .send()
            .await
            .context("Failed to create multipart upload in R2")?;

        let upload_id = multipart_res.upload_id().context("No upload ID")?;
        let mut completed_parts: Vec<CompletedPart> = Vec::new();
        
        let chunk_size = self.config.chunk_size_mb as usize * 1024 * 1024;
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

        Ok(())
    }

    async fn upload(&self, object_name: &str, file_path: &str) -> Result<()> {
        let body = ByteStream::from_path(file_path).await?;
        let key = self.get_full_key(object_name);
        
        self.client.put_object()
            .bucket(&self.config.bucket_name)
            .key(key)
            .body(body)
            .send()
            .await
            .context("Failed to upload file to R2")?;

        Ok(())
    }

    async fn download(&self, object_name: &str) -> Result<Vec<u8>> {
        let key = self.get_full_key(object_name);
        let resp = self.client.get_object()
            .bucket(&self.config.bucket_name)
            .key(key)
            .send()
            .await
            .context("Failed to download from R2")?;

        let data = resp.body.collect().await?.to_vec();
        Ok(data)
    }


    async fn delete(&self, object_name: &str) -> Result<()> {
        let key = self.get_full_key(object_name);
        self.client.delete_object()
            .bucket(&self.config.bucket_name)
            .key(key)
            .send()
            .await
            .context("Failed to delete R2 object")?;
        Ok(())
    }
    async fn exists(&self, path: &str) -> Result<bool> {
        // TODO: Implement R2 exists check
        // We will attempt to get the object metadata - if it exists, it will succeed, otherwise it will return a 404 error
        self.client.get_object()
            .bucket(&self.config.bucket_name)
            .key(path)
            .send()
            .await
            .context("Failed to check existence of R2 object")?;
        Ok(false)
    }

    async fn presign_url(
        &self,
        path: &str,
        method: &str,
        expires_in: u64,
    ) -> Result<String> {
        // TODO: Implement R2 presigning
        self.client.get_object()
            .bucket(&self.config.bucket_name)
            .key(path)
            .presigned(expires_in as i64)
            .await
            .context("Failed to generate presigned URL for R2")?;
            //we will use a placeholder URL for now until we implement the actual presigning logic
        Ok(format!(
            "https://r2.example.com/{}?method={}&expires={}",
            path, method, expires_in
        ))
    }
}
