//! Optional broadcast/multiplexing pipeline primitives.
//!
//! The pipeline module is intentionally separate from the core `Client`.
//! It lets callers build their own hashing/encryption/compression pipeline
//! and then hand Storefront a stream of shared chunks to fan out to many sinks.

use std::sync::Arc;

use async_trait::async_trait;
use futures::{Stream, StreamExt};
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;
use dashmap::DashMap;
use tokio::io::{AsyncWriteExt, duplex};

use crate::error::{Error, Result};

/// A shared upload part identifier returned by a multipart sink.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MultipartUploadId {
    pub upload_id: String,
    pub path: String,
}

/// Provider-specific metadata for one uploaded part.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MultipartPart {
    pub part_number: u32,
    pub etag: Option<String>,
}

/// Internal sink abstraction for provider-backed multipart uploads.
#[async_trait]
pub trait MultipartSink: Send + Sync {
    /// Initialize a multipart upload for the given destination path.
    async fn begin(&self, path: &str) -> Result<MultipartUploadId>;

    /// Upload one shared part.
    async fn upload_part(
        &self,
        upload_id: &MultipartUploadId,
        part_number: u32,
        data: Arc<[u8]>,
    ) -> Result<MultipartPart>;

    /// Commit a multipart upload once all parts succeed.
    async fn commit(
        &self,
        upload_id: &MultipartUploadId,
        parts: Vec<MultipartPart>,
    ) -> Result<()>;

    /// Abort and clean up a multipart upload.
    async fn abort(&self, upload_id: &MultipartUploadId) -> Result<()>;
}

/// A wrapper that implements `MultipartSink` for any `StorageProvider` 
/// that only supports monolithic uploads.
///
/// It opens a `tokio::io::duplex` pipe and calls the provider's `upload` 
/// method in a background task.
pub struct MonolithicSinkAdapter {
    provider: Arc<dyn crate::providers::StorageProvider>,
    active_uploads: DashMap<String, tokio::io::DuplexStream>,
}

impl MonolithicSinkAdapter {
    pub fn new(provider: Arc<dyn crate::providers::StorageProvider>) -> Self {
        Self {
            provider,
            active_uploads: DashMap::new(),
        }
    }
}

#[async_trait]
impl MultipartSink for MonolithicSinkAdapter {
    async fn begin(&self, path: &str) -> Result<MultipartUploadId> {
        let (writer, reader) = duplex(1024 * 1024); // 1MB buffer
        let upload_id = uuid::Uuid::new_v4().to_string();
        
        self.active_uploads.insert(upload_id.clone(), writer);
        
        let provider = self.provider.clone();
        let path_clone = path.to_string();
        
        // Spawn background upload
        tokio::spawn(async move {
            let _ = provider.upload(&path_clone, Box::new(reader), None).await;
        });

        Ok(MultipartUploadId {
            upload_id,
            path: path.to_string(),
        })
    }

    async fn upload_part(
        &self,
        upload_id: &MultipartUploadId,
        _part_number: u32,
        data: Arc<[u8]>,
    ) -> Result<MultipartPart> {
        let mut writer = self.active_uploads.get_mut(&upload_id.upload_id)
            .ok_or_else(|| Error::NotFound(format!("Upload session {} not found", upload_id.upload_id)))?;

        writer.write_all(&data).await
            .map_err(|e| Error::Upload(format!("Failed to write to monolithic pipe: {}", e)))?;

        Ok(MultipartPart {
            part_number: _part_number,
            etag: None,
        })
    }

    async fn commit(
        &self,
        upload_id: &MultipartUploadId,
        _parts: Vec<MultipartPart>,
    ) -> Result<()> {
        let mut writer = self.active_uploads.remove(&upload_id.upload_id)
            .map(|(_, w)| w)
            .ok_or_else(|| Error::NotFound(format!("Upload session {} not found", upload_id.upload_id)))?;

        writer.shutdown().await
            .map_err(|e| Error::Upload(format!("Failed to close monolithic pipe: {}", e)))?;

        Ok(())
    }

    async fn abort(&self, upload_id: &MultipartUploadId) -> Result<()> {
        self.active_uploads.remove(&upload_id.upload_id);
        Ok(())
    }
}

