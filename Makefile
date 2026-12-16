# Convenience entry points. Everything here is also runnable by hand; see scripts/verify.sh.
.PHONY: help build test lint docs verify

help:
	@echo "make build            build the Rust workspace"
	@echo "make test             run the Rust test suite"
	@echo "make lint             cargo fmt --check and cargo clippy (warnings denied)"
	@echo "make docs             build rustdoc with warnings denied"
	@echo "make verify           run every gate and print each command with its exit code"

build:
	cargo build --workspace

test:
	cargo test --workspace

lint:
	cargo fmt --check
	cargo clippy --workspace --all-targets -- -D warnings

docs:
	env RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace

verify:
	scripts/verify.sh
