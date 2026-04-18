# Project Structure Summary

## Directory Tree

```
storefront/
├── README.md                    # Main project documentation
├── Makefile                     # Build and test automation
├── .gitignore                   # Git ignore rules
├── DEVELOPMENT.md               # Development guide
├── CONTRIBUTING.md              # Contribution guidelines
│
├── config/
│   ├── example.yaml             # Example configuration (all providers)
│   ├── dev.yaml                 # Development configuration (local)
│   └── prod.yaml                # Production configuration template
│
├── spec/
│   └── PATH_SCHEMA.md           # Canonical path schema specification
│
├── go/                          # Go implementation
│   ├── go.mod                   # Go module definition
│   ├── go.sum                   # Go dependencies lock
│   │
│   ├── storage/                 # Core storage package
│   │   ├── client.go            # Main client interface
│   │   ├── config.go            # Configuration types
│   │   ├── path.go              # Path generation & PathResolver
│   │   ├── presign.go           # Presigned URL handling
│   │   ├── errors.go            # Custom error types
│   │   │
│   │   └── provider/            # Provider implementations
│   │       ├── provider.go      # Provider interface
│   │       ├── r2.go            # Cloudflare R2
│   │       ├── gcs.go           # Google Cloud Storage
│   │       ├── s3.go            # Amazon S3
│   │       └── local.go         # Local filesystem (dev/test)
│   │
│   ├── examples/                # Usage examples
│   │   ├── basic_usage.go       # Basic path generation
│   │   └── multi_provider.go    # Multi-provider setup
│   │
│   └── tests/                   # Test files
│       ├── path_test.go         # Path generation tests
│       └── client_test.go       # Client tests
│
├── rust/                        # Rust implementation
│   ├── Cargo.toml               # Rust package manifest
│   ├── Cargo.lock               # Rust dependencies lock
│   │
│   ├── src/
│   │   ├── lib.rs               # Library root (module declarations)
│   │   ├── client.rs            # Main client interface
│   │   ├── config.rs            # Configuration types
│   │   ├── error.rs             # Error types
│   │   ├── presign.rs           # Presigned URL handling
│   │   │
│   │   ├── path/                # Path module
│   │   │   ├── mod.rs           # Path module root
│   │   │   └── resolver.rs      # PathResolver trait & implementations
│   │   │
│   │   └── provider/            # Provider implementations
│   │       ├── mod.rs           # StorageProvider trait
│   │       ├── r2.rs            # Cloudflare R2
│   │       ├── gcs.rs           # Google Cloud Storage
│   │       ├── s3.rs            # Amazon S3
│   │       └── local.rs         # Local filesystem (dev/test)
│   │
│   ├── examples/                # Usage examples
│   │   ├── basic_usage.rs       # Basic path generation
# Project Structure Summary

## Directory Tree

```
storefront/
├── README.md                    # Main project documentation
├── Makefile                     # Build and test automation
├── .gitignore                   # Git ignore rules
├── DEVELOPMENT.md               # Development guide
├── CONTRIBUTING.md              # Contribution guidelines
│
├── config/
│   ├── example.yaml             # Example configuration (all providers)
│   ├── dev.yaml                 # Development configuration (local)
│   └── prod.yaml                # Production configuration template
│
├── spec/
│   └── PATH_SCHEMA.md           # Canonical path schema specification
│
├── go/                          # Go implementation
│   ├── go.mod                   # Go module definition
│   ├── go.sum                   # Go dependencies lock
│   │
│   ├── storage/                 # Core storage package
│   │   ├── client.go            # Main client interface
│   │   ├── config.go            # Configuration types
│   │   ├── path.go              # Path generation & PathResolver
│   │   ├── presign.go           # Presigned URL handling
│   │   ├── errors.go            # Custom error types
│   │   │
│   │   └── provider/            # Provider implementations
│   │       ├── provider.go      # Provider interface
│   │       ├── r2.go            # Cloudflare R2
│   │       ├── gcs.go           # Google Cloud Storage
│   │       ├── s3.go            # Amazon S3
│   │       └── local.go         # Local filesystem (dev/test)
│   │
│   ├── examples/                # Usage examples
│   │   ├── basic_usage.go       # Basic path generation
│   │   └── multi_provider.go    # Multi-provider setup
│   │
│   └── tests/                   # Test files
│       ├── path_test.go         # Path generation tests
│       └── client_test.go       # Client tests
│
├── rust/                        # Rust implementation
│   ├── storefront-core/         # Shared schema/path logic
│   └── storefront-rs/           # Main provider/lifecycle logic
│
├── bindings/                    # Cross-language bindings
│   ├── cabi/                    # Universal C ABI (Foundation)
│   │   ├── src/lib.rs           # C ABI implementation (Rust)
│   │   ├── storefront.h         # Generated C header
│   │   ├── storefront.hpp       # C++20 header-only wrapper
│   │   └── storefront.zig       # Zig wrapper
│   ├── node/                    # Node.js native binding (napi-rs)
│   └── python/                  # Python native binding (PyO3)
│
└── target/                      # Build output (git ignored)
```

Note: the Rust side has since been split into `rust/storefront-core/` and `rust/storefront-rs/`. The tree above shows the original layout, but the current active Rust crate for providers and lifecycle work is `rust/storefront-rs/`.

## File Purposes

### Core Files

| File | Purpose |
|------|---------|
| `README.md` | Main project documentation, hero, quick start |
| `docs/LIFECYCLE_GUIDE.md` | Lifecycle utility guide with tiering and restore examples |
| `Makefile` | Build, test, fmt, lint automation |
| `.gitignore` | Git ignore patterns (Go + Rust) |
| `DEVELOPMENT.md` | Setup, folder structure, dev workflow |
| `CONTRIBUTING.md` | Contribution guidelines and PR process |

### Configuration

| File | Purpose |
|------|---------|
| `config/example.yaml` | Complete config example (all providers) |
| `config/dev.yaml` | Local development configuration |
| `config/prod.yaml` | Production template (uses env vars) |

### Specification

| File | Purpose |
|------|---------|
| `spec/PATH_SCHEMA.md` | Canonical path format & validation rules |

### Go Package (`go/storage/`)

| File | Purpose |
|------|---------|
| `client.go` | Main client interface, CRUD operations |
| `config.go` | Config struct, validation, builder pattern |
| `path.go` | Path generation, PathResolver trait, Category enum |
| `presign.go` | PresignedURL struct, TTL helpers |
| `errors.go` | Custom error types (ErrorType enum) |
| `provider/provider.go` | Provider interface definition |
| `provider/{azure,r2,gcs,gcs_native,s3,spaces,wasabi,minio,b2,local}.go` | Provider implementations, native backends, and S3-compatible presets |

### Rust Packages (`rust/`)

| File | Purpose |
|------|---------|
| `rust/storefront-core/src/lib.rs` | Shared schema/path exports for every binding |
| `rust/storefront-core/src/path.rs` | Canonical path generation, parsing, validation |
| `rust/storefront-rs/src/client.rs` | Main native Rust client interface |
| `rust/storefront-rs/src/lifecycle/mod.rs` | Boring lifecycle utility types + service |
| `rust/storefront-rs/src/pipeline/mod.rs` | Optional multicloud broadcast + multipart sink primitives |
| `rust/storefront-rs/src/provider/mod.rs` | StorageProvider async trait plus lifecycle inventory surface |
| `rust/storefront-rs/src/provider/{r2,gcs,gcs_native,azure,s3,spaces,wasabi,minio,b2,local}.rs` | Provider implementations, native backends, and S3-compatible presets |

### Native Bindings (`bindings/`)

| File | Purpose |
|------|---------|
| `bindings/cabi/src/lib.rs` | C ABI implementation (matches high-level bindings) |
| `bindings/cabi/storefront.h` | Generated C header for native integration |
| `bindings/cabi/storefront.hpp` | Modern C++20 RAII wrapper |
| `bindings/cabi/storefront.zig` | Idiomatic Zig wrapper |
| `bindings/node/` | Node.js N-API binding package |
| `bindings/python/` | Python PyO3/Maturin package |

### Tests

| Directory | Purpose |
|-----------|---------|
| `go/tests/` | Go unit and integration tests |
| `rust/tests/` | Rust integration tests |

### Examples

| Directory | Purpose |
|-----------|---------|
| `go/examples/` | Go usage examples (runnable with `go run`) |
| `rust/examples/` | Rust usage examples (runnable with `cargo run --example`) |

## Key Interfaces

### Rust

```rust
// Client (main interface)
impl Client {
    fn new(config: Config) -> Self
    fn path_for(&self, user_id, category, filename) -> Result<String>
    async fn upload(&self, path, data, content_length) -> Result<String>
    async fn download(&self, path) -> Result<AsyncRead>
    async fn delete(&self, path) -> Result<()>
    async fn exists(&self, path) -> Result<bool>
    async fn list(&self, prefix) -> Result<Vec<ObjectInfo>>
    async fn stat(&self, path) -> Result<ObjectMetadata>
    async fn copy(&self, request) -> Result<()>
    async fn capabilities(&self) -> Result<ProviderCapabilities>
    async fn presign_url(&self, path, method, expires) -> Result<PresignedUrl>
}

