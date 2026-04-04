//! Google Cloud Storage native provider (GCS SDK).

use async_trait::async_trait;
use google_cloud_storage::client::{Storage, StorageControl};
use bytes::Bytes;
use tokio_util::io::StreamReader;
use crate::error::Result;
use super::StorageProvider;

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
            .map_err(|e| crate::error::Error::Provider(format!("gcs native client init failed: {}", e)))?;

        let control_client = StorageControl::builder()
            .build()
            .await
            .map_err(|e| crate::error::Error::Provider(format!("gcs native control client init failed: {}", e)))?;

        Ok(Self {
            client,
            control_client,
            bucket: opts.bucket,
        })
    }
}

#[async_trait]
impl StorageProvider for GcsNativeProvider {
    async fn upload(
        &self, 
        path: &str, 
        mut data: Box<dyn tokio::io::AsyncRead + Send + Unpin + 'static>,
        _content_length: Option<u64>,
    ) -> Result<String> {
        let mut buf = Vec::new();
        tokio::io::AsyncReadExt::read_to_end(&mut data, &mut buf)
            .await
            .map_err(|e| crate::error::Error::Provider(format!("gcs native read failed: {}", e)))?;

        let payload = Bytes::from(buf);
        self.client
            .write_object(self.bucket.clone(), path, payload)
            .send_buffered()
            .await
            .map_err(|e| crate::error::Error::Provider(format!("gcs native upload failed: {}", e)))?;

        Ok(path.to_string())
    }

    async fn download(&self, path: &str) -> Result<Box<dyn tokio::io::AsyncRead + Send + Unpin>> {
        let reader = self
            .client
            .read_object(self.bucket.clone(), path)
            .send()
            .await
            .map_err(|e| crate::error::Error::Provider(format!("gcs native download failed: {}", e)))?;

        use futures::StreamExt;
        let stream = reader.map(|res| res.map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e)));
        Ok(Box::new(StreamReader::new(stream)))
    }

    async fn delete(&self, path: &str) -> Result<()> {
        self.control_client
            .delete_object()
            .set_bucket(self.bucket.clone())
            .set_object(path.to_string())
            .send()
            .await
            .map_err(|e| crate::error::Error::Provider(format!("gcs native delete failed: {}", e)))?;

        Ok(())
    }

    async fn exists(&self, path: &str) -> Result<bool> {
        match self.client.read_object(self.bucket.clone(), path).send().await {
            Ok(mut reader) => {
                // Read one chunk to ensure it exists.
                let _ = reader.next().await.transpose();
                Ok(true)
            }
            Err(e) => {
                let s = e.to_string();
                if s.contains("NotFound") || s.contains("404") {
                    Ok(false)
                } else {
                    Err(crate::error::Error::Provider(format!("gcs native exists check failed: {}", e)))
                }
            }
        }
    }

    async fn presign_url(&self, _path: &str, _method: &str, _expires_in: u64) -> Result<String> {
        Err(crate::error::Error::Provider("GCS native presign URL not implemented".to_string()))
    }
}
