# Storefront Bindings Architecture

## Goal

Expose Storefront to JavaScript and Python consumers with two tiers:

1. **Core-only**: Path generation, validation, parsing — safe for browser WASM and lightweight use.
2. **Provider-backed**: Full storage operations (upload, download, delete, presign) via native Rust providers.

## Layout

```text
rust/storefront-core/         Core Rust crate with path/schema primitives
rust/                         storefront-rs — native Rust client + providers (S3, R2, GCS, Local)
bindings/npm/crate/           storefront-wasm — WASM binding (core-only, browser-safe)
bindings/node/                @resplix/storefront-node — napi-rs native binding (core + providers)
bindings/python/              storefront-py — PyO3/maturin binding (core + providers)
```

## Why this split

### storefront-core

Pure, portable logic with zero I/O dependencies:

- Category normalization
- User ID validation
- Extension normalization
- Path generation
- Path parsing

### storefront-rs

Native Rust client with async provider implementations:

- S3 (AWS SDK)
- R2 (Cloudflare, via S3 compat)
- GCS (native SDK or S3 HMAC)
- Local (MinIO-backed, for dev)

### Bindings

| Package | Runtime | Providers | How |
|---------|---------|-----------|-----|
| `storefront-wasm` | Browser + Node | ❌ Core only | wasm-bindgen |
| `@resplix/storefront-node` | Node.js | ✅ Full | napi-rs (async Rust → JS Promises) |
| `storefront-py` | Python | ✅ Full | PyO3 + maturin (internal Tokio runtime) |

The provider layer depends on native SDKs, async runtimes, and credentials. That fits Python and Node native bindings but **not** browser WASM.

## Architecture

```
┌─────────────────────────────────────────────────┐
│              storefront-core                    │
│  path · category · validation · parsing         │
└──────────┬──────────────┬──────────┬────────────┘
           │              │          │
  ┌────────▼────┐  ┌──────▼─────┐  ┌▼─────────────┐
  │ storefront  │  │ storefront │  │  storefront   │
  │    -wasm    │  │   -node    │  │     -py       │
  │  (core)     │  │ (core +    │  │ (core +       │
  │  browser    │  │  providers)│  │  providers)   │
  └─────────────┘  └──────┬─────┘  └──────┬────────┘
                          │               │
                   ┌──────▼───────────────▼──────┐
                   │       storefront-rs          │
                   │  Client · Config · Provider  │
                   │  S3 · R2 · GCS · Local       │
                   └──────────────────────────────┘
```

## Build Commands

```bash
# Core tests
cargo test -p storefront-core

# Main crate check
cargo check -p storefront-rs

# WASM binding
cd bindings/npm/crate && wasm-pack build

# Node native binding
cd bindings/node && npm install && npm run build

# Python binding
cd bindings/python && maturin develop
```

## Current Status

- ✅ `storefront-core` — standalone, tests pass
- ✅ `storefront-rs` — compiles, depends on core, integration tests gated
- ✅ `storefront-wasm` — compiles, core-only
- ✅ `storefront-node` — compiles, full provider support via napi-rs
- ✅ `storefront-py` — compiles, full provider support via PyO3

## Suggested Next Steps

1. Add JSON conformance fixtures shared by Go, Rust, JS, and Python.
2. Add provider mocks for unit testing without real backends.
3. `maturin develop` + Python integration test against MinIO.
4. `napi build` + Node integration test against MinIO.
5. Publish bindings after shared conformance suite passes.
