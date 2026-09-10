# Provider Capabilities

This note is the reference for how Storefront should describe backend behavior through `Client::capabilities()` / `Client.Capabilities()`.

The goal is boring infra:

- callers say what they want
- providers report what they can do honestly
- Storefront chooses the execution path

Capability values should describe the current Storefront backend surface, not marketing copy and not future intent.

Verified against provider docs on April 5, 2026.

The Rust and Go implementations now share the same capability model and provider-family split:

- native providers stay separate when their control plane materially differs
- S3-compatible providers reuse the shared S3 transport with capability overrides
- lifecycle code branches on capabilities, not marketing names

## Capability Contract

```rust
pub enum ProviderClass {
    S3Compatible,
    GcsNative,
    AzureNative,
    Consumer,
    Local,
}

pub struct ProviderCapabilities {
    pub class: ProviderClass,
    pub list_supported: bool,
    pub stat_supported: bool,
    pub copy_supported: bool,
    pub delete_supported: bool,
    pub native_tiering: bool,
    pub restore_supported: bool,
    pub presign_supported: bool,
    pub multipart_upload: bool,
    pub range_fetch_supported: bool,
    pub batch_range_fetch_supported: bool,
    pub parallel_range_fetch_supported: bool,
    pub range_upload_supported: bool,
    pub max_range_fetch_size: Option<u64>,
    pub max_batch_ranges: Option<u16>,
}
```

The important rule is:

- `native_tiering` means Storefront can ask the backend to change class/tier natively
- `restore_supported` means Storefront can trigger a native restore/rehydration flow
- `copy_supported` means Storefront can do managed lifecycle work with copy-based fallbacks
- `range_fetch_supported` means the backend can serve byte-range reads via a provider-specific `Range` request
- `batch_range_fetch_supported` means a single request can service multiple range slices for the same object
- `parallel_range_fetch_supported` means the provider exposes a native parallel chunk-streaming surface rather than requiring the caller to fan out work itself
- unsupported range operations must return a clear provider error; no silent fallback should be treated as range support

In the current Rust lifecycle utility:

- `LifecycleService::restore_object()` uses native restore first when `restore_supported = true`
- otherwise it falls back to copy-back restore using configured tier buckets

## Current Backends

| Backend | Class | List | Stat | Copy | Delete | Native Tiering | Restore | Presign | Multipart | Notes |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| Azure Blob | `AzureNative` | yes | yes | yes | yes | yes | yes | no | no | Native tier changes and archive rehydration; current Storefront Azure backends do not expose SAS/presign yet. Range fetch is not a default capability unless the concrete SDK path explicitly supports it. |
| AWS S3 | `S3Compatible` | yes | yes | yes | yes | yes | yes | yes | yes | Best fit for native class transitions and Glacier-style restore flows. Range fetches are supported via S3 `GetObject` with `Range`. |
| Cloudflare R2 | `S3Compatible` | yes | yes | yes | yes | no | no | yes | yes | Storefront currently treats lifecycle transitions as managed copy/delete work. Range fetch is supported through the S3-compatible path. |
| GCS via S3/HMAC | `S3Compatible` | yes | yes | yes | yes | no | no | yes | yes | Good interoperability path, but not the full native GCS feature set. Range fetch is supported through the S3-compatible path. |
| DigitalOcean Spaces | `S3Compatible` | yes | yes | yes | yes | no | no | yes | yes | New preset backed by the shared S3-compatible transport. Range fetch support depends on the endpoint/backend behavior, but the shared S3 path exposes it. |
| Wasabi | `S3Compatible` | yes | yes | yes | yes | no | no | yes | yes | Current preset is conservative; native lifecycle semantics are not exposed yet. Range fetch support follows the shared S3-compatible transport. |
| MinIO | `S3Compatible` | yes | yes | yes | yes | no | no | yes | yes | Current preset is conservative because lifecycle/restore support depends on deployment wiring. Range fetch is supported through the S3 API when the deployment allows it. |
| Backblaze B2 (S3 API) | `S3Compatible` | yes | yes | yes | yes | no | no | yes | yes | Requires the account's S3 endpoint; lifecycle remains managed in Storefront. Range fetch follows the S3-compatible path. |
| GCS native SDK | `GcsNative` | yes | yes | yes | yes | yes | no | no | yes | Native storage classes and metadata surface. Range reads are not treated as a default capability unless the adapter explicitly supports them. |
| Google Drive | `Consumer` | yes | yes | no | yes | no | no | no | via adapter | Modernized v7 API support. Broadcast support via `MonolithicSinkAdapter`. Range fetch is unsupported by default. |
| Dropbox | `Consumer` | yes | yes | no | yes | no | no | no | via adapter | Modernized lifecycle schemas (`size_bytes`). Broadcast support via adapter. Range fetch is unsupported by default. |
| OneDrive | `Consumer` | yes | yes | no | yes | no | no | no | via adapter | Modernized error handling and lifecycle schemas. Broadcast support via adapter. Range fetch is unsupported by default. |
| Local | `Local` | yes | yes | yes | yes | no | no | no | yes | Filesystem-backed development provider rooted at `credentials.base_path/{bucket}`. Local range fetch is supported by the filesystem backend. |

