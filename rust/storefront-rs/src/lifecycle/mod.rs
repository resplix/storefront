use std::collections::HashMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::client::Client;
use crate::error::{Error, Result};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StorageTier {
    Hot,
    Warm,
    Cold,
    Archive,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObjectInfo {
    pub path: String,
    pub size_bytes: u64,
    pub last_modified: Option<DateTime<Utc>>,
    pub etag: Option<String>,
    pub storage_class: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObjectMetadata {
    pub path: String,
    pub size_bytes: u64,
    pub last_modified: Option<DateTime<Utc>>,
    pub etag: Option<String>,
    pub storage_class: Option<String>,
    #[serde(default)]
    pub metadata: HashMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CopyRequest {
    pub from_path: String,
    pub to_path: String,
    #[serde(default)]
    pub source_bucket: Option<String>,
    #[serde(default)]
    pub destination_bucket: Option<String>,
    #[serde(default)]
    pub storage_tier: Option<StorageTier>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TierRouting {
    #[serde(default)]
    pub warm_bucket: Option<String>,//by default the bucket is warm
    #[serde(default)]
    pub cold_bucket: Option<String>,//cold tier is for objects that are infrequently accessed but require faster retrieval than archive tier
    #[serde(default)]
    pub archive_bucket: Option<String>,//archive tier is for objects that are rarely accessed and can tolerate longer retrieval times, often used for long-term storage and backup or compliance purposes even pending deletion scenarios
}

impl TierRouting {
    pub fn bucket_for(&self, tier: &StorageTier) -> Option<&str> {
        match tier {
            StorageTier::Hot => None,
            StorageTier::Warm => self.warm_bucket.as_deref(),
            StorageTier::Cold => self.cold_bucket.as_deref(),
            StorageTier::Archive => self.archive_bucket.as_deref(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransitionRequest {
    pub path: String,
    pub to_tier: StorageTier,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RestoreRequest {
    pub path: String,
    pub from_tier: StorageTier,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RestoreState {
    Ready,
    Pending,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RestoreStatus {
    pub state: RestoreState,
    pub message: String,
}

pub struct LifecycleService<'a> {
    client: &'a Client,
    routing: TierRouting,
}

impl<'a> LifecycleService<'a> {
    pub fn new(client: &'a Client, routing: TierRouting) -> Self {
        Self { client, routing }
    }

    pub fn routing(&self) -> &TierRouting {
        &self.routing
    }

    pub async fn list_objects(&self, prefix: Option<&str>) -> Result<Vec<ObjectInfo>> {
        self.client.list(prefix).await
    }

    pub async fn inspect_object(&self, path: &str) -> Result<ObjectMetadata> {
        self.client.stat(path).await
    }

    pub async fn delete_object(&self, path: &str) -> Result<()> {
        self.client.delete(path).await
    }

    pub async fn transition_object(&self, request: TransitionRequest) -> Result<()> {
        let capabilities = self.client.capabilities().await?;
        if !capabilities.supports_lifecycle_utility() {
            return Err(Error::Provider(
                "provider does not expose enough lifecycle capabilities".to_string(),
            ));
        }

        if let Some(destination_bucket) = self.routing.bucket_for(&request.to_tier) {
            if !capabilities.copy_supported {
                return Err(Error::Provider(
                    "provider cannot copy objects into a tier bucket".to_string(),
                ));
            }

            self.client
                .copy(CopyRequest {
                    from_path: request.path.clone(),
                    to_path: request.path.clone(),
                    source_bucket: None,
                    destination_bucket: Some(destination_bucket.to_string()),
                    storage_tier: None,
                })
                .await?;
            self.client.delete(&request.path).await?;
            return Ok(());
        }

        if capabilities.native_tiering && capabilities.copy_supported {
            self.client
                .copy(CopyRequest {
                    from_path: request.path.clone(),
                    to_path: request.path,
                    source_bucket: None,
                    destination_bucket: None,
                    storage_tier: Some(request.to_tier),
                })
                .await?;
            return Ok(());
        }

        Err(Error::Provider(
            "no tier bucket configured and provider does not support native tiering".to_string(),
        ))
    }

    pub async fn restore_object(&self, request: RestoreRequest) -> Result<RestoreStatus> {
        let capabilities = self.client.capabilities().await?;
        if capabilities.restore_supported {
            return self.client.restore(&request.path).await;
        }

        if !capabilities.copy_supported {
            return Err(Error::Provider(
                "provider cannot restore natively or via copy-back workflow".to_string(),
            ));
        }

        let source_bucket = self.routing.bucket_for(&request.from_tier).ok_or_else(|| {
            Error::Provider("restore requires a configured source tier bucket".to_string())
        })?;

        self.client
            .copy(CopyRequest {
                from_path: request.path.clone(),
                to_path: request.path,
                source_bucket: Some(source_bucket.to_string()),
                destination_bucket: None,
                storage_tier: Some(StorageTier::Hot),
            })
            .await?;

        Ok(RestoreStatus {
            state: RestoreState::Ready,
            message: "object copied back to the hot bucket".to_string(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tier_routing_returns_expected_bucket() {
        let routing = TierRouting {
            warm_bucket: Some("warm-bucket".to_string()),
            cold_bucket: None,
            archive_bucket: Some("archive-bucket".to_string()),
        };

        assert_eq!(routing.bucket_for(&StorageTier::Warm), Some("warm-bucket"));
        assert_eq!(routing.bucket_for(&StorageTier::Archive), Some("archive-bucket"));
        assert_eq!(routing.bucket_for(&StorageTier::Hot), None);
    }
}