/// One shared chunk to broadcast to many sinks.
#[derive(Debug, Clone)]
pub struct BroadcastChunk {
    pub part_number: u32,
    pub bytes: Arc<[u8]>,
    pub checksum: Option<String>,//this field is not implemented in code,,could be a hash
}

/// A producer-driven broadcast event.
#[derive(Debug, Clone)]
pub enum BroadcastEvent {
    Chunk(BroadcastChunk),//a carrier for the chunk data
    Finish,//emits a sinal
    Abort { reason: String },//carries error message
}

/// Broadcast completion strategy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BroadcastMode {
    Strict,//all must succeed
    BestEffort,//success if any succeeds
    Quorum(usize),//fixed number of that will succeed(N)
}

/// Broadcast runtime settings.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BroadcastConfig {
    pub mode: BroadcastMode,//enum variant
    pub queue_capacity: usize,// the number we will have in queue
}

impl Default for BroadcastConfig {
    fn default() -> Self {
        Self {
            mode: BroadcastMode::Strict,
            queue_capacity: 8,
        }
    }
}

/// A named destination sink.
pub struct BroadcastTarget {
    pub name: String,
    pub path: String,
    pub sink: Arc<dyn MultipartSink>,
}

impl std::fmt::Debug for BroadcastTarget {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BroadcastTarget")
            .field("name", &self.name)
            .field("path", &self.path)
            .finish()
    }
}

/// Per-target final state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BroadcastTargetState {
    Completed,
    Aborted,
    Failed,
}

/// Per-target execution report.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BroadcastTargetReport {
    pub name: String,
    pub path: String,
    pub state: BroadcastTargetState,
    pub uploaded_parts: u32,
    pub error: Option<String>,
}

/// Final multi-target report.
// this holds accountability of the status of the upload...
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BroadcastReport {
    pub mode: BroadcastMode,
    pub total_targets: usize,
    pub successful_targets: usize,
    pub failed_targets: usize,
    pub reports: Vec<BroadcastTargetReport>,
}

enum WorkerCommand {
    Chunk(BroadcastChunk),
    Finish,
    Abort { reason: String },
}

impl From<BroadcastEvent> for WorkerCommand {
    fn from(value: BroadcastEvent) -> Self {
        match value {
            BroadcastEvent::Chunk(chunk) => Self::Chunk(chunk),
            BroadcastEvent::Finish => Self::Finish,
            BroadcastEvent::Abort { reason } => Self::Abort { reason },
        }
    }
}

async fn run_target_worker(
    target: BroadcastTarget,
    mut rx: mpsc::Receiver<WorkerCommand>,
) -> BroadcastTargetReport {
    let upload_id = match target.sink.begin(&target.path).await {
        Ok(upload_id) => upload_id,
        Err(error) => {
            return BroadcastTargetReport {
                name: target.name,
                path: target.path,
                state: BroadcastTargetState::Failed,
                uploaded_parts: 0,
                error: Some(error.to_string()),
            }
        }
    };

    let mut parts = Vec::new();

    while let Some(command) = rx.recv().await {
        match command {
            WorkerCommand::Chunk(chunk) => match target
                .sink
                .upload_part(&upload_id, chunk.part_number, chunk.bytes)
                .await
            {
                Ok(part) => parts.push(part),
                Err(error) => {
                    let abort_error = target.sink.abort(&upload_id).await.err();
                    return BroadcastTargetReport {
                        name: target.name,
                        path: target.path,
                        state: BroadcastTargetState::Failed,
                        uploaded_parts: parts.len() as u32,
                        error: Some(match abort_error {
                            Some(abort_error) => {
                                format!("{} (abort cleanup failed: {})", error, abort_error)
                            }
                            None => error.to_string(),
                        }),
                    };
                }
            },
            WorkerCommand::Finish => match target.sink.commit(&upload_id, parts.clone()).await {
                Ok(()) => {
                    return BroadcastTargetReport {
                        name: target.name,
                        path: target.path,
                        state: BroadcastTargetState::Completed,
                        uploaded_parts: parts.len() as u32,
                        error: None,
                    }
                }
                Err(error) => {
                    let abort_error = target.sink.abort(&upload_id).await.err();
                    return BroadcastTargetReport {
                        name: target.name,
                        path: target.path,
                        state: BroadcastTargetState::Failed,
                        uploaded_parts: parts.len() as u32,
                        error: Some(match abort_error {
                            Some(abort_error) => {
                                format!("{} (abort cleanup failed: {})", error, abort_error)
                            }
                            None => error.to_string(),
                        }),
                    };
                }
            },
            WorkerCommand::Abort { reason } => {
                let abort_error = target.sink.abort(&upload_id).await.err();
                return BroadcastTargetReport {
                    name: target.name,
                    path: target.path,
                    state: BroadcastTargetState::Aborted,
                    uploaded_parts: parts.len() as u32,
                    error: Some(match abort_error {
                        Some(abort_error) => {
                            format!("{} (abort cleanup failed: {})", reason, abort_error)
                        }
                        None => reason,
                    }),
                };
            }
        }
    }

    let abort_error = target.sink.abort(&upload_id).await.err();
    BroadcastTargetReport {
        name: target.name,
        path: target.path,
        state: BroadcastTargetState::Aborted,
        uploaded_parts: parts.len() as u32,
        error: Some(match abort_error {
            Some(abort_error) => {
                format!(
                    "broadcast stream ended before finish event (abort cleanup failed: {})",
                    abort_error
                )
            }
            None => "broadcast stream ended before finish event".to_string(),
        }),
    }
}

