//! Google Cloud Storage native provider (GCS SDK).

use async_trait::async_trait;
use google_cloud_storage::client::{Storage, StorageControl};
use bytes::Bytes;
// use tokio_util::io::StreamReader;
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
        /// Upload data from an async stream to the given path.
///
/// # Arguments
/// * `content_length` - The exact size of the data in bytes.
///   **Always provide this when known.** Without it, the SDK must buffer
///   the entire stream in memory to calculate size before uploading,
///   defeating zero-copy streaming. Obtain via:
///   ```rust
///   let length = file.metadata().await?.len();
///   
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
        let mut reader = self
            .client
            .read_object(self.bucket.clone(), path)
            .send()
            .await
            .map_err(|e| crate::error::Error::Provider(format!("gcs native download failed: {}", e)))?;

        let (tx, rx) = tokio::sync::mpsc::channel::<std::result::Result<bytes::Bytes, std::io::Error>>(1);
        tokio::spawn(async move {
            while let Some(chunk_res) = reader.next().await {
                match chunk_res {
                    Ok(chunk) => {
                        if tx.send(Ok(chunk)).await.is_err() {
                            break;
                        }
                    }
                    Err(e) => {
                        let _ = tx.send(Err(std::io::Error::new(std::io::ErrorKind::Other, e))).await;
                        break;
                    }
                }
            }
        });

        let stream = tokio_stream::wrappers::ReceiverStream::new(rx);
        Ok(Box::new(tokio_util::io::StreamReader::new(stream)))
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
