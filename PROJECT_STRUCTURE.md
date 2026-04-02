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
│   │   └── multi_provider.rs    # Multi-provider setup
│   │
│   └── tests/                   # Integration tests
│       ├── path_tests.rs        # Path system tests
│       └── integration_test.rs  # Client integration tests
│
└── target/                      # Rust build output (git ignored)
```

## File Purposes

### Core Files

| File | Purpose |
|------|---------|
| `README.md` | Main project documentation, hero, quick start |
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
| `provider/{r2,gcs,s3,local}.go` | Implementation stubs for each provider |

### Rust Package (`rust/src/`)

| File | Purpose |
|------|---------|
| `lib.rs` | Module declarations, public exports |
| `client.rs` | Main client interface, CRUD operations |
| `config.rs` | Config struct, Provider enum, builder |
| `error.rs` | Custom error types (thiserror) |
| `presign.rs` | PresignedURL struct, expiration helpers |
| `path/mod.rs` | Path generation, canonical schema |
| `path/resolver.rs` | PathResolver trait, Category enum |
| `provider/mod.rs` | StorageProvider async trait |
| `provider/{r2,gcs,s3,local}.rs` | Implementation stubs |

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
    fn path_for(&self, user_id, category, filename) -> String
    async fn upload(&self, path, data) -> Result<String>
    async fn download(&self, path) -> Result<Vec<u8>>
    async fn delete(&self, path) -> Result<()>
    async fn exists(&self, path) -> Result<bool>
    async fn presign_url(&self, path, method, expires) -> Result<PresignedUrl>
}

// Provider trait
#[async_trait]
pub trait StorageProvider {
    async fn upload(...) -> Result<String>
    async fn download(...) -> Result<Vec<u8>>
    async fn delete(...) -> Result<()>
    async fn exists(...) -> Result<bool>
    async fn presign_url(...) -> Result<String>
}

// Path resolver
pub trait PathResolver: Send + Sync {
    fn resolve(&self, user_id, category, filename) -> String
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
```

## Next Steps

1. **Implement Providers:** Add SDK calls for R2, GCS, S3 in each language
2. **Write Integration Tests:** Test actual uploads/downloads
3. **Add Streaming:** Support large file uploads with streaming
4. **Setup CI:** GitHub Actions for Go/Rust testing
5. **Documentation:** Generate API docs and deployment guide