## Range Read Semantics

Range reads are a capability, not a hidden transport assumption.

Storefront should only expose range reads when the backend clearly supports them through a real byte-range API or the shared S3-compatible `GetObject` path. The expectations are:

- `range_fetch_supported = true`: a provider can serve a single byte-range read
- `batch_range_fetch_supported = true`: a provider can satisfy multiple ranges in one request or via a defined batching API
- `parallel_range_fetch_supported = true`: the provider exposes an efficient parallel range stream surface
- unsupported backends must return a typed provider error like `provider does not support range fetch for ...`

This keeps the call path honest for callers and makes the range feature a real capability contract rather than an implicit assumption about the storage backend.

## Why GCS Stays Split

GCS is two different backends:

1. `gcs.rs`
   Uses the XML interoperability path with HMAC keys and the S3-compatible provider code path.

2. `gcs_native.rs`
   Uses the Google native SDK with service-account/ADC auth and the GCS-native control surface.

That split matters because the two paths do not expose the same lifecycle value.

### GCS Native

Use this when you want:

- native storage classes: `STANDARD`, `NEARLINE`, `COLDLINE`, `ARCHIVE`
- object metadata and control-plane operations through the Google SDK
- bucket retention policies and object holds in the wider GCS platform

Important nuance:

- GCS Archive is not like S3 Glacier. Cloud Storage documents low-latency access with no offline retrieval step across its storage classes, so Storefront marks `restore_supported = false` for GCS native because there is no separate native rehydration API to trigger.

### GCS via S3/HMAC

Use this when you want:

- one S3-compatible code path
- HMAC credentials instead of Google-native auth
- simpler interoperability for upload/download/presign

But keep in mind:

- this path is intentionally not treated as native GCS lifecycle/tiering
- signed URLs in GCS are documented on XML API endpoints, which fits the interoperability story, not the Google-native control path

## R2 Nuance

R2 used to be easy to summarize as “single hot tier only,” but that is no longer fully true.

As of April 5, 2026:

- Cloudflare documents `STANDARD` and `STANDARD_IA` in the S3 compatibility surface
- Cloudflare pricing docs also describe Standard storage and Infrequent Access storage

Storefront still reports:

- `native_tiering = false`
- `restore_supported = false`

That is intentional for now.

Reason:

- the current `R2Provider` is still an S3-compatible wrapper with managed lifecycle semantics
- Storefront has not yet implemented an R2-native tier transition API surface, policy compiler, or restore abstraction

So the docs should treat R2 lifecycle as:

