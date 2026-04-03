# Storefront Python Binding

This package is a scaffold for exposing `storefront-core` to Python through `PyO3` and `maturin`.

## Scope

Use this package for:

- path generation
- path parsing
- user ID validation
- category normalization

Keep provider-specific SDK calls in native Python libraries such as `boto3` and `google-cloud-storage`, or in a separate Storefront service.

## Build

```bash
cd bindings/python
maturin develop
```

