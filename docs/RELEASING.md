# Releasing Storefront

Storefront is a polyglot monorepo. To ensure that different language bindings can have independent life cycles, we use a **Prefix-based Tagging Strategy**.

## Tagging Strategy

Every release should be tagged with the component name and the version. This allows users of a specific binding (e.g., Node.js) to track updates without being affected by changes in other bindings (e.g., Python).

| Component | Tag Pattern | Example Tag |
|-----------|-------------|-------------|
| Core Engine | `core@vX.Y.Z` | `core@v1.0.0` |
| C ABI (Native) | `cabi@vX.Y.Z` | `cabi@v1.0.0` |
| Python | `python@vX.Y.Z` | `python@v1.0.0` |
| Node.js | `node@vX.Y.Z` | `node@v1.0.0` |
| Go (Native) | `go@vX.Y.Z` | `go@v1.0.0` |
| Dart | `dart@vX.Y.Z` | `dart@v0.5.0` |

### Creating a New Release

To release a version, follow these steps:

1.  **Update Version**: Update the version in the corresponding manifest (e.g., `Cargo.toml`, `package.json`, `pubspec.yaml`).
2.  **Commit**: Commit the version change with a clear message: `release(dart): v0.5.0`.
3.  **Tag**: Create a git tag: `git tag dart@v0.5.0`.
4.  **Push**: Push the tag to GitHub: `git push origin dart@v0.5.0`.

## GitHub Releases

Each prefix-based tag will appear as a separate release in the GitHub UI. You can then attach specific assets (like `.so`, `.dll`, or `.whl` files) to that specific release.

## CI/CD Workflows

Our current workflows (`native-release.yml`) are configured to trigger on any tag. For v1.0, we recommend updating the triggers to be specific:
- `on: tags: ['dart@*']` -> Trigger Dart-specific packaging.
- `on: tags: ['node@*']` -> Trigger NPM publishing.

## Packaging Dart v0.5 (Preview)

Since Dart v0.5 is a preview, the native binaries (`storefront_cabi.dll`, etc.) must be manually placed in the search path or provided to the `StorefrontClient` constructor.

In future Flutter releases (v1.0), the binaries will be bundled within the `android/libs` and `ios/Frameworks` directories of the Flutter plugin.
