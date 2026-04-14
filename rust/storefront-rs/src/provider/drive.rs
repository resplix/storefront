use std::sync::Arc;
use tokio::io::AsyncRead;
use async_trait::async_trait;
use dashmap::DashMap;
use http_body_util::BodyExt;
use std::pin::Pin;
use std::future::Future;

use google_drive3::{DriveHub, hyper_rustls, hyper_util, common};

use crate::error::{Error, Result};
use crate::lifecycle::{CopyRequest, ObjectInfo, ObjectMetadata};
use crate::pipeline::MultipartSink;
use super::{ProviderCapabilities, StorageProvider};

pub struct DriveProviderOptions {
    pub access_token: String,
    pub root_folder_id: Option<String>,
}

#[derive(Clone)]
struct StaticToken {
    token: String,
}

impl common::GetToken for StaticToken {
    fn get_token<'a>(
        &'a self,
        _scopes: &'a [&str],
    ) -> Pin<Box<dyn Future<Output = std::result::Result<Option<String>, Box<dyn std::error::Error + Send + Sync>>> + Send + 'a>> {
        let token = Some(self.token.clone());
        Box::pin(async move { Ok(token) })
    }
}

pub struct DriveProvider {
    hub: DriveHub<hyper_rustls::HttpsConnector<hyper_util::client::legacy::connect::HttpConnector>>,
    root_folder_id: String,
    folder_cache: DashMap<String, String>,
}

impl DriveProvider {
    pub async fn new(options: DriveProviderOptions) -> Result<Self> {
        let root_folder_id = options.root_folder_id.unwrap_or_else(|| "root".to_string());
        
        let connector = hyper_rustls::HttpsConnectorBuilder::new()
            .with_native_roots()
            .unwrap()
            .https_or_http()
            .enable_http1()
            .build();

        let client = hyper_util::client::legacy::Client::builder(
            hyper_util::rt::TokioExecutor::new()
        ).build(connector);

        let auth = StaticToken { token: options.access_token };
        let hub = DriveHub::new(client, auth);

        Ok(Self {
            hub,
            root_folder_id,
            folder_cache: DashMap::new(),
        })
    }

    async fn resolve_or_create_folder_chain(&self, path: &str) -> Result<String> {
        let mut components: Vec<&str> = path.split('/').collect();
        if !components.is_empty() {
            components.pop();
        }

        if components.is_empty() {
            return Ok(self.root_folder_id.clone());
        }

        let cache_key = components.join("/");
        if let Some(id) = self.folder_cache.get(&cache_key) {
            return Ok(id.clone());
        }

        let mut current_parent_id = self.root_folder_id.clone();
        let mut current_logical_path = String::new();

        for component in components {
            if component.is_empty() {
                continue;
            }

            if current_logical_path.is_empty() {
                current_logical_path.push_str(component);
            } else {
                current_logical_path.push('/');
                current_logical_path.push_str(component);
            }

            if let Some(id) = self.folder_cache.get(&current_logical_path) {
                current_parent_id = id.clone();
                continue;
            }

            let q = format!("name = '{}' and '{}' in parents and mimeType = 'application/vnd.google-apps.folder' and trashed = false", component, current_parent_id);
            let result = self.hub.files().list().q(&q).doit().await;
            
            match result {
                Ok((_, ref list)) if list.files.as_ref().map(|f| !f.is_empty()).unwrap_or(false) => {
                    let folder_id = list.files.as_ref().unwrap()[0].id.clone().unwrap();
                    self.folder_cache.insert(current_logical_path.clone(), folder_id.clone());
                    current_parent_id = folder_id;
                }
                Ok(_) => {
                    let mut new_folder = google_drive3::api::File::default();
                    new_folder.name = Some(component.to_string());
                    new_folder.mime_type = Some("application/vnd.google-apps.folder".to_string());
                    new_folder.parents = Some(vec![current_parent_id.clone()]);

                    let create_result = self.hub.files().create(new_folder).doit().await;
                    match create_result {
                        Ok((_, file)) => {
                            let folder_id = file.id.unwrap();
                            self.folder_cache.insert(current_logical_path.clone(), folder_id.clone());
                            current_parent_id = folder_id;
                        }
                        Err(e) => return Err(Error::Provider(format!("Failed to create Drive folder {}: {}", component, e))),
                    }
                }
                Err(e) => return Err(Error::Provider(format!("Failed to list Drive folders for parent {}: {}", current_parent_id, e))),
            }
        }

        Ok(current_parent_id)
    }

    async fn get_file_id(&self, path: &str) -> Result<Option<String>> {
        let mut components: Vec<&str> = path.split('/').collect();
        let filename = components.pop().ok_or_else(|| Error::PathGeneration("Invalid path".to_string()))?;
        
        let parent_id = self.resolve_or_create_folder_chain(path).await?;
        
        let q = format!("name = '{}' and '{}' in parents and trashed = false", filename, parent_id);
        let result = self.hub.files().list().q(&q).doit().await;

        match result {
            Ok((_, list)) => {
                if let Some(files) = list.files {
                    if !files.is_empty() {
                        return Ok(files[0].id.clone());
                    }
                }
                Ok(None)
            }
            Err(e) => Err(Error::Provider(format!("Failed to lookup Drive file: {}", e))),
        }
    }
}

