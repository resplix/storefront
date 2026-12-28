# Storefront Native C ABI

This directory contains the universal native FFI layer for Storefront. It enables high-performance integration with C, C++, Zig, and any other language that can interface with the C ABI.

Source, releases, and issues: [resplix/storefront](https://github.com/resplix/storefront). The C ABI library is distributed as an asset on the matching GitHub release; this Cargo package is not published as a standalone crates.io crate. Licensed under Apache-2.0.

## Verified Toolchain Versions

These versions are verified for the v1.0 release:

| Component | Version | Environment |
|-----------|---------|-------------|
| **Rust**  | `1.93.1` | MSVC / Stable |
| **Zig**   | `0.15.2` | Native / Clang-based |
| **C++**   | `15.2.0` | g++ (MSYS2 / MinGW) |
| **cbindgen** | `0.29.2` | Native |

## Understanding the FFI Connection

To eliminate ambiguity, it is important to understand the relationship between the files in this directory and the compiled binary:

1.  **Declarations (`storefront.h`, `storefront.hpp`, `storefront.zig`)**:
    - These files contain **no logic**. They only describe the storage layout and function signatures (function pointers). 
    - The compiler uses these to know *how* to call the functions (arguments, return types).
2.  **Implementation (`storefront_cabi.dll` / `.so`)**:
    - This is the "Unmanaged Code." It contains the actual compiled logic from Rust.
    - Rust uses `#[no_mangle]` to ensure function names (like `sf_client_new`) remain exactly as written in the binary's symbol table.
3.  **Linking (The Bridge)**:
    - At build time, the **Linker** resolves the calls in your code to the implementation in the library.
    - On Windows, we typically link against a `.lib` (import library) which points to the `.dll`.

## Compilation & Linking Guide

### C++20 (GCC/Clang)
The `storefront.hpp` is a header-only wrapper around the C ABI. 

**Compile:**
```bash
g++ -std=c++20 -I. main.cpp -Ltarget/release -lstorefront_cabi -o app.exe
```
> [!IMPORTANT]
> Ensure `storefront_cabi.dll` is in the same directory as `app.exe` or in your `PATH` at runtime.

### Zig
Zig uses `@cImport` to parse the C header directly.

**Test/Run:**
```bash
zig test module.zig -I. -Ltarget/release -lstorefront_cabi -lc
```
> [!NOTE]
> Linking against `libc` (`-lc`) is required when using `@cImport` with the C ABI.

## Technical Architecture: Symbol Resolution

All native functions follow the pattern:
- **Rust Side**: `#[no_mangle] pub extern "C" fn sf_...`
- **C Side**: `sf_error* sf_client_new(...)`

This ensures that the Rust compiler does not rename the functions (mangling) and respects the standard C calling convention. Opaque pointers (handles) are used to refer to Rust-owned state (like the `Client` or `Error` objects) without exposing Rust's internal memory layout.

### Memory Ownership
- **Native -> Rust**: Pointers passed to Rust are borrowed. Rust will not free them.
- **Rust -> Native**: Any pointer returned (or set in an out-parameter) is **owned by the caller** unless specified otherwise. Always use the provided `sf_..._free` functions to avoid memory leaks.
