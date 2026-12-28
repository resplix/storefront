# storefront-py

Python bindings for Storefront, built with PyO3 and maturin. The package includes canonical path helpers and a synchronous `StorefrontClient` backed by the Rust client.

## Install

```bash
python -m pip install storefront-py
```

## Quick start

```python
from storefront_py import StorefrontClient, generate_path

path = generate_path("user-123", "uploads", "report.pdf")
client = StorefrontClient(
    provider="s3",
    bucket="my-bucket",
    credentials={"access_key": "...", "secret_key": "..."},
    region="us-east-1",
)
client.upload(path, b"hello")
data = client.download(path)
```

The client also exposes multipart upload, delete, existence checks, and presigned URLs. Review provider credential requirements and platform wheel availability in the [Storefront documentation](https://docs.resplix.com) before adopting it.

## Development build

```bash
cd bindings/python
python -m pip install maturin
maturin develop
```

Licensed under Apache-2.0. Maintained by Derrick Mwangi and Resplix, Inc. Source and issues: [resplix/storefront](https://github.com/resplix/storefront).

