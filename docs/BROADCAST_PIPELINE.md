# Broadcast Pipeline

This note captures the intended shape of Storefront's optional multicloud fanout utility.

The core idea is:

- the caller owns the producer side
- the caller can hash, encrypt, or compress each chunk once
- each chunk is shared as `Arc<[u8]>`
- Storefront fans the same chunk out to multiple multipart sinks

## Why This Exists

For one-to-many replication, the waste pattern is obvious:

- read the same source multiple times
- hash it multiple times
- encrypt it multiple times
- upload it serially to multiple clouds

The pipeline module avoids that by splitting responsibilities:

- external pipeline: produce chunks
- Storefront: distribute chunks and manage upload sinks

## Current Rust Contract

The Rust implementation now exposes the core contract in:

- [pipeline/mod.rs](../rust/storefront-rs/src/pipeline/mod.rs)

Key pieces:

```rust
pub trait MultipartSink: Send + Sync {
    async fn begin(&self, path: &str) -> Result<MultipartUploadId>;
    async fn upload_part(
        &self,
        upload_id: &MultipartUploadId,
        part_number: u32,
        data: Arc<[u8]>,
    ) -> Result<MultipartPart>;
    async fn commit(
        &self,
        upload_id: &MultipartUploadId,
        parts: Vec<MultipartPart>,
    ) -> Result<()>;
    async fn abort(&self, upload_id: &MultipartUploadId) -> Result<()>;
}
```

```rust
pub enum BroadcastEvent {
    Chunk(BroadcastChunk),
    Finish,
    Abort { reason: String },
}
```

```rust
pub async fn broadcast<S>(
    stream: S,
    targets: Vec<BroadcastTarget>,
    config: BroadcastConfig,
) -> Result<BroadcastReport>
where
    S: Stream<Item = BroadcastEvent> + Send + Unpin + 'static
```

## Why Not `tokio::broadcast`

For replication, lagging consumers should create backpressure, not silent message loss.

That is why the current Storefront design uses:

- one external producer stream
- one bounded internal queue per target
- one worker per target

This keeps memory bounded while letting every target receive the same shared chunk.

## Current Behavior

The current broadcaster already does these things:

- accepts an external stream of events
- fans those events out to multiple sinks
- uses bounded per-target queues
- commits on `Finish`
- aborts on `Abort`
- returns a final report

Current completion modes:

- `Strict`
- `BestEffort`
- `Quorum(n)`

The current implementation is still intentionally minimal:

- it evaluates success after workers finish
- it does not yet abort stragglers early when quorum is satisfied
- it does not yet include retries or per-target timeouts
- it does not yet wiring Azure providers into `MultipartSink`

## Monolithic Provider Support

While the broadcast pipeline is optimized for native multipart sinks (S3, GCS, R2), it also supports monolithic consumer providers (Google Drive, Dropbox, OneDrive) through the `MonolithicSinkAdapter`.

### The Adapter Pattern

Since consumer clouds often lack a native multipart "parts" API, Storefront uses a `tokio::io::duplex` bridge to wrap these providers:

1.  The adapter implements `MultipartSink`.
2.  `begin()` spawns a background task that calls the provider's `upload()` method.
3.  `upload_part()` sends chunks over the duplex pipe.
4.  The background task reads from the pipe and streams data to the cloud.
5.  `commit()` closes the pipe and waits for the upload to finalize.

This allows you to broadcast to both high-scale object stores and consumer drives in a single unified pipeline.

## Next Steps

The clean implementation order is:

1. Implement `MultipartSink` for S3.
2. Reuse that path for R2 and the broader S3-compatible family.
3. Add native GCS multipart/resumable sink support.
4. Add provider-backed helpers that build `BroadcastTarget`s from clients.
5. Add retries, timeouts, and optional early-abort quorum behavior.

## Usage Examples

The broadcast pipeline allows you to upload the same data to multiple cloud providers concurrently, reducing the lines of code (LOC) a user has to write for multicloud replication.

### Basic Setup

First, create clients for each provider you want to broadcast to:

```rust
use storefront::{Client, Config, Category};
use storefront::pipeline::{broadcast, BroadcastEvent, BroadcastChunk, BroadcastConfig, BroadcastMode};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Create clients for multiple providers
    let s3_client = Client::new(Config {
        provider: "s3",
        bucket: "my-backup-bucket",
        credentials: S3Credentials {
            access_key_id: "your-access-key".to_string(),
            secret_access_key: "your-secret-key".to_string(),
            region: "us-east-1".to_string(),
        },
    }).await?;

    let r2_client = Client::new(Config {
        provider: "r2",
        bucket: "my-cdn-bucket",
        credentials: R2Credentials {
            account_id: "your-account-id".to_string(),
            access_key_id: "your-access-key".to_string(),
            secret_access_key: "your-secret-key".to_string(),
        },
    }).await?;

    let gcs_client = Client::new(Config {
        provider: "gcs",
        bucket: "my-archive-bucket",
        credentials: GCSCredentials {
            project_id: "your-project".to_string(),
            key_file: "/path/to/service-account.json".to_string(),
        },
    }).await?;

    Ok(())
}
```

### Converting Clients to Broadcast Targets

Use the `as_broadcast_target()` helper method to convert any client into a broadcast target:

```rust
// Generate a consistent path across all providers
let path = s3_client.path_for("user-123", Category::Uploads, "large-video.mp4");

// Convert clients to broadcast targets
let s3_target = s3_client.as_broadcast_target("s3-primary", &path)?;
let r2_target = r2_client.as_broadcast_target("r2-cdn", &path)?;
let gcs_target = gcs_client.as_broadcast_target("gcs-archive", &path)?;

let targets = vec![s3_target, r2_target, gcs_target];
```

