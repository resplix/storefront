# @resplix/storefront-node

Node.js native bindings for [Storefront](https://github.com/resplix/storefront), built with napi-rs and backed by the Rust storage client.

This package wraps the Rust implementation via [napi-rs](https://napi.rs), giving you the same battle-tested provider logic with native performance, not WASM.

## Installation

```bash
npm install @resplix/storefront-node
```

## Quick Start

```typescript
import {
  StorefrontClient,
  generatePathJs,
  parsePathJs,
  validateUserIdJs,
} from '@resplix/storefront-node';

// --- Core path helpers (no provider needed) ---

validateUserIdJs('user-123'); // throws if invalid

const path = generatePathJs('user-123', 'uploads', 'report.pdf');
// => "user-123/uploads/2026-04/550e8400-e29b-41d4-a716-446655440000.pdf"

const parts = parsePathJs(path);
// => { userId: "user-123", category: "uploads", month: "2026-04", objectId: "...", extension: "pdf" }

// --- Provider-backed client ---

const client = await StorefrontClient.create({
  provider: 's3',
  bucket: 'my-bucket',
  credentials: { accessKey: '...', secretKey: '...' },
  region: 'us-east-1',
});

const storagePath = client.generatePath('user-123', 'uploads', 'report.pdf');

await client.upload(storagePath, Buffer.from('file contents'));
const data = await client.download(storagePath);
const exists = await client.exists(storagePath);
await client.delete(storagePath);

const presigned = await client.presignUrl(storagePath, 'GET', 3600);
console.log(presigned.url);       // Presigned URL
console.log(presigned.expiresAt); // ISO 8601 timestamp
```

## Supported Providers

| Provider | Config key | Notes |
|----------|-----------|-------|
| **AWS S3** | `"s3"` | Full support |
| **Cloudflare R2** | `"r2"` | S3-compatible wrapper |
| **Google Cloud Storage** | `"gcs"` | S3 HMAC or native SDK |
| **Azure Blob Storage** | `"azure"` | Native Azure SDK |
| **Local (MinIO)** | `"local"` | For dev/testing |

## Building from Source

```bash
cd bindings/node
npm install
npm run build
```

Requires Node.js and a Rust toolchain. The package ships its generated native addon for supported release targets.

## License

Apache-2.0

See the [Storefront documentation](https://docs.resplix.com) and [release notes](https://github.com/resplix/storefront/releases).
