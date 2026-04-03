# Storefront WASM Binding

This package is a scaffold for exposing `storefront-core` to JavaScript via WebAssembly.

## Scope

Use this package for:

- path generation
- path parsing
- user ID validation
- category normalization

Do not put cloud-provider credentials or direct S3/GCS/R2 SDK operations in this package. Keep provider I/O in native runtimes or behind a service boundary.

## Build

```bash
cd bindings/npm
npm run build
```

## Intended API

```ts
import init, {
  generate_path_js,
  generate_path_with_parts_js,
  normalize_category_js,
  parse_path_js,
  validate_user_id_js
} from "@resplix/storefront-wasm";
```

