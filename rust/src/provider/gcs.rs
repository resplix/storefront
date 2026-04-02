//! Google Cloud Storage provider implementation.

use async_trait::async_trait;
use std::io::Read;
use crate::error::Result;
use super::StorageProvider;

use anyhow::{Context, Result};
use std::pin::Pin;
use tokio::io::{AsyncRead, AsyncReadExt};
use tracing::info;
use chrono::Utc;

use google_cloud_storage::client::{Client, ClientConfig};
use google_cloud_storage::http::objects::upload::{UploadObjectRequest, UploadType, Media};
use google_cloud_storage::http::objects::download::Range;
use bytes::BytesMut;

/// Google Cloud Storage provider.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct GCSProvider {
    pub enabled: bool,
    pub bucket_name: String,
    pub project_id: String,
    pub credentials_file: String,
    pub folder_prefix: String,
    pub chunk_size_mb: i32,
}

pub struct GCSClient {
    config: GCSProvider,
    client: Client,
}

impl GCSClient {
    pub async fn new(config: GCSProvider) -> Result<Self> {
        let client_config = ClientConfig::default().with_auth().await.context("GCS auth failed")?;
        let client = Client::new(client_config);
        Ok(Self { config, client })
    }
}

#[async_trait]
impl StorageProvider for GCSClient {
    async fn upload(&self, path: &str, data: Box<dyn Read + Send>) -> Result<()> {
        let chunk_size = self.config.chunk_size_mb as usize * 1024 * 1024;
        let mut buffer = BytesMut::with_capacity(chunk_size);

        let mut reader = data;
        while let Ok(n) = reader.read_buf(&mut buffer) {
            if n == 0 { break; }
        }

        let media = Media {
            name: path.to_string(),
            content_type: "application/octet-stream".into(),
            content_length: Some(buffer.len() as u64),
        };

        self.client.upload_object(
            &UploadObjectRequest {
                bucket: self.config.bucket_name.clone(),
                ..Default::default()
            },
            buffer.to_vec(),
            &UploadType::Simple(media),
        ).await.context("Failed to upload to GCS")?;
        // TODO: Implement GCS upload
        Ok(())
    }
    async fn upload_file(&self, object_name: &str, file_path: &str) -> Result<()> {
        let file = tokio::fs::File::open(file_path).await?;
        let reader: Pin<Box<dyn AsyncRead + Send>> = Box::pin(file);
        self.upload(object_name, reader).await
    }

    async fn download(&self, object_name: &str) -> Result<Vec<u8>> {
        self.client.download_object(
            &google_cloud_storage::http::objects::get::GetObjectRequest {
                bucket: self.config.bucket_name.clone(),
                object: object_name.to_string(),
                ..Default::default()
            },
            &Range::default(),
        ).await.context("Failed to download from GCS")
    }

    async fn delete_object(&self, path: &str) -> Result<()> {
        let key = self.get_full_key(object_name);
        self.client.delete_object(&google_cloud_storage::http::objects::delete::DeleteObjectRequest {
            bucket: self.config.bucket_name.clone(),
            object: key,
            ..Default::default()
        }).await.context("Failed to delete GCS object")?;
        Ok(())
    }

    async fn exists(&self, path: &str) -> Result<bool> {
        // TODO: Implement GCS exists check
        let key = self.get_full_key(path);
        let result = self.client.get_object(
            &google_cloud_storage::http::objects::get::GetObjectRequest {
                bucket: self.config.bucket_name.clone(),
                object: key,
                ..Default::default()
            },
        ).await;
        Ok(false)
    }

    async fn presign_url(
        &self,
        path: &str,
        method: &str,
        expires_in: u64,
        object_name: &str,
    ) -> Result<String> {

        //  Generate Signed URL (V4)
        let opts = SignedURLOptions {
            method: SignedURLMethod::GET,
            expires: std::time::Duration::from_secs(3600),
            ..Default::default()
        };

        let url = self.client.signed_url(
            &self.bucket, 
            &object_name, 
            None, 
            None::<SignBy>, 
            opts
        ).await.context("Signing Failed")?;

        Ok((object_name, url, Utc::now() + chrono::Duration::seconds(expires_in as i64)))
    }
}
