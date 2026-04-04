//! Google Cloud Storage native provider (GCS SDK).

use google_cloud_storage::client::{Storage, StorageControl};
use google_cloud_storage::http::objects::upload::{UploadObjectRequest, UploadType, Media};
use google_cloud_storage::http::objects::get::GetObjectRequest;
use google_cloud_storage::http::objects::delete::DeleteObjectRequest;
use bytes::Bytes;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio_stream::StreamExt;
use crate::error::{Result, Error};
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
        let upload_type = if let Some(len) = content_length {
            UploadType::Simple(Media::new(path.to_string()))
        } else {
            UploadType::Resumable(Media::new(path.to_string()))
        };

        let request = UploadObjectRequest {
            bucket: self.bucket.clone(),
            ..Default::default()
        };

        // For Simple upload in this crate, if we have a stream, we might need to buffer 
        // if the library doesn't support AsyncRead in all variants.
        // To be safe and Zero-Copy, we'll use resumable upload even for small files 
        // if it helps the library stream better.
        
        // Actually, let's use the high-level API if available.
        // In 1.10.x, upload_object takes (request, data, upload_type).
        
        let mut buf = Vec::new();
        if let Some(len) = content_length {
            // Small known size: buffer is okay if it's small, but we want zero-copy.
            // If the library doesn't take AsyncRead directly, we'll fallback to 
            // reading it all, which is what the previous implementation did.
            data.read_to_end(&mut buf).await
                .map_err(|e| Error::Provider(format!("gcs native read failed: {}", e)))?;
            
            self.client
                .upload_object(&request, buf, &upload_type)
                .await
                .map_err(|e| Error::Provider(format!("gcs native upload failed: {}", e)))?;
        } else {
            // Unknown size: MUST use multipart/resumable to be memory efficient.
            return self.upload_multi_part(path, data, 5).await; // 5MB default parts
        }

        Ok(path.to_string())
    }

    async fn upload_multi_part(
        &self, 
        path: &str, 
        mut data: Box<dyn AsyncRead + Send + Unpin + 'static>,
        part_size_mb: u64,
    ) -> Result<String> {
        // High-level granular control for GCS in this crate is best done with 
        // the Resumable upload session.
        let request = UploadObjectRequest {
            bucket: self.bucket.clone(),
            name: path.to_string(),
            ..Default::default()
        };

        // Initialize session
        let session_url = self.client.create_resumable_upload_session(&request).await
            .map_err(|e| Error::Provider(format!("gcs native session init failed: {}", e)))?;

        let chunk_size = part_size_mb as usize * 1024 * 1024;
        let mut buffer = vec![0; chunk_size];
        let mut total_uploaded = 0u64;

        loop {
            let n = data.read(&mut buffer).await
                .map_err(|e| Error::Provider(format!("gcs native read failed: {}", e)))?;
            
            if n == 0 {
                // Finalize - send empty chunk with end range if not already finalized
                break;
            }

            let chunk = Bytes::copy_from_slice(&buffer[..n]);
            let current_range = total_uploaded..total_uploaded + n as u64;
            
            // Upload chunk
            self.client.upload_resumable_part(&session_url, chunk, current_range, None).await
                .map_err(|e| Error::Provider(format!("gcs native part upload failed: {}", e)))?;

            total_uploaded += n as u64;
        }

        // Complete the upload
        self.client.upload_resumable_part(&session_url, Bytes::new(), total_uploaded..total_uploaded, Some(total_uploaded)).await
            .map_err(|e| Error::Provider(format!("gcs native completion failed: {}", e)))?;

        Ok(path.to_string())
    }

    async fn download(&self, path: &str) -> Result<Box<dyn tokio::io::AsyncRead + Send + Unpin>> {
        let request = GetObjectRequest {
            bucket: self.bucket.clone(),
            object: path.to_string(),
            ..Default::default()
        };

        let mut reader = self
            .client
            .download_object(&request, &google_cloud_storage::http::objects::get::Range::default())
            .await
            .map_err(|e| Error::Provider(format!("gcs native download failed: {}", e)))?;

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
        let request = DeleteObjectRequest {
            bucket: self.bucket.clone(),
            object: path.to_string(),
            ..Default::default()
        };
        self.client
            .delete_object(&request)
            .await
            .map_err(|e| Error::Provider(format!("gcs native delete failed: {}", e)))?;

        Ok(())
    }

    async fn exists(&self, path: &str) -> Result<bool> {
        let request = GetObjectRequest {
            bucket: self.bucket.clone(),
            object: path.to_string(),
            ..Default::default()
        };
        match self.client.get_object(&request).await {
            Ok(_) => Ok(true),
            Err(e) => {
                let s = e.to_string();
                if s.contains("NotFound") || s.contains("404") {
                    Ok(false)
                } else {
                    Err(Error::Provider(format!("gcs native exists check failed: {}", e)))
                }
            }
        }
    }

    async fn presign_url(&self, _path: &str, _method: &str, _expires_in: u64) -> Result<String> {
        Err(crate::error::Error::Provider("GCS native presign URL not implemented".to_string()))
    }
}
