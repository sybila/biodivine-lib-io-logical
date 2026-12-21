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

The crates are filled in one format at a time. Implemented: the shared foundation
(`io-core`: diagnostics, spans, the expression layer), the semantic model and the conversions
(`io-logical`: `.aeon`, `.bnet`, BooleanNet, SBML-qual, TabularQual, GINsim, MaBoSS and BMA —
including the RDF annotation mapping between the common model and SBML — and the
multi-valued-to-Boolean encoding), the format crates `.aeon` (`io-aeon`), `.bnet` (`io-bnet`),
BooleanNet (`io-booleannet`) and TabularQual (`io-tabular-qual`, CSV form and, under its `xlsx`
feature, the XLSX workbook form), the GINsim archive format (`io-ginsim`: reading and writing
`.zginml` archives and the semantics of their rules — the function tables from expression rules,
parameter entries and both), the MaBoSS format (`io-maboss`: the `.bnd` and `.cfg` files, and the
Boolean function of every node derived from its rates with the parameter values of a
configuration) and the BMA format (`biodivine-lib-io-bma`, converted through the `bma` feature of
`io-logical`: the function tables read within a limit the options can raise, and written back for
Boolean and multi-valued models alike). The Python layer (`biodivine-lib-io-logical-py-sys`) is
the thin PyO3 mirror of the whole library; the Pythonic package lives in the `biodivine-py`
repository.

## Building

The workspace builds with Rust 1.95 or newer (edition 2024):

```sh
make verify    # the fast tier: fmt, clippy (warnings denied), debug tests,
               # minimum-Rust build, docs. make verify-corpus adds the corpus-gated
               # suites and the conversion matrix; verify-matrix and verify-full
               # run the matrix alone and every gate (AGENTS.md holds the policy).
```

## Documentation

- [`docs/api-guidelines.md`](docs/api-guidelines.md) — the API rules every crate follows.
- [`docs/design.md`](docs/design.md) — the structural decisions and their reasons.

## License

MIT. See [LICENSE](LICENSE).
