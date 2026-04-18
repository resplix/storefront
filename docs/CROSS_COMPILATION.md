# Storefront Cross-Compilation Guide

Storefront provides a universal C ABI that can be compiled for almost any OS and architecture. To simplify the "Linking Phase"—which usually requires complex cross-compiler toolchains—we recommend using **Zig** via `cargo-zigbuild`.

## Why Zig?

Compiling Rust to a different OS is easy (`cargo build --target ...`), but **linking** to the target's C library (libc) is difficult. 
- **The Problem**: You normally need a full GCC/Clang cross-compiler for every target OS.
- **The Solution**: Zig contains the C headers and libraries for every major OS/architecture version out-of-the-box. `cargo-zigbuild` leverages this to make cross-compilation "just work."

## Prerequisites

1.  **Rust**: Installed via [rustup](https://rustup.rs/).
2.  **Zig**: Version `0.15.2` (verified). Install via `brew install zig` or from [ziglang.org](https://ziglang.org/download/).
3.  **cargo-zigbuild**:
    ```bash
```bash
cargo install cargo-zigbuild
```

## Automated CI/CD (Recommended)

We maintain a GitHub Actions pipeline that automatically builds and packages these binaries for every release tag (`v*`). 

**For most users**, we recommend downloading the pre-compiled artifacts from the [GitHub Releases](https://github.com/Resplix/storefront/releases) page. Each release contains a `storefront-native-<os>-<arch>` package with all necessary headers and libraries.

## Manual Toolchain Setup

Add the Rust targets you wish to build for:

```bash
rustup target add x86_64-unknown-linux-gnu
rustup target add aarch64-apple-darwin
# etc.
```

## Cross-Compilation Workflow

Navigate to the CABI directory:
```bash
cd bindings/cabi
```

### 1. Build for Linux (Ubuntu/Debian)
```bash
cargo zigbuild --release --target x86_64-unknown-linux-gnu
```

### 2. Build for Windows (from Linux/macOS)
```bash
cargo zigbuild --release --target x86_64-pc-windows-msvc
```

### 3. Build for Apple Silicon (macOS)
```bash
cargo zigbuild --release --target aarch64-apple-darwin
```

## Target Reference Table

| Goal | Target Triple | Artifact |
| :--- | :--- | :--- |
| **Windows x64** | `x86_64-pc-windows-msvc` | `storefront_cabi.dll` |
| **Linux x64 (glibc)** | `x86_64-unknown-linux-gnu` | `libstorefront_cabi.so` |
| **Linux ARM64** | `aarch64-unknown-linux-gnu` | `libstorefront_cabi.so` |
| **macOS x64** | `x86_64-apple-darwin` | `libstorefront_cabi.dylib` |
| **macOS ARM64** | `aarch64-apple-darwin` | `libstorefront_cabi.dylib` |
| **Embedded (Static)** | `x86_64-unknown-linux-musl` | `libstorefront_cabi.a` |

## Artifact Location

After a successful `zigbuild`, your binaries will be located in:
`target/<target-triple>/release/`

> [!TIP]
> **Static Linking**: If you are deploying to a resource-constrained embedded device, use the `musl` target. This produces a "Static Library" (`.a`) that has zero dependencies on the host's C library.

## Troubleshooting

- **Missing glibc version**: If your target Linux system has an old glibc, specify the version:
  ```bash
  cargo zigbuild --release --target x86_64-unknown-linux-gnu.2.27
  ```
- **Windows Headers**: `cargo-zigbuild` handles MSVC linking automatically without requiring a full Visual Studio installation.
