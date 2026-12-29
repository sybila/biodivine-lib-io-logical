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

- `make verify` runs every gate: format check, Clippy with warnings denied, the test suites, a real
  build with the minimum supported Rust version (1.95), and rustdoc with warnings denied. It must
  pass before a change is committed.
- `make build`, `make test`, `make lint`, `make docs` run single gates for the crates in `crates/`.
- `make verify-py-sys` runs the gates of the Python wrapper crate. Cargo commands without `-p` or
  `--workspace` do not build it. After a change of a public Rust API, change the wrapper too.

## Rules

- Work on a branch, never directly on `main`. Commit small, self-contained steps. Never push.
- The dependency directions in `docs/design.md` (section 2) are binding: a format crate depends on
  `biodivine-lib-io-core` and on nothing else from this project, except that `io-ginsim` uses
  `biodivine-lib-xml-dom`. Nothing depends on `biodivine-lib-io-logical` from a format crate.
- Dependencies on the libraries in other Biodivine repositories use released versions. Dependencies
  between the crates of this repository have both a path and a version, so they can be published.
- "And" and "or" take any number of operands in every expression type; all other operators take one
  or two. The depth of an expression is limited when it is parsed, so code that works with
  expressions uses ordinary recursion (section 7 of `docs/design.md`).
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
| `crates/io-core` | diagnostics, spans, annotations, expression parsing shared by the format crates |
| `crates/io-bnet` | the `.bnet` format |
| `crates/io-aeon` | the `.aeon` format |
| `crates/io-booleannet` | the BooleanNet format |
| `crates/io-maboss` | the MaBoSS format (`.bnd` and `.cfg`) |
| `crates/io-tabular-qual` | the TabularQual format (CSV and XLSX) |
| `crates/io-ginsim` | GINsim archives |
| `crates/io-logical` | the common model of all formats, and the conversions to and from it |
| `biodivine-lib-io-logical-py-sys` | the Python classes for all crates; its README explains the structure |
| `corpus-tests` | a program that checks the conversions with published models; not published |
| `docs/` | API guidelines, design decisions |
| `scripts/verify.sh` | the verification gates |

The repository is filled one crate at a time; section 1 of `docs/design.md` lists all planned crates.
A new library crate goes to `crates/`, and is added to this table and to the one in `README.md`.
