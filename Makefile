# Convenience entry points. Everything here is also runnable by hand.
.PHONY: help build test lint docs verify verify-py-sys corpus

help:
	@echo "make build      build all crates"
	@echo "make test       run the test suites"
	@echo "make lint       cargo fmt --check and cargo clippy (warnings denied)"
	@echo "make docs       build rustdoc with warnings denied"
	@echo "make verify     run every gate and print each command with its exit code"
	@echo "make corpus     check the conversions with the models in the directory CORPUS"
	@echo "make verify-py-sys"
	@echo "                run the gates of the Python wrapper crate only"
	@echo "The first four commands do not include the Python wrapper crate."

build:
	cargo build

test:
	cargo test

lint:
	cargo fmt --check
	cargo clippy --all-targets -- -D warnings

docs:
	env RUSTDOCFLAGS="-D warnings" cargo doc --no-deps

verify:
	scripts/verify.sh

verify-py-sys:
	cargo clippy -p biodivine-lib-io-logical-py-sys --all-targets -- -D warnings
	cargo test -p biodivine-lib-io-logical-py-sys
	cargo +1.95.0 check -p biodivine-lib-io-logical-py-sys --all-targets
	env RUSTDOCFLAGS="-D warnings" cargo doc -p biodivine-lib-io-logical-py-sys --no-deps

corpus:
	cargo run --release -p corpus-tests -- "$(CORPUS)"
