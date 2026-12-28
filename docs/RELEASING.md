# Releasing Storefront

Storefront is a polyglot monorepo. To ensure that different language bindings can have independent life cycles, we use a **Prefix-based Tagging Strategy**.

## Tagging Strategy

Every release should be tagged with the component name and the version. This allows users of a specific binding (e.g., Node.js) to track updates without being affected by changes in other bindings (e.g., Python).

| Component | Tag Pattern | Example Tag |
|-----------|-------------|-------------|
| Rust core crate (`storefront-core`) | `core-vX.Y.Z` | `core-v0.1.1` |
| Rust client crate (`storefront-rs`) | `rust-vX.Y.Z` | `rust-v1.0.1` |
| C ABI (native assets) | `cabi-vX.Y.Z` | `cabi-v1.0.0` |
| Python | `python-vX.Y.Z` | `python-v0.1.0` |
| Node.js | `node-vX.Y.Z` | `node-v1.0.0` |
| Go module (`storefront/go`) | `go/vX.Y.Z` | `go/v1.0.0` |
| Dart | `dart-vX.Y.Z` | `dart-v0.5.0` |

### Creating a New Release

To release a version, follow these steps:

1.  **Update Version**: Update the version in the corresponding manifest (e.g., `Cargo.toml`, `package.json`, `pubspec.yaml`).
2.  **Commit**: Commit the version change with a clear message: `release(dart): v0.5.0`.
3.  **Tag**: Create a component tag using the table above. Go module tags use the required subdirectory form `go/vX.Y.Z`.
4.  **Push**: Push the tag to GitHub.

## GitHub Releases

Each component tag creates a GitHub release. pkg.go.dev indexes Go versions from tags automatically; Cargo, npm, PyPI, and pub.dev require their corresponding registry credentials and package ownership setup.

The original crates.io releases `storefront-core 0.1.0` and `storefront-rs 1.0.0` were published before package README, author, homepage, and documentation metadata was added. Registry versions cannot be overwritten, so those details are included in the patch releases `storefront-core 0.1.1` and `storefront-rs 1.0.1`.

## CI/CD Workflows

`.github/workflows/publish.yml` publishes the selected component when its tag is pushed. It also supports manually publishing existing Cargo, Go, Node, Python, and C ABI tags from GitHub Actions, which is useful when tag events were pushed before the workflow was active. Publish `core-v0.1.1` before `rust-v1.0.1`, since the client crate depends on the core crate. Configure `CARGO_REGISTRY_TOKEN` and npm/PyPI trusted publishing for this repository before release.

For pub.dev, the first version of `storefront_dart` must be published manually with `dart pub publish` from an authenticated maintainer account. After that first version exists, enable pub.dev automated publishing for `resplix/storefront` with the tag pattern `dart-v{{version}}`. pub.dev accepts automated publishes only from a matching Git tag push, so `workflow_dispatch` cannot publish the existing `dart-v0.5.0` tag.

## Packaging Dart v0.5 (Preview)

Since Dart v0.5 is a preview, the native binaries (`storefront_cabi.dll`, etc.) must be manually placed in the search path or provided to the `StorefrontClient` constructor.

In future Flutter releases (v1.0), the binaries will be bundled within the `android/libs` and `ios/Frameworks` directories of the Flutter plugin.