- inspect/list/copy/delete/presign supported
- tier transitions managed by Storefront
- archive/restore semantics handled by copy-to-bucket workflows, not a native restore job

## S3-Compatible Family Guidance

Most serious infrastructure providers will fit one of two buckets:

1. truly native providers
   GCS native, Azure Blob

2. S3-compatible providers
   AWS S3, R2, DigitalOcean Spaces, Wasabi, MinIO, Backblaze B2 S3 API

That means we should avoid building a fully separate provider implementation unless the backend truly needs it.

One solid `S3Provider` plus capability overrides should cover most of:

- AWS S3
- Cloudflare R2
- DigitalOcean Spaces
- Wasabi
- MinIO
- Backblaze B2 S3-compatible API
- GCS interoperability/XML path

What changes per backend is usually:

- endpoint format
- auth flavor
- supported storage classes
- restore semantics
- tagging/object-lock/lifecycle depth

## Current S3-Compatible Presets

`storefront-rs` now exposes dedicated presets for these S3-compatible providers:

- `Provider::DigitalOceanSpaces`
- `Provider::Wasabi`
- `Provider::Minio`
- `Provider::BackblazeB2`

The current defaults are intentionally boring:

- `DigitalOcean Spaces` defaults to `https://{region}.digitaloceanspaces.com`
- `Wasabi` defaults to `https://s3.{region}.wasabisys.com`
- `MinIO` requires an explicit `endpoint`
- `Backblaze B2` requires an explicit S3 endpoint via `config.endpoint` or `credentials.s3_endpoint`

Those presets are optimized for reuse of the shared `S3Provider` transport, while `capabilities()` stays honest about the narrower lifecycle surface currently implemented in Storefront.

### DigitalOcean Spaces

- The official product docs position Spaces as an S3-compatible object store with optional CDN support.
- The current Storefront preset assumes standard S3-style object operations, presigning, and multipart uploads.
- It does not claim native archive/rehydration semantics because the preset is meant to be boring object storage first.

### Wasabi

- Wasabi exposes S3-style APIs and lifecycle controls, but the current Storefront preset does not yet translate those controls into `native_tiering`.
- That means lifecycle transitions remain managed in Storefront for now, even though Wasabi has richer policy concepts in its own platform.
- This keeps `capabilities()` honest about the backend behavior currently surfaced by `storefront-rs`.

### MinIO

- MinIO documents broad S3 API compatibility, including object copy, list, and even `RestoreObject`.
- Storefront still marks the preset conservatively because MinIO lifecycle/tiering behavior depends on deployment configuration and remote-tier wiring.
- If we later add an explicit MinIO deployment profile, that capability surface can become more specific without changing the caller API.

### Backblaze B2

- Backblaze supports both a native API and an S3-compatible API.
- Storefront currently uses the S3-compatible route because it fits the shared transport abstraction and preserves multipart/presign ergonomics.
- B2 users must provide the account's actual S3 endpoint; Storefront does not try to invent that endpoint for them.

## Planned Provider Notes

These are planning notes, not promises.

### Azure Blob

Azure is now a real native backend in `storefront-rs`.

The current implementations use:

- `Provider::Azure`
- `DefaultAzureCredential` for authentication
- in Go, `credentials.connection_string` is also supported for the native Azure Blob backend
- native access-tier transitions through Azure Blob tier APIs
- native archive rehydration through the same tier surface

The current limitations are intentional:

- no SAS/presign helper is exposed yet
- multipart/resumable Azure upload ergonomics are not wrapped yet
- the backend is optimized first for lifecycle control and honest capability reporting

### DigitalOcean Spaces

Spaces is S3-compatible and should almost certainly ride the `S3Provider` path first.

### Wasabi

Wasabi exposes S3-style lifecycle controls and is a good candidate for the shared S3-compatible path with capability overrides.

### MinIO

MinIO supports lifecycle management and tiering to remote targets, but that behavior is deployment-dependent. Treat MinIO capability values as environment-sensitive, not universal.