// Provider trait
#[async_trait]
pub trait StorageProvider {
    async fn upload(...) -> Result<String>
    async fn upload_multi_part(...) -> Result<String>
    async fn download(...) -> Result<AsyncRead>
    async fn delete(...) -> Result<()>
    async fn exists(...) -> Result<bool>
    async fn list(...) -> Result<Vec<ObjectInfo>>
    async fn stat(...) -> Result<ObjectMetadata>
    async fn copy(...) -> Result<()>
    async fn capabilities(...) -> Result<ProviderCapabilities>
    async fn presign_url(...) -> Result<String>
}

// Lifecycle utility
pub struct LifecycleService<'a> { ... }
impl LifecycleService<'a> {
    async fn inspect_object(&self, path) -> Result<ObjectMetadata>
    async fn transition_object(&self, request) -> Result<()>
    async fn restore_object(&self, request) -> Result<RestoreStatus>
}
```

### Go

```go
// Client (main interface)
type Client struct { ... }

func NewClient(ctx, config) (*Client, error)
func (c *Client) PathFor(userID, category, filename) (string, error)
func (c *Client) Upload(ctx, path, data) (string, error)
func (c *Client) Download(ctx, path) ([]byte, error)
func (c *Client) Delete(ctx, path) error
func (c *Client) Exists(ctx, path) (bool, error)
func (c *Client) PresignUpload(ctx, path, expires) (*PresignedURL, error)

