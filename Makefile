# Convenience entry points. Everything here is also runnable by hand.
.PHONY: help build test lint docs verify corpus

help:
	@echo "make build      build all crates"
	@echo "make test       run the test suites"
	@echo "make lint       cargo fmt --check and cargo clippy (warnings denied)"
	@echo "make docs       build rustdoc with warnings denied"
	@echo "make verify     run every gate and print each command with its exit code"
	@echo "make corpus     check the conversions with the models in the directory CORPUS"

build:
	cargo build --workspace

test:
	cargo test --workspace

lint:
	cargo fmt --check
	cargo clippy --workspace --all-targets -- -D warnings

docs:
	env RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps

verify:
	scripts/verify.sh

corpus:
	cargo run --release -p corpus-tests -- "$(CORPUS)"