/// Fan out one externally-produced stream of shared chunks to multiple sinks.
///
/// The caller owns the producer side. Storefront only handles sink orchestration,
/// backpressure, commit, abort, and reporting.
pub async fn broadcast<S>(
    mut stream: S,
    targets: Vec<BroadcastTarget>,
    config: BroadcastConfig,
) -> Result<BroadcastReport>
where
    S: Stream<Item = BroadcastEvent> + Send + Unpin + 'static,
{
    if targets.is_empty() {
        return Err(Error::InvalidInput(
            "broadcast requires at least one target".to_string(),
        ));
    }

    let queue_capacity = config.queue_capacity.max(1);
    let mut senders = Vec::with_capacity(targets.len());
    let mut handles = Vec::with_capacity(targets.len());

    for target in targets {
        let (tx, rx) = mpsc::channel(queue_capacity);
        senders.push(tx);
        handles.push(tokio::spawn(run_target_worker(target, rx)));
    }

    let mut saw_terminal_event = false;

    while let Some(event) = stream.next().await {
        let worker_command: WorkerCommand = event.clone().into();

        for sender in &senders {
            sender
                .send(match &worker_command {
                    WorkerCommand::Chunk(chunk) => WorkerCommand::Chunk(chunk.clone()),
                    WorkerCommand::Finish => WorkerCommand::Finish,
                    WorkerCommand::Abort { reason } => WorkerCommand::Abort {
                        reason: reason.clone(),
                    },
                })
                .await
                .map_err(|_| {
                    Error::Upload("broadcast worker channel closed unexpectedly".to_string())
                })?;
        }

        if matches!(event, BroadcastEvent::Finish | BroadcastEvent::Abort { .. }) {
            saw_terminal_event = true;
            break;
        }
    }

    if !saw_terminal_event {
        for sender in &senders {
            sender
                .send(WorkerCommand::Finish)
                .await
                .map_err(|_| {
                    Error::Upload("broadcast worker channel closed unexpectedly".to_string())
                })?;
        }
    }

    drop(senders);

    let mut reports = Vec::new();
    for handle in handles {
        let report = handle
            .await
            .map_err(|error| Error::Internal(format!("broadcast worker join failed: {}", error)))?;
        reports.push(report);
    }

    let successful_targets = reports
        .iter()
        .filter(|report| report.state == BroadcastTargetState::Completed)
        .count();
    let failed_targets = reports.len().saturating_sub(successful_targets);

    let report = BroadcastReport {
        mode: config.mode,
        total_targets: reports.len(),
        successful_targets,
        failed_targets,
        reports,
    };

    match config.mode {
        BroadcastMode::Strict if report.failed_targets > 0 => Err(Error::Upload(format!(
            "broadcast failed: {}/{} targets completed",
            report.successful_targets, report.total_targets
        ))),
        BroadcastMode::Quorum(required) if report.successful_targets < required => {
            Err(Error::Upload(format!(
                "broadcast quorum not met: required {}, got {} successful targets",
                required, report.successful_targets
            )))
        }
        _ => Ok(report),
    }
}
