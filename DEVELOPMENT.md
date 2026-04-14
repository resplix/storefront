# Development Guide

## Project Structure

### Rust (`rust/`)

```
rust/
├── src/
│   ├── lib.rs              # Library root with module declarations
│   ├── client.rs           # Main Client interface
│   ├── config.rs           # Configuration types
│   ├── error.rs            # Error types and Result
│   ├── presign.rs          # Presigned URL handling
│   ├── path/
│   │   ├── mod.rs          # Path module root
│   │   └── resolver.rs     # PathResolver trait & implementations
│   └── provider/
│       ├── mod.rs          # Provider trait
│       ├── r2.rs           # Cloudflare R2 implementation
│       ├── gcs.rs          # Google Cloud Storage
│       ├── s3.rs           # Amazon S3
│       └── local.rs        # Local filesystem (dev/test)
├── examples/
│   ├── basic_usage.rs      # Basic path generation example
│   └── multi_provider.rs   # Multi-provider setup
├── tests/
│   ├── path_tests.rs       # Path system tests
│   └── integration_test.rs # Integration tests
├── Cargo.toml
└── Cargo.lock
```

### Go (`go/`)

```
go/
├── storage/
│   ├── client.go           # Main Client interface
│   ├── config.go           # Configuration types
│   ├── path.go             # Path generation & resolver
│   ├── presign.go          # Presigned URL handling
│   ├── errors.go           # Error types
│   └── provider/
│       ├── provider.go     # Provider interface
│       ├── r2.go           # Cloudflare R2 implementation
│       ├── gcs.go          # Google Cloud Storage
│       ├── s3.go           # Amazon S3
│       └── local.go        # Local filesystem (dev/test)
├── examples/
│   ├── basic_usage.go      # Basic path generation example
│   └── multi_provider.go   # Multi-provider setup
├── tests/
│   ├── path_test.go        # Path system tests
│   └── client_test.go      # Client tests
├── go.mod
└── go.sum
```

## Setup

### Prerequisites

- **Go:** 1.26+
- **Rust:** 1.75+ (via rustup)
- **Make:** For running tasks

### Initial Setup

```bash
# Clone repository
git clone https://github.com/resplix/storefront.git
cd storefront

# Install Go dependencies
cd go
go mod download

# Install Rust dependencies
cd ../rust
cargo build
```

## Running Tests

```bash
# Run all tests
make test

# Go only
make test-go

# Rust (unit tests)
make test-rs

# Rust (integration tests)
make test-integration

# With coverage
make coverage-go
make coverage-rs
```

## Code Style

### Go

```bash
# Format
make fmt-go

# Lint
make lint-go
```

### Rust

```bash
# Format
make fmt-rs

# Lint
make lint-rs
```

## Building

```bash
# Build both
make build

# Go only
cd go && go build ./...

# Rust only
cd rust && cargo build

# Rust release
cd rust && cargo build --release
```

## Key Interfaces

### Path Generation (Canonical Schema)

Both languages implement the same path format:

```
{user_id}/{category}/{yyyy-mm}/{uuid}.{ext}
```

Example: `user-123/avatars/2025-03/550e8400-e29b-41d4-a716-446655440000.jpg`

### Provider Interface

Each language implements a StorageProvider trait/interface with methods:

- `Upload(ctx, path, data)` → URL
- `Download(ctx, path)` → []byte
- `Delete(ctx, path)` → error
- `Exists(ctx, path)` → bool
- `PresignURL(ctx, path, method, expires)` → PresignedURL

## Provider-Specific Setup

### Google Drive (Rust)

The Google Drive provider uses the `google-drive3` v7 SDK, which aligns with `hyper` 1.x.

**Authentication:**

The provider expects an access token passed as a `String` in the credentials JSON. This allows the caller to handle the identity flow (e.g., using `yup-oauth2` or another OAuth manager) and refresh tokens as needed before passing them to Storefront.

```json
{
  "token": "your-access-token-string"
}
```

**Metadata Consistency:**

Drive v7 integration standardizes the metadata surface. The `stat()` method extracts the `size` property from the Drive API and maps it to the unified `size_bytes` field in `ObjectMetadata`.


## Adding a New Provider

### Rust Broadcast Pipeline

`storefront-rs` now also has an optional `pipeline` module for multicloud fanout.

The intended boundary is:

- the caller owns the producer side
- the caller hashes/encrypts/compresses once
- the caller sends shared `Arc<[u8]>` chunks through a stream
- Storefront owns multipart sink orchestration and backpressure

Core Rust pipeline types live in:

- `rust/storefront-rs/src/pipeline/mod.rs`

Important pieces:

- `MultipartSink`
- `BroadcastChunk`
- `BroadcastEvent`
- `BroadcastMode`
- `broadcast(stream, targets, config)`

This module is intentionally separate from `Client` so the core storage abstraction stays boring for single-provider workflows.

### Rust

1. Create `src/provider/newprovider.rs`
2. Implement the `StorageProvider` trait
3. Add module declaration to `src/provider/mod.rs`
4. Add tests in `tests/`

### Go

1. Create `storage/provider/newprovider.go`
2. Implement the `Provider` interface
3. Add tests in `tests/`

## Documentation

```bash
# Generate Rust docs
cd rust && cargo doc --no-deps --open

# View README
cat README.md
```

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) for guidelines.
