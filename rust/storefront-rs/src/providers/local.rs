//! Local filesystem provider for development and testing.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use tokio::fs;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use std::sync::Arc;

use crate::error::Result;
use crate::lifecycle::{CopyRequest, ObjectInfo, ObjectMetadata};

use super::{ProviderCapabilities, ProviderClass, StorageProvider};

/// Local filesystem storage provider.
#[derive(Clone)]
pub struct LocalProvider {
    root: PathBuf,
}

impl LocalProvider {
    pub fn new() -> Self {
        Self::with_base_path_and_bucket("./storage-dev", "default")
    }

    pub fn with_base_path_and_bucket(
        base_path: impl Into<PathBuf>,
        bucket: impl AsRef<str>,
    ) -> Self {
        Self {
            root: base_path.into().join(bucket.as_ref()),
        }
    }

    fn validate_relative_path(value: &str, label: &str) -> Result<()> {
        let path = Path::new(value);
        if path.as_os_str().is_empty() {
            return Err(crate::error::Error::InvalidInput(format!(
                "{} cannot be empty",
                label
            )));
        }

        for component in path.components() {
            match component {
                Component::Normal(_) | Component::CurDir => {}
                Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                    return Err(crate::error::Error::InvalidInput(format!(
                        "{} must stay within the configured local storage root",
                        label
                    )))
                }
            }
        }

        Ok(())
    }

    fn resolve_root(&self, bucket: Option<&str>) -> Result<PathBuf> {
        match bucket {
            Some(bucket_name) => {
                Self::validate_relative_path(bucket_name, "bucket")?;
                let parent = self.root.parent().ok_or_else(|| {
                    crate::error::Error::Internal(
                        "local provider root does not have a parent directory".to_string(),
                    )
                })?;
                Ok(parent.join(bucket_name))
            }
            None => Ok(self.root.clone()),
        }
    }

    fn resolve_path(&self, bucket: Option<&str>, object_path: &str) -> Result<PathBuf> {
        Self::validate_relative_path(object_path, "path")?;
        Ok(self.resolve_root(bucket)?.join(object_path))
    }

    fn relative_key(&self, full_path: &Path) -> Result<String> {
        let relative = full_path.strip_prefix(&self.root).map_err(|_| {
            crate::error::Error::Internal(format!(
                "path {} is outside the configured local storage root",
                full_path.display()
            ))
        })?;

        Ok(relative
            .components()
            .filter_map(|component| match component {
                Component::Normal(value) => Some(value.to_string_lossy().to_string()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("/"))
    }

    fn metadata_to_datetime(metadata: &std::fs::Metadata) -> Option<DateTime<Utc>> {
        let modified = metadata.modified().ok()?;
        Some(DateTime::<Utc>::from(modified))
    }

    async fn ensure_parent_directory(path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).await?;
        }
        Ok(())
    }

    async fn collect_files(
        &self,
        directory: PathBuf,
        files: &mut Vec<ObjectInfo>,
        prefix: Option<&str>,
    ) -> Result<()> {
        let mut entries = match fs::read_dir(&directory).await {
            Ok(entries) => entries,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(err) => return Err(err.into()),
        };

        while let Some(entry) = entries.next_entry().await? {
            let path = entry.path();
            let metadata = entry.metadata().await?;

            if metadata.is_dir() {
                Box::pin(self.collect_files(path, files, prefix)).await?;
                continue;
            }

            if !metadata.is_file() {
                continue;
            }

            let key = self.relative_key(&path)?;
            if let Some(prefix) = prefix {
                if !key.starts_with(prefix) {
                    continue;
                }
            }

            files.push(ObjectInfo {
                path: key,
                size_bytes: metadata.len(),
                last_modified: Self::metadata_to_datetime(&metadata),
                etag: None,
                storage_class: Some("local".to_string()),
            });
        }

        Ok(())
    }
}

#[async_trait]
impl StorageProvider for LocalProvider {
    async fn upload(
        &self,
        path: &str,
        mut data: Box<dyn tokio::io::AsyncRead + Send + Sync + Unpin + 'static>,
        _content_length: Option<u64>,
    ) -> Result<String> {
        let full_path = self.resolve_path(None, path)?;
        Self::ensure_parent_directory(&full_path).await?;

        let mut file = fs::File::create(&full_path).await?;
        let mut buffer = [0_u8; 64 * 1024];

        loop {
            let bytes_read = data.read(&mut buffer).await?;
            if bytes_read == 0 {
                break;
            }
            file.write_all(&buffer[..bytes_read]).await?;
        }

        file.flush().await?;
        Ok(path.to_string())
    }

    async fn upload_multi_part(
        &self,
        path: &str,
        data: Box<dyn tokio::io::AsyncRead + Send + Sync + Unpin + 'static>,
        _part_size_mb: u64,
    ) -> Result<String> {
        self.upload(path, data, None).await
    }

    async fn download(&self, path: &str) -> Result<Box<dyn tokio::io::AsyncRead + Send + Unpin>> {
        let full_path = self.resolve_path(None, path)?;
        let file = fs::File::open(&full_path).await.map_err(|err| {
            if err.kind() == std::io::ErrorKind::NotFound {
                crate::error::Error::NotFound(format!("local object not found: {}", path))
            } else {
                err.into()
            }
        })?;

        Ok(Box::new(file))
    }

