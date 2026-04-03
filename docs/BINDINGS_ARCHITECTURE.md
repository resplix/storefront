# Storefront Bindings Architecture

## Goal

Expose the stable Storefront schema and path logic to JavaScript and Python without forcing cloud-provider SDKs through FFI or WebAssembly.

## Layout

```text
rust/storefront-core/     Core Rust crate with path/schema primitives
bindings/npm/             JavaScript package scaffold powered by wasm-bindgen
bindings/python/          Python package scaffold powered by PyO3/maturin
```

## Why this split

`storefront-core` owns the logic that should stay identical across languages:

- category normalization
- user ID validation
- extension normalization
- path generation
- path parsing

The provider layer stays outside this boundary because it depends on native SDKs, async runtimes, credentials, and network semantics that do not map cleanly into browser WASM or lightweight FFI packages.

## Current status

- The core crate is standalone and additive.
- The npm binding is scaffolded around `wasm-bindgen`.
- The Python binding is scaffolded around `PyO3` and `maturin`.
- Existing Go and Rust provider implementations remain unchanged.

## Suggested next steps

1. Add JSON conformance fixtures shared by Go, Rust, JS, and Python.
2. Make the main Rust crate depend on `storefront-core` for path logic.
3. Stabilize the Rust provider implementation and tests.
4. Publish bindings only after the shared conformance suite passes.
