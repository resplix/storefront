# Storefront Bindings Architecture

## Goal

Expose Storefront to JavaScript, Python, C++, and Zig consumers with three tiers:

1. **Core-only**: Path generation, validation, parsing — safe for browser WASM and lightweight use.
2. **Universal Native (FFI)**: A thin C ABI (`bindings/cabi`) that exposes the full provider surface to any C-compatible language.
3. **Provider-backed High-Level Ops**: Idiomatic wrappers (Node.js/NAPI, Python/PyO3, C++/C++20, Zig) for full storage operations.

## Layout

rust/storefront-core/         Core Rust crate with path/schema primitives
rust/                         storefront-rs — native Rust client + providers (S3, R2, GCS, Local)
bindings/npm/crate/           storefront-wasm — WASM binding (core-only, browser-safe)
bindings/cabi/                storefront-cabi — Universal C ABI (foundation for native bindings)
bindings/cabi/storefront.hpp  C++20 header-only wrapper
bindings/cabi/storefront.zig  Idiomatic Zig wrapper
bindings/node/                @resplix/storefront-node — napi-rs native binding (full providers)
bindings/python/              storefront-py — PyO3/maturin binding (full providers)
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
| `storefront-cabi` | Universal | ✅ Full | FFI (extern "C") |
| `storefront.hpp` | C++20 | ✅ Full | Header-only wrapper around CABI |
| `storefront.zig` | Zig | ✅ Full | Native import of CABI |
| `@resplix/storefront-node` | Node.js | ✅ Full | napi-rs (async Rust → JS Promises) |
| `storefront-py` | Python | ✅ Full | PyO3 + maturin (internal Tokio runtime) |

The provider layer depends on native SDKs, async runtimes, and credentials. That fits Python and Node native bindings but **not** browser WASM.

## Architecture

```
┌─────────────────────────────────────────────────────────┐
│                    storefront-core                      │
│        path · category · validation · parsing           │
└──────────┬──────────────┬──────────┬──────────┬─────────┘
           │              │          │          │
  ┌────────▼────┐  ┌──────▼─────┐  ┌─▼──────┐  ┌▼─────────┐
  │ storefront  │  │ storefront │  │ store- │  │  store-  │
  │    -wasm    │  │   -node    │  │ front  │  │  front   │
  │  (core)     │  │ (NAPI-RS)  │  │  -py   │  │  -cabi   │
  │  browser    │  │  Node.js   │  │ (PyO3) │  │  (FFI)   │
  └─────────────┘  └──────┬─────┘  └──┬─────┘  └──┬───────┘
                          │           │           │
                          └───────┬───┴───────────┘
                                  │
                   ┌──────────────▼─────────────┐
                   │       storefront-rs        │
                   │ Client · Config · Provider │
                   │ S3 · R2 · GCS · Local      │
                   └────────────────────────────┘
```

## Technical Deep-Dive: Symbol Resolution

The bridge between the managed Rust world and unmanaged native code (C, C++, Zig) is built on the **Standard C ABI**.

### Stable Entry Points
To ensure that other languages can reliably find functions within the compiled library, we use two critical Rust attributes:
- `#[no_mangle]`: This prevents the Rust compiler from renaming function symbols. A function named `sf_client_new` will appear exactly as `sf_client_new` in the library's exported symbol table.
- `pub extern "C"`: This tells the compiler to use the standard C calling convention (cdecl), ensuring compatibility with any native compiler.

### Opaque Pointer Pattern
To maintain memory safety while passing objects across the FFI boundary, we use **Opaque Pointers** (Handles). 
- A structure like `SfClient` is defined in Rust, but its fields are not exposed to the C header. 
- The C side only sees a pointer `SfClient*`. 
- This prevents native code from accidentally modifying Rust-owned data while allowing it to pass handles back to Rust for operations.

### Memory Lifecycle
1. **Allocation**: Rust allocates the object and returns a raw pointer (`Box::into_raw`).
2. **Access**: Native code passes the pointer back to Rust. Rust temporarily re-acquires a reference (`&*ptr`) to perform work.
3. **Deallocation**: Native code must call a specific free function (e.g., `sf_client_free`). Rust re-wraps the pointer in a `Box` (`Box::from_raw`), which then goes out of scope and frees the memory appropriately.

## Verified Native Toolchains (v1.0)
- **Rust**: `1.93.1`
- **Zig**: `0.15.2`
- **C++**: `g++ (MinGW/MSYS2) 15.2.0`
- **Header Generation**: `cbindgen 0.29.2`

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
- ✅ `storefront-cabi` — Universal C ABI with feature parity
- ✅ `storefront-node` — compiles, full provider support via napi-rs
- ✅ `storefront-py` — compiles, full provider support via PyO3

## Suggested Next Steps

1. Add JSON conformance fixtures shared by Go, Rust, JS, and Python.
2. Add provider mocks for unit testing without real backends.
3. `maturin develop` + Python integration test against MinIO.
4. `napi build` + Node integration test against MinIO.
5. Publish bindings after shared conformance suite passes.
