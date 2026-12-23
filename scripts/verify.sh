#!/usr/bin/env bash
#
# Runs every verification gate of this repository and prints each command with its exit code.
#
#     scripts/verify.sh          # from the repository root, or anywhere
#     make verify                # same thing
#
# Scope notes:
#   * clippy runs with `-D warnings`, so the gate fails on a warning, not just on an error.
#   * the minimum-Rust-version gate is a real build with the oldest toolchain the crate declares
#     (`rust-version` in Cargo.toml), not a version-string check; it covers the tests too.
#   * rustdoc runs with warnings denied, so a broken link fails the gate.
set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

MSRV="1.95.0"

failures=0
run() {
    printf '\n$ %s\n' "$*"
    "$@"
    local status=$?
    printf -- '-> exit %s\n' "$status"
    if [ "$status" -ne 0 ]; then
        failures=$((failures + 1))
        printf '!!! FAILED: %s\n' "$*"
    fi
    return 0
}

printf '=== environment\n'
rustc --version
cargo --version
if rustc "+$MSRV" --version >/dev/null 2>&1; then
    rustc "+$MSRV" --version
else
    printf 'toolchain %s is not installed\n' "$MSRV"
fi

# --- format and lint --------------------------------------------------------------------------
run cargo fmt --check
run cargo clippy --workspace --all-features --all-targets -- -D warnings

# --- tests -------------------------------------------------------------------------------------
run cargo test --workspace --all-features

# The other gates use all features, so this checks that the features are really optional.
run cargo check --workspace

# --- minimum supported Rust version -------------------------------------------------------------
run cargo "+$MSRV" check --workspace --all-features --all-targets
run cargo "+$MSRV" test --workspace --all-features --no-run

# --- documentation ------------------------------------------------------------------------------
run env RUSTDOCFLAGS="-D warnings" cargo doc --workspace --all-features --no-deps

printf '\n=== summary\n'
if [ "$failures" -eq 0 ]; then
    printf 'all gates passed\n'
    exit 0
else
    printf '%d gate(s) FAILED\n' "$failures"
    exit 1
fi
