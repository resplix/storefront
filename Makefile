.PHONY: help build test clean test-rs test-go fmt lint build-go build-rs build-cabi build-python build-node build-bindings generate-headers
 
help:
	@echo "Storefront - Polyglot Storage Abstraction"
	@echo ""
	@echo "Available targets:"
	@echo "  make build          - Build both Go and Rust"
	@echo "  make build-bindings - Build Python, Node.js, and C ABI bindings"
	@echo "  make test           - Run all tests (Go + Rust)"
	@echo "  make generate-headers - Generate C headers via cbindgen"
	@echo "  make fmt            - Format both Go and Rust"
	@echo "  make lint           - Lint both Go and Rust"
	@echo "  make clean          - Clean build artifacts"
	@echo "  make docs           - Generate documentation"

build: build-go build-rs

build-go:
	cd go && go build ./...

build-rs:
	cd rust && cargo build

build-cabi:
	cd bindings/cabi && cargo build --release

build-python:
	cd bindings/python && maturin build --release

build-node:
	cd bindings/node && npm run build

build-bindings: build-cabi build-python build-node

# Cross-compilation examples (requires cargo-zigbuild)
build-cabi-linux:
	cd bindings/cabi && cargo zigbuild --release --target x86_64-unknown-linux-gnu

build-cabi-windows:
	cd bindings/cabi && cargo zigbuild --release --target x86_64-pc-windows-msvc

build-cabi-macos:
	cd bindings/cabi && cargo zigbuild --release --target aarch64-apple-darwin

generate-headers:
	cd bindings/cabi && cbindgen --config cbindgen.toml --crate storefront-cabi --output storefront.h

test: test-go test-rs

test-go:
	cd go && go test -v ./...

test-rs:
	cd rust && cargo test --lib

test-rs-examples:
	cd rust && cargo test --examples

test-integration:
	cd rust && cargo test --test '*'

fmt: fmt-go fmt-rs

fmt-go:
	cd go && go fmt ./...

fmt-rs:
	cd rust && cargo fmt

lint: lint-go lint-rs

lint-go:
	cd go && go vet ./...

lint-rs:
	cd rust && cargo clippy -- -D warnings

clean:
	cd go && go clean
	cd rust && cargo clean
	cd bindings/cabi && cargo clean
	cd bindings/python && cargo clean
	cd bindings/node && cargo clean

docs:
	@echo "Generating Rust documentation..."
	cd rust && cargo doc --no-deps --open
	@echo "Documentation generated in rust/target/doc"

coverage-go:
	cd go && go test -cover ./...

coverage-rs:
	cd rust && cargo tarpaulin --out Html