### Broadcasting from a File

The simplest way to broadcast is from a file on disk:

```rust
use tokio::fs::File;
use tokio::io::{AsyncReadExt, BufReader};
use futures::StreamExt;

async fn broadcast_file(
    file_path: &str,
    targets: Vec<BroadcastTarget>,
) -> Result<(), Box<dyn std::error::Error>> {
    let file = File::open(file_path).await?;
    let metadata = file.metadata().await?;
    let file_size = metadata.len();

    // Create a stream of chunks from the file
    let stream = async_stream::stream! {
        let mut reader = BufReader::new(file);
        let mut buffer = vec![0u8; 5 * 1024 * 1024]; // 5MB chunks
        let mut part_number = 1u32;

        loop {
            let bytes_read = reader.read(&mut buffer).await?;
            if bytes_read == 0 {
                break;
            }

            let chunk_data = Arc::from(&buffer[..bytes_read]);
            yield BroadcastEvent::Chunk(BroadcastChunk {
                part_number,
                data: chunk_data,
            });

            part_number += 1;
        }

        yield BroadcastEvent::Finish;
    };

    // Configure broadcast with strict mode (all targets must succeed)
    let config = BroadcastConfig {
        mode: BroadcastMode::Strict,
        chunk_timeout: Duration::from_secs(30),
        total_timeout: Duration::from_secs(300),
    };

    // Execute the broadcast
    let report = broadcast(stream, targets, config).await?;

    println!("Broadcast completed:");
    println!("- Total parts: {}", report.total_parts);
    println!("- Successful targets: {}", report.successful_targets.len());
    println!("- Failed targets: {}", report.failed_targets.len());

    Ok(())
}
```

### Broadcasting from a Network Stream

For streaming data (like from an HTTP request or another service), you can broadcast without buffering to disk:

```rust
use futures::Stream;
use std::pin::Pin;

async fn broadcast_stream<S>(
    mut input_stream: Pin<Box<S>>,
    targets: Vec<BroadcastTarget>,
) -> Result<(), Box<dyn std::error::Error>>
where
    S: Stream<Item = Result<bytes::Bytes, std::io::Error>> + Send + 'static,
{
    let stream = async_stream::stream! {
        let mut part_number = 1u32;

        while let Some(chunk_result) = input_stream.next().await {
            match chunk_result {
                Ok(bytes) => {
                    let chunk_data = Arc::from(bytes.as_ref());
                    yield BroadcastEvent::Chunk(BroadcastChunk {
                        part_number,
                        data: chunk_data,
                    });
                    part_number += 1;
                }
                Err(e) => {
                    yield BroadcastEvent::Abort {
                        reason: format!("Stream error: {}", e),
                    };
                    break;
                }
            }
        }

        yield BroadcastEvent::Finish;
    };

    let config = BroadcastConfig {
        mode: BroadcastMode::BestEffort, // Continue even if some targets fail
        chunk_timeout: Duration::from_secs(10),
        total_timeout: Duration::from_secs(120),
    };

    let report = broadcast(stream, targets, config).await?;

    // Handle partial failures
    if !report.failed_targets.is_empty() {
        println!("Warning: Some targets failed:");
        for (name, error) in &report.failed_targets {
            println!("- {}: {}", name, error);
        }
    }

    Ok(())
}
```

### Advanced Configuration

Use different broadcast modes based on your reliability requirements:

```rust
// Strict mode: All targets must succeed, or the entire operation fails
let strict_config = BroadcastConfig {
    mode: BroadcastMode::Strict,
    chunk_timeout: Duration::from_secs(30),
    total_timeout: Duration::from_secs(300),
};

// Best effort: Continue even if some targets fail
let best_effort_config = BroadcastConfig {
    mode: BroadcastMode::BestEffort,
    chunk_timeout: Duration::from_secs(15),
    total_timeout: Duration::from_secs(180),
};

// Quorum: Require at least N targets to succeed
let quorum_config = BroadcastConfig {
    mode: BroadcastMode::Quorum(2), // At least 2 out of 3 targets must succeed
    chunk_timeout: Duration::from_secs(20),
    total_timeout: Duration::from_secs(240),
};
```

### Error Handling and Monitoring

The broadcast report provides detailed information about successes and failures:

```rust
let report = broadcast(stream, targets, config).await?;

match report.mode {
    BroadcastMode::Strict => {
        if report.failed_targets.is_empty() {
            println!("All targets succeeded!");
        } else {
            return Err(format!("Broadcast failed: {:?}", report.failed_targets).into());
        }
    }
    BroadcastMode::BestEffort | BroadcastMode::Quorum(_) => {
        println!("Broadcast completed with {} successful targets", report.successful_targets.len());
        if !report.failed_targets.is_empty() {
            // Log failures but don't fail the operation
            for (target_name, error) in &report.failed_targets {
                eprintln!("Target {} failed: {}", target_name, error);
            }
        }
    }
}
```

### Provider-Specific Considerations

Different providers have different multipart capabilities:

- **S3, R2, GCS (S3-compatible), B2**: Full multipart support via native `MultipartSink`
- **GCS Native**: Native resumable upload support
- **Consumer Clouds (Drive, Dropbox, OneDrive)**: Supported via `MonolithicSinkAdapter` (streaming bridge)
- **Local**: Full multipart support for development/testing

Check provider capabilities before broadcasting:

```rust
// Any client that can be a broadcast target is supported
let target = client.as_broadcast_target("my-target", &path)?;
// Use in broadcast
```

This design reduces the LOC users need to write for multicloud replication by providing a unified interface for concurrent uploads across multiple providers.