### Google Drive

- **Modernized:** April 14, 2026.
- **SDK:** `google-drive3` v7.0.0+.
- **Features:** Supports `list`, `stat`, `upload`, `download`, and `delete`.
- **Broadcast:** Supported via `MonolithicSinkAdapter`.
- **Note:** Standardized on `size_bytes` metadata for consistent cross-provider reporting.

### Dropbox & OneDrive

- **Modernized:** April 14, 2026.
- **Features:** Consistent metadata surface with `size_bytes` and robust error handling for existence checks.
- **Broadcast:** Both participate in the broadcast pipeline through the monolithic adapter bridge.

## Design Rules Going Forward

- Do not hardcode provider names in lifecycle orchestration if a capability check is enough.
- Do not collapse `GCS native` and `GCS via S3/HMAC` into one backend profile.
- Do not mark a capability as supported just because the cloud vendor has the feature somewhere.
- Prefer `S3Compatible` reuse over new provider files when the only real difference is endpoint/auth/capability overrides.

## Sources

- AWS S3 storage classes: https://docs.aws.amazon.com/AmazonS3/latest/userguide/storage-class-intro.html
- AWS S3 presigned URLs: https://docs.aws.amazon.com/AmazonS3/latest/userguide/using-presigned-url.html
- GCS storage classes: https://cloud.google.com/storage/docs/storage-classes
- GCS interoperability and XML/HMAC path: https://cloud.google.com/storage/docs/interoperability
- GCS signed URLs: https://cloud.google.com/storage/docs/access-control/signed-urls
- GCS retention policies: https://docs.cloud.google.com/storage/docs/using-bucket-lock
- GCS object holds: https://docs.cloud.google.com/storage/docs/object-holds
- Cloudflare R2 pricing and storage classes: https://developers.cloudflare.com/r2/pricing/
- Cloudflare R2 S3 compatibility: https://developers.cloudflare.com/r2/api/s3/api/
- Cloudflare R2 presigned URLs: https://developers.cloudflare.com/r2/api/s3/presigned-urls/
- Cloudflare R2 multipart uploads: https://developers.cloudflare.com/r2/objects/multipart-objects/
- Azure Blob access tiers overview: https://learn.microsoft.com/en-us/azure/storage/blobs/access-tiers-overview
- Azure Blob tier management: https://learn.microsoft.com/en-us/azure/storage/blobs/access-tiers-online-manage
- Azure Blob rehydration: https://learn.microsoft.com/en-us/azure/storage/blobs/archive-rehydrate-to-online-tier
- Azure SAS overview: https://learn.microsoft.com/en-us/azure/storage/common/storage-sas-overview
- Azure Go `azblob` SDK: https://pkg.go.dev/github.com/Azure/azure-sdk-for-go/sdk/storage/azblob
- Azure Go `azidentity` SDK: https://pkg.go.dev/github.com/Azure/azure-sdk-for-go/sdk/azidentity
- DigitalOcean Spaces overview: https://docs.digitalocean.com/products/spaces/
- Wasabi lifecycle policies: https://docs.wasabi.com/v1/docs/how-do-i-configure-object-lifecycle-policies-with-wasabi
- Wasabi lifecycle workflow/security notes: https://docs.wasabi.com/docs/lifecycle-workflow-and-security-considerations
- MinIO lifecycle management: https://docs.min.io/enterprise/aistor-object-store/administration/object-lifecycle-management/
- Backblaze B2 S3-compatible API: https://www.backblaze.com/docs/en/cloud-storage-call-the-s3-compatible-api
- Backblaze B2 S3-compatible features: https://www.backblaze.com/b2/docs/s3_compatible_api.html
- Backblaze B2 Object Lock via S3-compatible API: https://www.backblaze.com/docs/cloud-storage-enable-object-lock-with-the-s3-compatible-api
