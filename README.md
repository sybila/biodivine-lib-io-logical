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

| crate | format |
| --- | --- |
| [`biodivine-lib-io-core`](crates/io-core) | shared building blocks: diagnostics, spans, expression parsing |
| [`biodivine-lib-io-aeon`](crates/io-aeon) | `.aeon` |
| [`biodivine-lib-io-bnet`](crates/io-bnet) | `.bnet` truth tables |
| [`biodivine-lib-io-booleannet`](crates/io-booleannet) | BooleanNet |
| [`biodivine-lib-io-tabular-qual`](crates/io-tabular-qual) | TabularQual (CSV and XLSX) |
| [`biodivine-lib-io-ginsim`](crates/io-ginsim) | GINsim archives |
| [`biodivine-lib-io-maboss`](crates/io-maboss) | MaBoSS (`.bnd` + `.cfg`) |
| [`biodivine-lib-io-logical`](crates/io-logical) | the intermediate model and all conversions |

## Status

**All crates are placeholders.** They compile and document their format, but no format logic is
implemented yet; the crates are filled in one format at a time.

## Building

The workspace builds with Rust 1.95 or newer (edition 2024):

```sh
make verify    # every gate: fmt, clippy (warnings denied), tests, minimum-Rust build, docs
```

## Documentation

- [`docs/api-guidelines.md`](docs/api-guidelines.md) — the API rules every crate follows.
- [`docs/design.md`](docs/design.md) — the structural decisions and their reasons.

## License

MIT. See [LICENSE](LICENSE).
