# Biodivine model I/O libraries

Rust libraries for reading, writing and converting the file formats used for Boolean and
multi-valued regulatory-network models: `.aeon`, `.bnet`, BooleanNet, TabularQual, GINsim, MaBoSS,
SBML-qual and BMA.

Every format has its own crate, which reads and writes that format faithfully — order, comments,
annotations, initial values and all the other content a file carries. The crate
`biodivine-lib-io-logical` converts between the formats through one common intermediate model, so
no information is lost silently and every conversion comes with a report of what was kept, changed
or dropped.

## Crates

The crates are added one at a time. Available now:

| crate | content |
| --- | --- |
| [`biodivine-lib-io-core`](crates/io-core) | shared building blocks: diagnostics, spans, annotations, expression parsing |
| [`biodivine-lib-io-bnet`](crates/io-bnet) | the `.bnet` format |
| [`biodivine-lib-io-aeon`](crates/io-aeon) | the `.aeon` format |
| [`biodivine-lib-io-booleannet`](crates/io-booleannet) | the BooleanNet format |
| [`biodivine-lib-io-maboss`](crates/io-maboss) | the MaBoSS format (`.bnd` and `.cfg`) |
| [`biodivine-lib-io-tabular-qual`](crates/io-tabular-qual) | the TabularQual format (CSV and XLSX) |
| [`biodivine-lib-io-ginsim`](crates/io-ginsim) | GINsim archives |
| [`biodivine-lib-io-logical`](crates/io-logical) | the common model and the conversions of all of these formats, SBML-qual and BMA |

The crate [`biodivine-lib-io-logical-py-sys`](biodivine-lib-io-logical-py-sys) has Python classes
for all these crates. It is not published on crates.io; the repository
[`biodivine-py`](https://github.com/sybila/biodivine-py) uses it for its Python package.

SBML-qual and BMA have their own libraries,
[`biodivine-lib-sbml`](https://github.com/sybila/biodivine-lib-sbml) and
[`biodivine-lib-io-bma`](https://github.com/sybila/biodivine-lib-io-bma).

## Building

The workspace builds with Rust 1.95 or newer (edition 2024). `make verify` runs all checks, and
`make help` lists the other commands. `make corpus` checks the conversions with a
[collection of published models](corpus-tests), which is not a part of this repository.

## Documentation

- [`docs/api-guidelines.md`](docs/api-guidelines.md) — the API rules every crate follows.
- [`docs/design.md`](docs/design.md) — the structural decisions and their reasons.

## License

MIT. See [LICENSE](LICENSE).
