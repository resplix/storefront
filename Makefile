.PHONY: help build test clean test-rs test-go fmt lint

help:
	@echo "Storefront - Polyglot Storage Abstraction"
	@echo ""
	@echo "Available targets:"
	@echo "  make build         - Build both Go and Rust"
	@echo "  make test          - Run all tests (Go + Rust)"
	@echo "  make test-go       - Run Go tests only"
	@echo "  make test-rs       - Run Rust tests only"
	@echo "  make fmt           - Format both Go and Rust"
	@echo "  make lint          - Lint both Go and Rust"
	@echo "  make clean         - Clean build artifacts"
	@echo "  make docs          - Generate documentation"

build: build-go build-rs

build-go:
	cd go && go build ./...

build-rs:
	cd rust && cargo build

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

docs:
	@echo "Generating Rust documentation..."
	cd rust && cargo doc --no-deps --open
	@echo "Documentation generated in rust/target/doc"

coverage-go:
	cd go && go test -cover ./...

coverage-rs:
	cd rust && cargo tarpaulin --out Html

.PHONY: help build test clean test-rs test-go fmt lint build-go build-rs test-go test-rs
