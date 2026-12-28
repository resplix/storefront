# storefront_dart

Dart FFI bindings for Storefront. The package provides a `StorefrontClient` for upload, multipart upload, download, delete, existence checks, and presigned URLs, plus path helpers.

## Native library

The Dart package does not bundle platform libraries. Build or download the matching Storefront C ABI library and pass its path to `StorefrontClient.init` or `StorefrontClient.initWithParams` using `libPath`.

See the [C ABI guide](../cabi/README.md), [Storefront documentation](https://docs.resplix.com), and [release guide](../../docs/RELEASING.md).

The package and native bindings are early-stage. Check provider support and platform availability before adopting them.
