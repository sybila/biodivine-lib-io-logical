# Convenience entry points. Everything here is also runnable by hand; see scripts/verify.sh.
#
# The verification tiers and when to run them (the policy every contributor follows):
#
#   make verify           the fast tier, under ten minutes warm: formatting, Clippy over the whole
#                         feature matrix, the debug test suites (the corpus suites self-skip), the
#                         minimum-supported-Rust-version builds and rustdoc with warnings denied.
#                         Run it after every fix, before every commit.
#   make verify-corpus    the corpus tier: every corpus-gated suite with its REQUIRE flag set (a
#                         self-skipped acceptance test is not a passed test), the release-mode
#                         converter and corpus suites, and the conversion matrix in its default
#                         mode. Needs BIODIVINE_CORPUS. Run it when a goal completes.
#   make verify-matrix    the conversion matrix alone, in its default mode. Run it when a change
#                         touches the matrix or a converter and the matrix behaviour is what
#                         changed.
#   make verify-full      every gate of the original verification, with the conversion matrix in
#                         its full mode (every one of the 56 pairs of every model). About three
#                         hours with the corpus. Only at the completion of a major goal and in
#                         the final check.
#
# The gates run sequentially under a lock: never start a second verification while one runs, and
# never run this repository's verification and the BMA library's in parallel (shared cargo
# targets and reference trees).
.PHONY: help build test lint docs verify verify-corpus verify-matrix verify-full

help:
	@echo "make build            build the Rust workspace"
	@echo "make test             run the Rust test suite"
	@echo "make lint             cargo fmt --check and cargo clippy (warnings denied)"
	@echo "make docs             build rustdoc with warnings denied"
	@echo "make verify           fast tier (<10 min warm): fmt, clippy (all feature combinations),"
	@echo "                      test suites (corpus-unset), MSRV, docs. Every fix."
	@echo "make verify-corpus    corpus tier: corpus-gated suites (REQUIRE flags set), release"
	@echo "                      converter/corpus suites, matrix (default mode). Goal completion."
	@echo "                      Needs BIODIVINE_CORPUS."
	@echo "make verify-matrix    the conversion matrix alone (default mode). Matrix changes."
	@echo "make verify-full      all 44 original gates, matrix in FULL mode (~3 h with the corpus)."
	@echo "                      Major-goal completion and the final check only."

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
	scripts/verify.sh verify

verify-corpus:
	scripts/verify.sh corpus

verify-matrix:
	scripts/verify.sh matrix

verify-full:
	scripts/verify.sh full