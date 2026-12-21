# AGENTS.md

Guide for agents and contributors working in this repository.

## What this is

A Cargo workspace of Rust libraries for reading, writing and converting Boolean and multi-valued
regulatory-network model formats. [`docs/design.md`](docs/design.md) records the structural
decisions and their reasons; read it before changing the layout, the dependency directions or the
public API.

[`docs/api-guidelines.md`](docs/api-guidelines.md) holds the API rules every crate follows. **Read
it before writing or reviewing public code**, and follow it: it takes the place of a human API
review.

## Commands

Verification runs in four tiers (`scripts/verify.sh`, each gate printing its own elapsed time;
the gates run sequentially under a lock — never start a second verification while one runs, and
never run this repository's verification and the BMA library's in parallel):

- `make verify` — **the fast tier**, what every change runs (under ten minutes warm): formatting
  check, Clippy with warnings denied (default features, no default features and all features of
  `biodivine-lib-io-logical`), the test suites (debug for the default features, release for the
  default-off feature combinations, whose debug fixtures are measured slow; the corpus suites
  self-skip: the tier unsets `BIODIVINE_CORPUS` and the `*_REQUIRE` flags), a real build with the
  minimum supported Rust version (1.95), and rustdoc with warnings denied. It must pass before a
  change is committed.
- `make verify-corpus` — **the corpus tier**, what a goal completion runs (about an hour and a
  half with the corpus): every corpus-gated suite with its `*_REQUIRE` flag set — a self-skipped
  acceptance test is not a passed test — the release-mode converter and corpus suites, and the
  conversion matrix in its default mode. Needs `BIODIVINE_CORPUS`.
- `make verify-matrix` — the conversion matrix alone, in its default mode: what a change to the
  matrix (or to a converter, when the matrix behaviour is what changed) runs.
- `make verify-full` — **every gate of the original verification**, with the conversion matrix in
  its full mode (every one of the 56 pairs of every model, both rounds; about three hours with
  the corpus). Only at the completion of a major goal and in the final check.

`make build`, `make test`, `make lint`, `make docs` run single gates.

## Rules

- Work on a branch, never directly on `main`. Commit small, self-contained steps. Never push.
- The dependency directions in `docs/design.md` (section 2) are binding: a format crate depends on
  `biodivine-lib-io-core` and on nothing else from this project, except that `io-ginsim` uses
  `biodivine-lib-xml-dom`. Nothing depends on `biodivine-lib-io-logical` from a format crate.
- Path dependencies to sibling repositories are marked with the comment
  `# release: switch to a version`; the published manifests must use version dependencies.
- Every public item is documented (the `missing_docs` lint enforces it), diagnostic codes are
  stable and kebab-case, and the crate documentation lists them.
- A build must work offline: do not add a dependency without checking that it resolves without
  network access, or the verification gate fails.
- Iteration order is part of the contract: never iterate a hash container (the
  `iter_over_hash_type` lint enforces it), and keep integer conversions explicit (the `cast_*`
  lints do).

## Layout

| path | content |
| --- | --- |
| `crates/io-core` | diagnostics, spans, expression parsing shared by the format crates |
| `crates/io-aeon` | the `.aeon` format |
| `crates/io-bnet` | the `.bnet` truth-table format |
| `crates/io-booleannet` | the BooleanNet text format |
| `crates/io-tabular-qual` | the TabularQual format (feature `xlsx`) |
| `crates/io-ginsim` | the GINsim archive format (uses `biodivine-lib-xml-dom`) |
| `crates/io-maboss` | the MaBoSS format |
| `crates/io-logical` | the intermediate model and all conversions, one feature per format |
| `biodivine-lib-io-logical-py-sys` | the thin PyO3 layer: one Python class per Rust item |
| `docs/` | API guidelines, design decisions |
| `scripts/verify.sh` | the verification gates |
