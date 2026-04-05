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
- it does not yet wire S3/R2/GCS providers into `MultipartSink`

## Next Steps

The clean implementation order is:

1. Implement `MultipartSink` for S3.
2. Reuse that path for R2 and the broader S3-compatible family.
3. Add native GCS multipart/resumable sink support.
4. Add provider-backed helpers that build `BroadcastTarget`s from clients.
5. Add retries, timeouts, and optional early-abort quorum behavior.

## Product Boundary

This should stay an optional module, not a requirement for the base client.

That keeps Storefront split cleanly:

- `Client`: boring single-target storage utility
- `pipeline`: advanced multicloud transit/fanout utility
