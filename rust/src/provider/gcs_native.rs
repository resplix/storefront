//! Google Cloud Storage native provider (GCS SDK).

use async_trait::async_trait;
use google_cloud_storage::client::{Client, ClientConfig};
use google_cloud_storage::http::objects::get::GetObjectRequest;
use google_cloud_storage::http::objects::delete::DeleteObjectRequest;
use google_cloud_storage::http::objects::upload::{UploadObjectRequest, UploadType, Media};
use google_cloud_storage::http::objects::get::Range;
use crate::error::Result;
use super::StorageProvider;
use bytes::Bytes;

pub struct GcsNativeProvider {
    client: Client,
    bucket: String,
}

impl GcsNativeProvider {
    pub async fn new(bucket: &str, credentials_file: Option<&str>) -> Result<Self> {
        let mut config = ClientConfig::default();
        if let Some(path) = credentials_file {
            config = config.with_service_account_key(path);
        }

        let client = Client::new(config);
        Ok(Self {
            client,
            bucket: bucket.to_string(),
        })
    }
}

#[async_trait]
impl StorageProvider for GcsNativeProvider {
    async fn upload(&self, path: &str, mut data: Box<dyn std::io::Read + Send>) -> Result<String> {
        let mut buf = Vec::new();
        data.read_to_end(&mut buf)
            .map_err(|e| crate::error::Error::Provider(format!("gcs native read failed: {}", e)))?;

        let media = Media {
            name: path.to_string(),
            content_type: "application/octet-stream".to_string(),
            content_length: Some(buf.len() as u64),
        };

        self.client
            .upload_object(
                &UploadObjectRequest {
                    bucket: self.bucket.clone(),
                    ..Default::default()
                },
                buf,
                &UploadType::Simple(media),
            )
            .await
            .map_err(|e| crate::error::Error::Provider(format!("gcs native upload failed: {}", e)))?;

        Ok(path.to_string())
    }

    async fn download(&self, path: &str) -> Result<bytes::Bytes> {
        let data: Vec<u8> = self.client
            .download_object(
                &GetObjectRequest {
                    bucket: self.bucket.clone(),
                    object: path.to_string(),
                    ..Default::default()
                },
                &Range::default(),
            )
            .await
            .map_err(|e| crate::error::Error::Provider(format!("gcs native download failed: {}", e)))?;

        Ok(Bytes::from(data))
    }

    async fn delete(&self, path: &str) -> Result<()> {
        self.client
            .delete_object(&DeleteObjectRequest {
                bucket: self.bucket.clone(),
                object: path.to_string(),
                ..Default::default()
            })
            .await
            .map_err(|e| crate::error::Error::Provider(format!("gcs native delete failed: {}", e)))?;

        Ok(())
    }

    async fn exists(&self, path: &str) -> Result<bool> {
        let exists = self.client
            .get_object(&GetObjectRequest {
                bucket: self.bucket.clone(),
                object: path.to_string(),
                ..Default::default()
            })
            .await;

        Ok(exists.is_ok())
    }

    async fn presign_url(&self, _path: &str, _method: &str, _expires_in: u64) -> Result<String> {
        Err(crate::error::Error::Provider("GCS native presign URL not implemented".to_string()))
    }
}
