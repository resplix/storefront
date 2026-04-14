# Lifecycle Guide

This guide explains the current Storefront lifecycle utility in the Rust and Go implementations.

The design is intentionally boring:

- your app decides what is stale
- Storefront performs the storage-side action
- provider differences stay inside `LifecycleService`

## The Short Answer

Does a lifecycle transition move an object to another bucket?

Sometimes.

- On native-tiering providers like AWS S3 and Azure Blob:
  the object usually stays in the same bucket/container and only its storage class or access tier changes.
- On managed-tiering providers like R2, Backblaze B2, DigitalOcean Spaces, Wasabi, and many MinIO deployments:
  Storefront transitions by copying the object to another bucket and deleting the source.

So the answer is:

- same bucket for native tiering
- different bucket for managed tiering

## Two Transition Modes

### Native Tiering

Providers with native tiering expose a storage-class or access-tier API.

Examples:

- AWS S3: `STANDARD -> STANDARD_IA -> GLACIER -> DEEP_ARCHIVE`
- Azure Blob: `Hot -> Cool -> Cold -> Archive`
- GCS native: `STANDARD -> NEARLINE -> COLDLINE -> ARCHIVE`

What happens:

- same bucket/container
- same object path
- no application-visible path change
- Storefront asks the provider to change the tier

Example:

```text
bucket/user-123/uploads/video.mp4 [STANDARD]
    ->
bucket/user-123/uploads/video.mp4 [GLACIER]
```

### Managed Tiering

Some providers do not expose the native tiering surface Storefront needs today.

Examples:

- Cloudflare R2
- Backblaze B2 S3 API
- DigitalOcean Spaces
- Wasabi in the current Storefront preset
- MinIO in the current conservative preset

What happens:

- Storefront copies the object to the configured tier bucket
- Storefront deletes the original object
- the object path stays the same
- only the bucket changes

Example:

```text
media-hot/user-123/uploads/video.mp4
    ->
media-archive/user-123/uploads/video.mp4
```

## The Path Should Stay the Same

Whether the transition is native or managed, the important rule is:

- keep the object key/path the same

That means this:

```text
hot:     media-hot/user-123/uploads/video.mp4
warm:    media-warm/user-123/uploads/video.mp4
cold:    media-cold/user-123/uploads/video.mp4
archive: media-archive/user-123/uploads/video.mp4
```

The path remains `user-123/uploads/video.mp4`.

That makes lifecycle safer because:

- your app can keep one canonical path
- only the storage location strategy changes
- restore can copy back to the hot bucket using the same path

## What Storefront Does Today

Today, Storefront exposes a lifecycle utility, not a full policy engine.

Storefront currently gives you:

- `Client::list(prefix)` / `Client.List(prefix)`
- `Client::stat(path)` / `Client.Stat(path)`
- `Client::copy(request)` / `Client.Copy(request)`
- `Client::delete(path)` / `Client.Delete(path)`
- `Client::capabilities()` / `Client.Capabilities()`
- `Client::restore(path)` / `Client.Restore(path)` for native restore-capable backends
- `LifecycleService` in both languages for `list`, `inspect`, `transition`, `delete`, and `restore`

Storefront does **not** currently do these things automatically:

- decide when a file is stale
- keep a built-in access ledger
- track `current_tier` for every object in its own metadata plane
- schedule lifecycle work on its own

So in v1 your app is responsible for:

- deciding what to transition or delete
- remembering whether a managed-tier object currently lives in `warm`, `cold`, or `archive`
- calling restore with the correct `from_tier`

This is why `RestoreRequest` includes `from_tier`.

## TierRouting

Managed tiering is configured with `TierRouting`.

```rust
pub struct TierRouting {
    pub warm_bucket: Option<String>,
    pub cold_bucket: Option<String>,
    pub archive_bucket: Option<String>,
}
```

If a bucket is configured for the requested tier, `LifecycleService` uses copy-plus-delete.

If no tier bucket is configured and the provider supports native tiering, Storefront uses the provider-native transition path.

The same idea in Go:

```go
storage.TierRouting{
    WarmBucket:    "media-warm",
    ColdBucket:    "media-cold",
    ArchiveBucket: "media-archive",
}
```

## Example: Native Tiering on S3

```rust
use storefront_rs::{
    Client, Config, LifecycleService, StorageTier, TransitionRequest, TierRouting,
};
use storefront_rs::config::Provider;
use serde_json::json;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = Client::new(
        Config::new(Provider::S3, "media-hot").with_credentials(json!({
            "access_key": "your-access-key",
            "secret_key": "your-secret-key",
        })),
    ).await?;

    let lifecycle = LifecycleService::new(&client, TierRouting::default());

    lifecycle.transition_object(TransitionRequest {
        path: "user-123/uploads/video.mp4".to_string(),
        to_tier: StorageTier::Archive,
    }).await?;

    Ok(())
}
```

What happens here:

- no `archive_bucket` is configured
- S3 reports `native_tiering = true`
- Storefront performs a native tier transition in the same bucket