#[async_trait]
impl StorageProvider for DriveProvider {
    async fn capabilities(&self) -> Result<ProviderCapabilities> {
        use crate::provider::ProviderClass;
        Ok(ProviderCapabilities {
            class: ProviderClass::Consumer,
            list_supported: true,
            stat_supported: true,
            copy_supported: true,
            delete_supported: true,
            native_tiering: false,
            restore_supported: false,
            presign_supported: false,
            multipart_upload: false,
        })
    }

    async fn upload(
        &self,
        path: &str,
        mut data: Box<dyn tokio::io::AsyncRead + Send + Sync + Unpin + 'static>,
        _content_length: Option<u64>,
    ) -> Result<String> {
        let parent_id = self.resolve_or_create_folder_chain(path).await?;
        let filename = path.split('/').last().unwrap_or("unnamed");

        let mut file = google_drive3::api::File::default();
        file.name = Some(filename.to_string());
        file.parents = Some(vec![parent_id]);

        let mut buffer = Vec::new();
        use tokio::io::AsyncReadExt;
        data.read_to_end(&mut buffer).await
            .map_err(|e| Error::Io(e))?;
        
        let cursor = std::io::Cursor::new(buffer);
        let (_, uploaded_file) = self.hub.files()
            .create(file)
            .upload(cursor, "application/octet-stream".parse().unwrap())
            .await
            .map_err(|e| Error::Provider(format!("Drive upload failed: {}", e)))?;

        uploaded_file.id.ok_or_else(|| Error::Provider("Drive returned no file ID".to_string()))
    }

    async fn upload_multi_part(
        &self,
        _path: &str,
        _data: Box<dyn tokio::io::AsyncRead + Send + Sync + Unpin + 'static>,
        _part_size: u64,
    ) -> Result<String> {
        return Err(Error::Provider("Drive multipart upload not implemented".to_string()));
    }

    async fn download(&self, path: &str) -> Result<Box<dyn tokio::io::AsyncRead + Send + Unpin>> {
        let file_id = self.get_file_id(path).await?
            .ok_or_else(|| Error::NotFound(path.to_string()))?;

        let (response, _) = self.hub.files().get(&file_id)
            .acknowledge_abuse(true)
            .param("alt", "media")
            .doit()
            .await
            .map_err(|e| Error::Provider(format!("Drive download failed: {}", e)))?;

        let body = response.into_body();
        
        use tokio_util::io::StreamReader;
        use futures::StreamExt;
        
        let stream = body.into_data_stream().map(|result| {
            result.map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))
        });
        
        Ok(Box::new(StreamReader::new(stream)))
    }

    async fn delete(&self, path: &str) -> Result<()> {
        let file_id = self.get_file_id(path).await?
            .ok_or_else(|| Error::NotFound(path.to_string()))?;

        self.hub.files().delete(&file_id).doit().await
            .map_err(|e| Error::Provider(format!("Drive delete failed: {}", e)))?;
        
        Ok(())
    }

    async fn exists(&self, path: &str) -> Result<bool> {
        Ok(self.get_file_id(path).await?.is_some())
    }

    async fn list(&self, prefix: Option<&str>) -> Result<Vec<ObjectInfo>> {
        let parent_id = if let Some(p) = prefix {
            self.resolve_or_create_folder_chain(&(p.to_string() + "/dummy")).await?
        } else {
            self.root_folder_id.clone()
        };

        let q = format!("'{}' in parents and trashed = false", parent_id);
        let (_, list) = self.hub.files().list()
            .q(&q)
            .doit()
            .await
            .map_err(|e| Error::Provider(format!("Drive list failed: {}", e)))?;

        let mut objects = Vec::new();
        if let Some(files) = list.files {
            for file in files {
                objects.push(ObjectInfo {
                    path: file.name.unwrap_or_default(),
                    size_bytes: file.size.map(|s| s as u64).unwrap_or(0),
                    last_modified: file.modified_time,
                    etag: file.md5_checksum,
                    storage_class: if file.mime_type.as_ref().map(|m| m == "application/vnd.google-apps.folder").unwrap_or(false) { Some("folder".to_string()) } else { None },
                });
            }
        }
        Ok(objects)
    }

    async fn stat(&self, path: &str) -> Result<ObjectMetadata> {
        let file_id = self.get_file_id(path).await?
            .ok_or_else(|| Error::NotFound(path.to_string()))?;

        let (_, file) = self.hub.files().get(&file_id)
            .doit()
            .await
            .map_err(|e| Error::Provider(format!("Drive stat failed: {}", e)))?;

        Ok(ObjectMetadata {
            path: path.to_string(),
            size_bytes: file.size.map(|s| s as u64).unwrap_or(0),
            etag: file.md5_checksum,
            last_modified: file.modified_time,
            storage_class: if file.mime_type.as_ref().map(|m| m == "application/vnd.google-apps.folder").unwrap_or(false) { Some("folder".to_string()) } else { None },
            metadata: std::collections::HashMap::new(),
        })
    }

    async fn copy(&self, _request: CopyRequest) -> Result<()> {
        return Err(Error::Provider("Drive copy not fully implemented yet".to_string()));
    }

    async fn presign_url(
        &self,
        _path: &str,
        _method: &str,
        _expires_in: u64,
    ) -> Result<String> {
        Err(Error::Provider("Google Drive does not support generic presigned URLs".to_string()))
    }

    fn as_multipart_sink(&self) -> Option<Arc<dyn MultipartSink>> {
        None
    }
}
