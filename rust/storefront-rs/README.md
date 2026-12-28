# storefront-rs

An asynchronous Rust object-storage client with shared path semantics and provider adapters for S3-compatible storage, Cloudflare R2, Google Cloud Storage, Azure Blob Storage, and local development.

```toml
[dependencies]
storefront-rs = "1"
```

The client exposes upload, native multipart upload, download, delete, existence checks, listing, metadata, copy, restore, and presigned URL operations. Optional `drive`, `dropbox`, and `onedrive` features enable consumer cloud providers.

See the [Storefront documentation](https://docs.resplix.com), [C ABI bindings](https://github.com/resplix/storefront/tree/main/bindings/cabi), and [source repository](https://github.com/resplix/storefront).

Licensed under Apache-2.0. Maintained by Derrick Mwangi and Resplix, Inc.