## Example: Native Tiering in Go

```go
package main

import (
    "context"

    "github.com/Resplix/storefront/go/storage"
)

func main() {
    cfg := storage.NewConfig(storage.ProviderAzure, "media-container").WithCredentials(map[string]interface{}{
        "account_name": "your-storage-account",
    })

    client, err := storage.NewClient(context.Background(), cfg)
    if err != nil {
        panic(err)
    }

    lifecycle := storage.NewLifecycleService(client, storage.TierRouting{})

    err = lifecycle.TransitionObject(context.Background(), storage.TransitionRequest{
        Path:   "user-123/uploads/video.mp4",
        ToTier: storage.StorageTierArchive,
    })
    if err != nil {
        panic(err)
    }
}
```

What happens here:

- no archive bucket is configured
- Azure reports `native_tiering = true`
- Storefront asks Azure Blob to move the object into the `Archive` tier in the same container

## Example: Managed Tiering on R2

```rust
use storefront_rs::{
    Client, Config, LifecycleService, StorageTier, TransitionRequest, TierRouting,
};
use storefront_rs::config::Provider;
use serde_json::json;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = Client::new(
        Config::new(Provider::R2, "media-hot").with_credentials(json!({
            "account_id": "your-account-id",
            "access_key": "your-access-key",
            "secret_key": "your-secret-key",
        })),
    ).await?;

    let lifecycle = LifecycleService::new(
        &client,
        TierRouting {
            archive_bucket: Some("media-archive".to_string()),
            ..Default::default()
        },
    );

    lifecycle.transition_object(TransitionRequest {
        path: "user-123/uploads/video.mp4".to_string(),
        to_tier: StorageTier::Archive,
    }).await?;

    Ok(())
}
```

What happens here:

- R2 does not expose native tiering in Storefront today
- `archive_bucket` is configured
- Storefront copies the object to `media-archive`
- Storefront deletes the object from `media-hot`

## Example: Restore from Managed Archive

```rust
use storefront_rs::{
    Client, Config, LifecycleService, RestoreRequest, StorageTier, TierRouting,
};
use storefront_rs::config::Provider;
use serde_json::json;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = Client::new(
        Config::new(Provider::R2, "media-hot").with_credentials(json!({
            "account_id": "your-account-id",
            "access_key": "your-access-key",
            "secret_key": "your-secret-key",
        })),
    ).await?;

    let lifecycle = LifecycleService::new(
        &client,
        TierRouting {
            archive_bucket: Some("media-archive".to_string()),
            ..Default::default()
        },
    );

    let restore = lifecycle.restore_object(RestoreRequest {
        path: "user-123/uploads/video.mp4".to_string(),
        from_tier: StorageTier::Archive,
    }).await?;

    println!("{:?}: {}", restore.state, restore.message);
    Ok(())
}
```

What happens here:

- Storefront knows the archive bucket from `TierRouting`
- your app tells Storefront the object is currently in `Archive`
- Storefront copies the object back into the hot bucket

## Example: App-Managed Lifecycle Worker

The intended v1 model is:

1. your app queries its own database
2. it finds stale resources
3. it maps those resources to Storefront paths
4. it calls `transition_object`, `delete_object`, or `restore_object`

Example sketch:

```rust
for record in stale_records_from_your_db {
    lifecycle.transition_object(TransitionRequest {
        path: record.storage_path.clone(),
        to_tier: StorageTier::Cold,
    }).await?;
}
```

That keeps Storefront focused on storage execution, not business policy ownership.

## Metadata Surface Consistency

Storefront modernizes diverse provider metadata into a unified schema in Rust:

- `size_bytes`: The canonical field for object size in bytes (replaces provider-specific names like `size` or `ContentLength`).
- `etag`: Consistent ETag representation.
- `last_modified`: Standardized UTC timestamps.

This ensures that downstream lifecycle workers can calculate staleness or audit storage costs without branching on provider-specific logic.

## Important Limitation Today

If you use managed tier buckets, Storefront does not yet maintain an internal object ledger that says:

- this object is now in `cold`
- this other object is now in `archive`

So your app should store that lifecycle state itself for now if it needs restore or tier-aware reads later.

That can be as simple as:

- `storage_path`
- `current_tier`
- `archived_at`

in your application database.

## Choosing a Strategy

Use native tiering when:

- the provider supports it
- you want the simplest operational model
- you do not want bucket fan-out

Use managed tier buckets when:

- the provider does not expose native tiering in Storefront
- you want explicit hot/warm/cold bucket separation
- you need one lifecycle strategy across several S3-compatible providers

## Related Docs

- [docs/PROVIDER_CAPABILITIES.md](./PROVIDER_CAPABILITIES.md)
- [README.md](../README.md)
- [rust/storefront-rs/src/lifecycle/mod.rs](../rust/storefront-rs/src/lifecycle/mod.rs)
- [go/storage/lifecycle.go](../go/storage/lifecycle.go)
