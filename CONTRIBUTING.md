# Contributing to Storefront

Thank you for your interest in contributing to Storefront! We welcome contributions from the community.

## Code of Conduct

Be respectful, inclusive, and professional in all interactions.

## Getting Started

1. Fork the repository
2. Clone locally: `git clone https://github.com/yourusername/storefront.git`
3. Create a feature branch: `git checkout -b feature/my-feature`
4. Make your changes
5. Commit with clear messages: `git commit -am 'Add feature: X'`
6. Push to your fork: `git push origin feature/my-feature`
7. Open a Pull Request

## Development Workflow

### Before Starting

```bash
# Install dependencies
cd go && go mod download
cd ../rust && cargo build
```

### Making Changes

**Critical: Path Behavior Must Be Identical**

If you modify path generation, ensure both Go and Rust produce identical paths for the same inputs.

### Testing

```bash
# Run all tests
make test

# Run specific tests
make test-go      # Go tests
make test-rs      # Rust tests
make test-integration # Rust integration tests
```

### Code Quality

```bash
# Format code
make fmt

# Run linters
make lint

# Fix clippy warnings (Rust)
cd rust && cargo clippy --fix
```

### Commit Messages

Use clear, descriptive messages:

```
feat: add support for presigned PUT URLs
fix: correct path generation for temporary category
docs: update path schema documentation
test: add tests for multi-tenant isolation
```

## PR Guidelines

- Keep PRs focused on a single concern
- Include tests for new functionality
- Update documentation if needed
- Ensure both Go and Rust implementations align
- Reference any related issues: `Closes #123`

## Reporting Issues

When reporting bugs, include:

- Minimal reproduction steps
- Expected vs actual behavior
- Your Go/Rust versions
- Relevant configuration

## Feature Requests

Describe:

- The use case
- Proposed API (if applicable)
- How it fits the dual-language design

## License

By contributing, you agree that your contributions will be licensed under the Apache 2.0 license.