    async fn delete(&self, path: &str) -> Result<()> {
        let full_path = self.resolve_path(None, path)?;
        match fs::remove_file(&full_path).await {
            Ok(_) => Ok(()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Err(
                crate::error::Error::NotFound(format!("local object not found: {}", path)),
            ),
            Err(err) => Err(err.into()),
        }
    }

    async fn exists(&self, path: &str) -> Result<bool> {
        let full_path = self.resolve_path(None, path)?;
        match fs::metadata(full_path).await {
            Ok(metadata) => Ok(metadata.is_file()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(err) => Err(err.into()),
        }
    }

    async fn list(&self, prefix: Option<&str>) -> Result<Vec<ObjectInfo>> {
        let mut files = Vec::new();
        self.collect_files(self.root.clone(), &mut files, prefix).await?;
        files.sort_by(|left, right| left.path.cmp(&right.path));
        Ok(files)
    }

    async fn stat(&self, path: &str) -> Result<ObjectMetadata> {
        let full_path = self.resolve_path(None, path)?;
        let metadata = fs::metadata(&full_path).await.map_err(|err| {
            if err.kind() == std::io::ErrorKind::NotFound {
                crate::error::Error::NotFound(format!("local object not found: {}", path))
            } else {
                err.into()
            }
        })?;

        Ok(ObjectMetadata {
            path: path.to_string(),
            size_bytes: metadata.len(),
            last_modified: Self::metadata_to_datetime(&metadata),
            etag: None,
            storage_class: Some("local".to_string()),
            metadata: HashMap::new(),
        })
    }

    async fn copy(&self, request: CopyRequest) -> Result<()> {
        let source_path = self.resolve_path(request.source_bucket.as_deref(), &request.from_path)?;
        let destination_path =
            self.resolve_path(request.destination_bucket.as_deref(), &request.to_path)?;

        Self::ensure_parent_directory(&destination_path).await?;
        fs::copy(source_path, destination_path).await?;
        Ok(())
    }

    async fn capabilities(&self) -> Result<ProviderCapabilities> {
        Ok(ProviderCapabilities {
            class: ProviderClass::Local,
            list_supported: true,
            stat_supported: true,
            copy_supported: true,
            delete_supported: true,
            native_tiering: false,
            restore_supported: false,
            presign_supported: false,
            multipart_upload: true,
            range_fetch_supported: true,
            batch_range_fetch_supported: false,
            parallel_range_fetch_supported: false,
            range_upload_supported: false,
            max_range_fetch_size: None,
            max_batch_ranges: None,
        })
    }

    async fn presign_url(
        &self,
        path: &str,
        _method: &str,
        _expires_in: u64,
    ) -> Result<String> {
        Err(crate::error::Error::Provider(format!(
            "local provider does not support presigned urls for {}",
            path
        )))
    }

    fn as_multipart_sink(&self) -> Option<Arc<dyn crate::pipeline::MultipartSink>> {
        Some(Arc::new(self.clone()))
    }
}

#[async_trait]
impl crate::pipeline::MultipartSink for LocalProvider {
    async fn begin(&self, path: &str) -> Result<crate::pipeline::MultipartUploadId> {
        let upload_id = uuid::Uuid::new_v4().to_string();
        Ok(crate::pipeline::MultipartUploadId {
            upload_id,
            path: path.to_string(),
        })
    }

    async fn upload_part(
        &self,
        upload_id: &crate::pipeline::MultipartUploadId,
        part_number: u32,
        data: Arc<[u8]>,
    ) -> Result<crate::pipeline::MultipartPart> {
        let part_path = self.root.join(".tmp").join(&upload_id.upload_id).join(format!("part-{}", part_number));
        Self::ensure_parent_directory(&part_path).await?;

        fs::write(&part_path, &data).await?;

        Ok(crate::pipeline::MultipartPart {
            part_number,
            etag: None,
        })
    }

    async fn commit(
        &self,
        upload_id: &crate::pipeline::MultipartUploadId,
        parts: Vec<crate::pipeline::MultipartPart>,
    ) -> Result<()> {
        let final_path = self.resolve_path(None, &upload_id.path)?;
        Self::ensure_parent_directory(&final_path).await?;

        let mut file = fs::File::create(&final_path).await?;
        let tmp_dir = self.root.join(".tmp").join(&upload_id.upload_id);

        for part in parts {
            let part_path = tmp_dir.join(format!("part-{}", part.part_number));
            let mut part_file = fs::File::open(&part_path).await?;
            tokio::io::copy(&mut part_file, &mut file).await?;
        }

        file.flush().await?;
        let _ = fs::remove_dir_all(tmp_dir).await;

        Ok(())
    }

    async fn abort(&self, upload_id: &crate::pipeline::MultipartUploadId) -> Result<()> {
        let tmp_dir = self.root.join(".tmp").join(&upload_id.upload_id);
        let _ = fs::remove_dir_all(tmp_dir).await;
        Ok(())
    }
}
