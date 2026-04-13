use std::pin::Pin;
use std::sync::Arc;
use tokio::io::AsyncRead;
use async_trait::async_trait;
use dashmap::DashMap;

use google_drive3::{DriveHub, hyper, hyper_rustls};
use yup_oauth2::{GetToken, AccessToken};

use crate::error::{Error, Result};
use crate::lifecycle::{CopyRequest, ObjectInfo, ObjectMetadata, RestoreStatus};
use crate::pipeline::{MultipartSink, MultipartUploadId, MultipartPart};
use super::{ProviderCapabilities, ProviderClass, StorageProvider};

#[derive(Clone)]
struct StaticToken {
    token: String,
}

#[async_trait]
impl GetToken for StaticToken {
    async fn token(&self, _scopes: &[&str]) -> std::result::Result<AccessToken, yup_oauth2::Error> {
        Ok(AccessToken {
            access_token: Some(self.token.clone()),
            expires_at: None,
        })
    }
}

pub struct DriveProviderOptions {
    pub access_token: String,
    pub root_folder_id: Option<String>,
}

pub struct DriveProvider {
    hub: DriveHub<hyper_rustls::HttpsConnector<hyper::client::HttpConnector>>,
    root_folder_id: String,
    folder_cache: DashMap<String, String>,
}

impl DriveProvider {
    pub async fn new(options: DriveProviderOptions) -> Result<Self> {
        let root_folder_id = options.root_folder_id.unwrap_or_else(|| "root".to_string());
        
        let client = hyper::Client::builder().build(
            hyper_rustls::HttpsConnectorBuilder::new()
                .with_native_roots()
                .https_or_http()
                .enable_http1()
                .build()
        );

        let static_token = StaticToken {
            token: options.access_token,
        };

        let hub = DriveHub::new(client, static_token);

        Ok(Self {
            hub,
            root_folder_id,
            folder_cache: DashMap::new(),
        })
    }

    async fn resolve_or_create_folder_chain(&self, path: &str) -> Result<String> {
        // Splitting path into directory components
        let mut components: Vec<&str> = path.split('/').collect();
        // Remove the leaf node (filename) to only resolve directories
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

            // Not in cache, query Drive
            let q = format!("name = '{}' and '{}' in parents and mimeType = 'application/vnd.google-apps.folder' and trashed = false", component, current_parent_id);
            let result = self.hub.files().list().q(&q).doit().await;
            
            match result {
                Ok((_, ref list)) if list.files.as_ref().map(|f| !f.is_empty()).unwrap_or(false) => {
                    let folder_id = list.files.as_ref().unwrap()[0].id.clone().unwrap();
                    self.folder_cache.insert(current_logical_path.clone(), folder_id.clone());
                    current_parent_id = folder_id;
                }
                Ok(_) => {
                    // Create folder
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
    fn class(&self) -> ProviderClass {
        ProviderClass::Consumer
    }

    async fn capabilities(&self) -> Result<ProviderCapabilities> {
        Ok(ProviderCapabilities {
            copy_supported: true,
            native_tiering: false,
            restore_supported: false,
            presign_supported: false,
            list_supported: true,
        })
    }

    async fn upload(
        &self,
        path: &str,
        data: Box<dyn tokio::io::AsyncRead + Send + Unpin + 'static>,
        content_length: Option<u64>,
    ) -> Result<String> {
        return Err(Error::Provider("Drive upload not fully implemented yet".to_string()));
    }

    async fn upload_multi_part(
        &self, 
        path: &str, 
        data: Box<dyn tokio::io::AsyncRead + Send + Unpin + 'static>,
        part_size: u64,
    ) -> Result<String> {
        return Err(Error::Provider("Drive multipart upload not implemented".to_string()));
    }

    async fn download(&self, path: &str) -> Result<Box<dyn tokio::io::AsyncRead + Send + Unpin>> {
        return Err(Error::Provider("Drive download not fully implemented yet".to_string()));
    }

    async fn delete(&self, path: &str) -> Result<()> {
        return Err(Error::Provider("Drive delete not fully implemented yet".to_string()));
    }

    async fn exists(&self, path: &str) -> Result<bool> {
        return Err(Error::Provider("Drive exists not fully implemented yet".to_string()));
    }

    async fn list(&self, prefix: Option<&str>) -> Result<Vec<ObjectInfo>> {
        return Err(Error::Provider("Drive list not fully implemented yet".to_string()));
    }

    async fn stat(&self, path: &str) -> Result<ObjectMetadata> {
        return Err(Error::Provider("Drive stat not fully implemented yet".to_string()));
    }

    async fn copy(&self, request: CopyRequest) -> Result<()> {
        return Err(Error::Provider("Drive copy not fully implemented yet".to_string()));
    }

    async fn presign_url(
        &self,
        path: &str,
        method: &str,
        expires_in: u64,
    ) -> Result<crate::presign::PresignedUrl> {
        Err(Error::Provider("Google Drive does not support generic presigned URLs".to_string()))
    }

    fn as_multipart_sink(&self) -> Option<Arc<dyn MultipartSink>> {
        None
    }
}