// Provider interface
type Provider interface {
    Upload(ctx, path, data) (string, error)
    Download(ctx, path) ([]byte, error)
    Delete(ctx, path) error
    Exists(ctx, path) (bool, error)
    PresignURL(ctx, path, method, expires) (*PresignedURL, error)
}

// Path resolver
type PathResolver interface {
    Resolve(userID, category, filename) (string, error)
}

### C ABI

```c
// Storefront C Client
SfClient* sf_client_new(const char* config_json, SfError** err);
SfClient* sf_client_new_with_params(const char* provider, const char* bucket, ...);
int sf_client_upload(SfClient* client, const char* path, const uint8_t* data, size_t len, SfError** err);
uint8_t* sf_client_download(SfClient* client, const char* path, size_t* len, SfError** err);
char* sf_client_presign_url(SfClient* client, const char* path, const char* method, uint64_t expires, SfError** err);
```
```

## Path Schema

Canonical format enforced across both languages:

```
{user_id}/{category}/{yyyy-mm}/{uuid}.{ext}
```

Example: `user-123/avatars/2025-03/550e8400-e29b-41d4-a716-446655440000.jpg`

## Build & Test

```bash
# All
make build
make test
make lint
make fmt

# Go only
cd go && go build ./... && go test ./...

# Rust only
cd rust && cargo build && cargo test

# Bindings
make generate-headers
make build-bindings
```

## Next Steps

1. **Implement Providers:** Add SDK calls for R2, GCS, S3 in each language
2. **Lifecycle Utility:** Mature list/stat/copy/capabilities across providers
3. **Write Integration Tests:** Test actual uploads/downloads and lifecycle transitions
4. **Setup CI:** GitHub Actions for Go/Rust testing
5. **Documentation:** Generate API docs and deployment guide
