# Storefront

> **Polyglot storage abstraction for the modern cloud.** Go, Rust, Node.js, and Python implementations with unified path logic, provider-agnostic design, and production-ready abstractions for Azure Blob, R2, GCS, S3, and beyond.

**The dumb pipe that makes smart data possible.**

[![License: Apache 2.0](https://img.shields.io/badge/License-Apache%202.0-blue.svg)](LICENSE)
![Go](https://img.shields.io/badge/go-%2300ADD8.svg?style=flat&logo=go&logoColor=white)
![Rust](https://img.shields.io/badge/rust-%23CE422B.svg?style=flat&logo=rust&logoColor=white)
![NodeJS](https://img.shields.io/badge/node.js-6DA55F?style=flat&logo=node.js&logoColor=white)
![Dart](https://img.shields.io/badge/dart-13B5EA.svg?style=flat&logo=dart&logoColor=white)
![Python](https://img.shields.io/badge/python-3670A0?style=flat&logo=python&logoColor=ffdd54)
![C++](https://img.shields.io/badge/c++-%2300599C.svg?style=flat&logo=c%2B%2B&logoColor=white)
![Zig](https://img.shields.io/badge/zig-%23EC915C.svg?style=flat&logo=zig&logoColor=white)

[**Read our Vision & Constitution (VISION.md)**](VISION.md)

---

## The Problem

When building polyglot infrastructure (Go + Rust + C++ services), storage logic becomes fragmented:

- Path generation logic duplicated and diverging between languages
- Provider-specific code tightly coupled to business logic
- Switching from R2 to GCS (or vice versa) requires changes across multiple services
- Presigned URL generation inconsistent across teams
- No canonical "source of truth" for tenant data organization

**Result:** Path-drift bugs, provider lock-in, and silent data integrity issues.

## The Solution

**Storefront** is a language-agnostic storage specification implemented in **Go, Rust, Node.js, Python, C++, and Zig**, with identical path semantics. A single interface abstracts multiple cloud providers while enforcing a deterministic directory tree.

Use it once, swap the provider forever.

---

## Architecture

```
┌──────────────────────────────────────────────────────┐
│            Application Code (Business Logic)         │
│             (Go / Rust / C++ / JS / Python / Zig)    │
└────────────────────┬─────────────────────────────────┘
                     │
        ┌────────────▼────────────┐
        │   Storefront Interface  │
        │(Shared Schema Validator)│
        └────────────┬────────────┘
                     │
         ┌───────────┼───────────┐
         │           │           │
    ┌────▼────┐ ┌───▼────┐ ┌───▼────┐
    │   R2    │ │  GCS   │ │   S3   │
    └─────────┘ └────────┘ └────────┘
```

### Directory Tree

Storefront enforces a deterministic, multi-tenant path schema:

```
bucket/
├── {user_id}/
│   ├── avatars/
│   │   ├── 2025-03/
│   │   │   └── {uuid}.jpg
│   ├── uploads/
│   │   ├── 2025-03/
│   │   │   └── {uuid}.webm
│   ├── models/
│   │   └── {model_name}-v{version}.safetensors
```

This ensures:
- **Deterministic paths:** Both Go, Rust, and native bindings compute identical paths given identical inputs
- **Lifecycle management:** Archive policies work at the prefix level (`bucket/{user_id}/uploads/2024-*`)
- **Multi-tenancy:** User data naturally isolated by design
- **Auditability:** Every file path tells its story (user, category, date, UUID)

---

## Features

Lifecycle is intentionally boring in the current Rust implementation: your app decides what is stale, and Storefront provides the storage-side utility methods to inspect, transition, delete, and restore objects.

- ✅ **Multi-Provider:** Azure Blob, AWS S3, R2, GCS, DigitalOcean Spaces, Wasabi, MinIO, Backblaze B2, Google Drive, Dropbox, OneDrive
- ✅ **Language-Agnostic:** Identical behavior across Go, Rust, Node.js, Python, C++, and Zig
- ✅ **Modernized Consumer Support:** Drive (API v7), Dropbox, and OneDrive now first-class citizens in the storage layer

- ✅ **Presigned URLs:** Generate time-limited download/upload URLs natively
- ✅ **High-Performance Streaming:** Zero-copy async `AsyncRead` pipeline for Rust (Resplix pipeline optimization)
- ✅ **Optional Broadcast Pipeline:** Rust `pipeline` module for fanout/multicloud upload orchestration; supports both multipart-native and monolithic (Drive/Dropbox/OneDrive) sinks
- ✅ **Automatic Multipart Fallback:** Intelligently switches to multipart/resumable uploads if `content_length` is missing or > 5GB
- ✅ **FFI Compatibility:** Specialized `Vec<u8>` shims for seamless Python and Node.js integration
- ✅ **Deterministic Paths:** Same inputs → same paths across languages (verified by comprehensive conformance fixtures)
- ✅ **Provider Agnostic:** Swap backends via config, not code
- ✅ **Production Ready:** Used in Resplix and Summafy infrastructure

---

## Installation

### Go

```bash
go get github.com/resplix/storefront/go
```

### Rust

Add to `Cargo.toml`:

```toml
[dependencies]
storefront = { git = "https://github.com/resplix/storefront", package = "storefront-rs" }
```

### Node.js

```bash
npm install @Resplix/storefront-node
```

### Python

```bash
pip install storefront-py
```

### C++ / Zig / C
The native C ABI and headers are located in `bindings/cabi`. We provide a modern C++20 header-only wrapper and an idiomatic Zig wrapper, enabling Storefront to run on everything from high-performance servers to resource-constrained embedded hardware.

For instructions on compiling the native libraries for different operating systems, see the [Cross-Compilation Guide](docs/CROSS_COMPILATION.md).

---

## Quick Start

### Go Example

```go
package main

import (
    "context"
    "fmt"
    "time"

    "github.com/resplix/storefront/go/storage"
)

func main() {
    cfg := storage.NewConfig(storage.ProviderR2, "media-production").WithCredentials(map[string]interface{}{
        "account_id": "your-account-id",
        "access_key": "your-access-key",
        "secret_key": "your-secret-key",
    })

    client, err := storage.NewClient(context.Background(), cfg)
    if err != nil {
        panic(err)
    }

    // Generate a path for user avatar
    path, err := client.PathFor(
        "user-123",
        storage.CategoryAvatars,
        "avatar.jpg",
    )
    if err != nil {
        panic(err)
    }
    // → "user-123/avatars/2025-03/550e8400-e29b-41d4-a716-446655440000.jpg"

    // Upload with presigned URL (client-side direct upload)
    presignedURL, err := client.PresignUpload(context.Background(), path, time.Hour)
    if err != nil {
        panic(err)
    }

    // Your frontend posts directly to presignedURL
    fmt.Println(presignedURL.URL)
}
```

### Rust Example

```rust
use storefront::{Client, Config, Category};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Initialize with GCS
    let client = Client::new(Config {
        provider: "gcs",
        bucket: "media-production",
        credentials: GCSCredentials {
            project_id: "your-project".to_string(),
            key_file: "/path/to/key.json".to_string(),
        },
    }).await?;

    // Generate the same path as Go
    let path = client.path_for(
        "user-123",
        Category::Avatars,
        "avatar.jpg",
    );
    // → "user-123/avatars/2025-03/550e8400-e29b-41d4-a716-446655440000.jpg"

    // Zero-copy stream upload (async)
    // Intelligent fallback: if content_length is None or > 5GB, 
    // it automatically uses multipart/resumable upload.
    let file = tokio::fs::File::open("large_video.mp4").await?;
    let content_length = file.metadata().await?.len();
    client.upload(&path, file, Some(content_length)).await?;

    // Manual multipart control (e.g. for unknown size pipes)
    let pipe = some_async_pipe(); 
    client.upload_multi_part(&path, pipe, 10).await?; // 10MB parts

    // Zero-copy stream download
    let mut reader = client.download(&path).await?;
    let mut output = tokio::fs::File::create("downloaded.mp4").await?;
    tokio::io::copy(&mut reader, &mut output).await?;

    Ok(())
}
```

### Node.js Example

```javascript
import { StorefrontClient } from '@Resplix/storefront-node';

async function uploadAvatar() {
  const client = new StorefrontClient({
    provider: 'r2',
    bucket: 'media-production',
    credentials: {
      accountId: 'your-account-id',
      accessKeyId: 'your-access-key',
      accessKeySecret: 'your-secret-key',
    }
  });

  const path = client.pathFor("user-123", "avatars", "avatar.jpg");
  
  const buffer = Buffer.from("Hello World");
  await client.upload(path, buffer);
  
  console.log(`Uploaded to: ${path}`);
}
```

---

## Path Schema

Paths are generated deterministically in the format:

```
{user_id}/{category}/{yyyy-mm}/{uuid}.{ext}
```

| Component | Description | Example |
|-----------|-------------|---------|
| `user_id` | Tenant identifier | `user-123` |
| `category` | Content category (avatars, uploads, models) | `avatars` |
| `yyyy-mm` | Current month (UTC) | `2025-03` |
| `uuid` | Cryptographically random UUIDv4 | `550e8400-e29b-41d4-a716-446655440000` |
| `ext` | File extension | `jpg`, `webm`, `safetensors` |

### Categories

- `avatars` — User profile pictures
- `uploads` — General file uploads
- `models` — ML models and weights
- `temporary` — Short-lived scratch space
- Custom categories supported via `RegisterCategory()`

---

## Advanced Usage

### Multi-Provider Failover

```go
// Rust storage provider used by other services
// But this Go service falls back to GCS if R2 is down
client, err := storefront.NewWithFallback(
    &storefront.Config{Provider: "r2", ...},
    &storefront.Config{Provider: "gcs", ...},
)
```

### Lifecycle Policies

```go
// Archive uploads older than 90 days
// Storefront ensures paths are consistent for policy matching
policies := storefront.LifecyclePolicies{
    {
        Prefix:     "uploads/2024-*",
        Action:     "ARCHIVE",
        DaysOld:    90,
        TargetTier: "COLD_LINE",
    },
}
client.ApplyPolicies(context.Background(), policies)
```

The old placeholder policy API is being replaced with a simpler lifecycle utility model in both the Rust and Go implementations:

- your app or cronjob decides what is stale by querying its own database
- Storefront inspects, copies, deletes, and restores the storage objects
- tier transitions happen either by cross-bucket copy or provider-native storage class copy
- restores happen either through a provider-native restore flow or by copying the object back from a colder bucket

Current lifecycle utility surface:

- `Client::list(prefix)` / `Client.List(prefix)` to find candidate objects
- `Client::stat(path)` / `Client.Stat(path)` to inspect size, ETag, storage class, and last modified time
- `Client::copy(request)` / `Client.Copy(request)` to move or tier objects
- `Client::capabilities()` / `Client.Capabilities()` to understand what a provider can do
- `Client::restore(path)` / `Client.Restore(path)` to trigger a provider-native restore when available
- `LifecycleService` in both languages for `inspect`, `delete`, `transition`, and `restore`

The lifecycle guide lives in [docs/LIFECYCLE_GUIDE.md](docs/LIFECYCLE_GUIDE.md). It covers:

- when transitions stay in the same bucket vs move to another bucket
- how `TierRouting` works for managed tier buckets
- what your app still needs to track today for restore and tier-aware reads
- end-to-end examples for native and managed lifecycle flows

For local development, `Provider::Local` now uses `credentials.base_path` as the filesystem root and stores objects under `{base_path}/{bucket}/...`, which makes lifecycle copy/delete flows easy to exercise without cloud credentials.

Provider-specific notes, backend capability tradeoffs, and source links live in [docs/PROVIDER_CAPABILITIES.md](docs/PROVIDER_CAPABILITIES.md). That document also captures the important distinction between:

- `GCS + GoogleNative` for native storage classes and retention/hold features
- `GCS + S3/HMAC` for interoperability and simpler S3-style wiring

As of April 5, 2026, the Rust capability matrix is intentionally honest about the current Storefront backends, not just what the cloud vendor could theoretically do. For example, Cloudflare R2 now documents `STANDARD` and `STANDARD_IA`, but Storefront still treats R2 tier transitions as managed copy/delete work until native R2 tiering is wired through the provider surface.

The same rule now applies to the broader S3-compatible family:

- `DigitalOcean Spaces`, `Wasabi`, `MinIO`, and `Backblaze B2` ride the shared S3-compatible code path
- their presets differ mostly by endpoint defaults and capability profiles
- `MinIO` is intentionally conservative in the current preset because lifecycle tiering and restore behavior depend on how the deployment is configured

Azure now follows the native-backend path in both languages as well:

- `Provider::Azure` uses Azure Blob Storage with `DefaultAzureCredential`
- the Go Azure backend also accepts `credentials.connection_string` when you want one explicit connection string instead of ambient Azure identity
- native tier transitions and archive rehydration are exposed through the provider surface
- SAS/presign URLs are still intentionally left out of the current Storefront Azure backends

For advanced multicloud replication or transit workflows, the Rust crate now also exposes an optional `pipeline` module. This module supports broadcasting data to both multipart-native providers (S3/GCS) and monolithic providers (Drive/Dropbox) via the `MonolithicSinkAdapter`. The design note is in [docs/BROADCAST_PIPELINE.md](docs/BROADCAST_PIPELINE.md).

```rust
use storefront::{
    Client, Config, LifecycleService, RestoreRequest, StorageTier, TierRouting,
    TransitionRequest,
};
use storefront::config::Provider;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = Client::new(Config::new(Provider::S3, "media-hot")).await?;

    let lifecycle = LifecycleService::new(
        &client,
        TierRouting {
            archive_bucket: Some("media-archive".to_string()),
            ..Default::default()
        },
    );

    lifecycle
        .transition_object(TransitionRequest {
            path: "user-123/uploads/2025-01/video.mp4".to_string(),
            to_tier: StorageTier::Archive,
        })
        .await?;

    let restore = lifecycle
        .restore_object(RestoreRequest {
            path: "user-123/uploads/2025-01/video.mp4".to_string(),
            from_tier: StorageTier::Archive,
        })
        .await?;

    println!("restore status: {:?}", restore.state);
    Ok(())
}
```

### Custom Path Resolver

```rust
// Override path generation for special cases
struct CustomResolver;

impl PathResolver for CustomResolver {
    fn resolve(&self, user_id: &str, category: Category, filename: &str) -> String {
        // Your custom logic here
        format!("{}/{}/{}", user_id, category.as_str(), filename)
    }
}

let client = Client::with_resolver(config, Box::new(CustomResolver)).await?;
```

---

## Why Polyglot?

Resplix's infrastructure spans multiple languages for good reasons:

| Service | Language | Why |
|---------|----------|-----|
| Auth & Orchestration | Go | Fast startup, simple concurrency, Temporal SDK |
| Media Processing | Rust | Memory efficiency, FFmpeg bindings, streaming |
| AI Inference | Rust | PyTorch integration, WASM compatibility |
| API Gateway | Go | HTTP performance, middleware ecosystem |
| **Embedded / IoT** | **Zig** | **Zero-dependency, manual memory control, tiny binary** |
| **Legacy / Industrial** | **C++** | **High-performance integration, specialized hardware SDKs** |

**Storefront ensures all these services speak the same storage language.**

---

## Integration: vox-storage (Media-Aware Layer)

For media-specific operations, use [vox-storage](https://github.com/resplix/vox-storage) (Rust-only), which builds on Storefront:

```rust
use vox_storage::MediaStore;

let media_store = MediaStore::new(client, transcoder);

// Automatically transcodes → storage → returns canonical path
let canonical_path = media_store.upload_podcast(stream).await?;
```

---

## Contributing

We welcome contributions! Before starting:

1. Read [CONTRIBUTING.md](CONTRIBUTING.md)
2. Ensure path behavior is identical across Go and Rust
3. Add tests for both languages
4. Update [PATH_SCHEMA.md](spec/PATH_SCHEMA.md) if schema changes

### Development

```bash
# Test both Go and Rust
make test

# Run integration tests against R2 (requires credentials)
make test-integration PROVIDER=r2
```

---

## Licensing

**Storefront** is open source under the **Apache 2.0** license, developed and maintained by [Resplix, Inc.](https://resplix.com)

When you use Storefront:
- ✅ You can use it freely (personal, commercial, proprietary)
- ✅ You can modify it
- ✅ You must include the license and copyright
- ✅ No warranty is provided

---

## Roadmap

- [x] **v0.2:** Multi-part upload support (> 5GB files)
- [x] **v0.3:** Streaming pipes (Receiver<Bytes>/Sender<Bytes>)
- [ ] **v0.4:** Lifecycle utility maturation (inventory + transition/restore ergonomics)
- [ ] **v0.5:** Event webhooks on upload completion
- [ ] **v0.6:** Built-in malware scanning integration
- [ ] **v1.0:** Stable API, full documentation, production hardening

---

## Support

- **Issues:** [GitHub Issues](https://github.com/resplix/storefront/issues)
- **Discussions:** [GitHub Discussions](https://github.com/resplix/storefront/discussions)
- **Email:** eng@Resplix.com

---

## Inspiration & Credits

Storefront's design draws from:
- [OpenDAL](https://opendal.apache.org/) — Rust storage abstraction
- [Rclone](https://rclone.org/) — Multi-provider sync logic
- [AWS S3 Prefix Optimization](https://aws.amazon.com/blogs/aws-cloud-tech/how-to-find-and-fix-s3-prefix-partitioning-performance-issues/) — Path design patterns

---

**Built for Resplix infrastructure. Open source for the community. Enterprise-ready from day one.**

```
 _____ _             _____ ______             _   
/  ___| |           |  ___|  ____|           | |  
\ `--.| |_ ___  _ __| |_  | |_ _ __ ___  _ __| |_ 
 `--. \ __/ _ \| '__| _| |  _| '__/ _ \| '__| __|
/\__/ / || (_) | |  | |   | | | | | (_) | |  | |_ 
\____/ \__\___/|_|  \_|   \_| |_|  \___/|_|   \__|

Storage for the Next Generation.
```
