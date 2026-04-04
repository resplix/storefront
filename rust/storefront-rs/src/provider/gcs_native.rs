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
    /// Upload data from an async stream to the given path.
    ///
    /// # Arguments
    /// * `content_length` - The exact size of the data in bytes.
    ///   **Always provide this when known.** Without it, the SDK may buffer
    ///   data in memory to handle the upload. Obtain via: `let length = file.metadata().await?.len();`
    async fn upload(
        &self, 
        path: &str, 
        mut data: Box<dyn AsyncRead + Send + Unpin + 'static>,
        content_length: Option<u64>,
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

    async fn upload_multi_part(&self, path: &str, mut data: Box<dyn AsyncRead + Send + Unpin + 'static>, part_size: u64) -> Result<String> {
        let mut chunk_buffer = vec![0; part_size as usize];
        let mut part_number = 1;
        let mut upload_id = String::new();
        let mut etags = Vec::new();

        loop {
            let bytes_read = data.read(&mut chunk_buffer).await.map_err(|e| crate::error::Error::Provider(format!("gcs native read failed: {}", e)))?;
            if bytes_read == 0 {
                break;
            }

            let chunk = Bytes::copy_from_slice(&chunk_buffer[..bytes_read]);
            
            if part_number == 1 {
                let upload = self.client.create_upload(self.bucket.clone(), path).send().await.map_err(|e| crate::error::Error::Provider(format!("gcs native create upload failed: {}", e)))?;
                upload_id = upload.upload_id;
            }

            let etag = self.client.upload_part(self.bucket.clone(), path, upload_id.clone(), part_number, chunk).send().await.map_err(|e| crate::error::Error::Provider(format!("gcs native upload part failed: {}", e)))?;
            etags.push(etag);
            part_number += 1;
        }

        let mut parts = Vec::new();
        for (i, etag) in etags.iter().enumerate() {
            parts.push(google_cloud_storage::types::ObjectPart {
                part_number: (i + 1) as i32,
                etag: etag.clone(),
            });
        }

        self.client.compose_object(self.bucket.clone(), path, parts).send().await.map_err(|e| crate::error::Error::Provider(format!("gcs native compose object failed: {}", e)))?;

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
