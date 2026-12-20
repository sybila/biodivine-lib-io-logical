# biodivine-lib-io-logical

The common intermediate model of the Biodivine model I/O libraries: one semantic model —
`LogicalModel` — that every supported model file format converts through, so that *n* formats
need *n* converters to and from it rather than *n*² converters between each other.

A conversion produces a `Conversion<T>`: the converted value and a report of everything that
was dropped or rewritten, each entry carrying a stable kebab-case code, the affected variable
and a message. A conversion that would change the *dynamics* of the model is an error instead —
unless the options ask for it.

```rust
use biodivine_lib_io_aeon::AeonModel;
use biodivine_lib_io_logical::{aeon, bnet, ConversionOptions};

let model = AeonModel::parse("a -> b\n$b: a\n")
    .expect("parses")
    .into_value();
let logical = aeon::to_logical(&model).expect("converts").into_value();
// The same model as a Boolean network:
let written = bnet::from_logical(&logical, &ConversionOptions::default())
    .expect("converts")
    .into_value();
assert!(written.to_string().contains("b, a"));
```

## The formats

One Cargo feature per format: `aeon`, `bnet`, `booleannet` (on by default) and `tabular-qual`,
`xlsx`, `ginsim`, `maboss`, `sbml`, `bma` (off by default). Each format has one public module
with the pair `to_logical(&Model) -> Result<Conversion<LogicalModel>, ConversionError>` and
`from_logical(&LogicalModel, &Options) -> Result<Conversion<Model>, ConversionError>`, except
BMA, whose import additionally has `to_logical_with` with a raisable function-table limit.

| format | crate | what it is |
|---|---|---|
| `.aeon` | `biodivine-lib-io-aeon` | a Boolean-network text format: regulations and update functions, with comments and `#!` annotations |
| `.bnet` | `biodivine-lib-io-bnet` | the truth-table format of the R package BoolNet |
| BooleanNet | `biodivine-lib-io-booleannet` | the rule format of the Python package *BooleanNet*, with ranks and initial values |
| TabularQual | `biodivine-lib-io-tabular-qual` | the spreadsheet format of TabularQual (CSV directory or XLSX workbook) |
| GINsim | `biodivine-lib-io-ginsim` | the `.zginml` archive of GINsim, with its graph, both rule encodings, layout and initial states |
| MaBoSS | `biodivine-lib-io-maboss` | the `.bnd` network of MaBoSS with its `.cfg` run configuration; the rates define the dynamics |
| SBML-qual | `biodivine-lib-sbml` | the qualitative (multi-valued) SBML level 2 model, read and written through that library |
| BMA | `biodivine-lib-io-bma` | the JSON and XML formats of the BMA tools, with function tables |

## The formats at a glance

The eight formats, and what each of them holds. "—" marks something the format cannot express;
the conversion that meets it reports or refuses it, as the module of the format documents.

| | `.aeon` | `.bnet` | BooleanNet | TabularQual | GINsim | MaBoSS | SBML-qual | BMA |
|---|---|---|---|---|---|---|---|---|
| multi-valued variables | — | — | — | yes (`MaxLevel`) | yes (`maxvalue`) | — | yes (`maxLevel`) | yes (ranges) |
| update function | one expression per variable | one expression per target | one rule per variable, with a rank | rows per target, by level, read in descending order | expression rules and/or parameter entries, merged level by level | the rates define the dynamics; `logic` is an alternative | transitions with a level and a rule, in document order | indicator formulas, one per variable |
| overlapping terms | n/a | n/a | n/a | made disjoint on export | n/a | n/a | made disjoint on export | n/a |
| initial states | — | — | yes (`True`/`False`/`Random`) | yes (`InitialLevel`) | yes (`initialState`) | yes (`.cfg` `istate`, groups) | yes (`initialLevel`) | — |
| regulations | yes (sign, observable mark) | — | — | yes (Interactions sheet) | yes (edges, per-level effects) | — | yes (transition inputs, sign) | yes (relationships) |
| annotations | `#!` path/value lines | — | — | Model sheet, species and interaction qualifiers | links and comments | — | RDF qualifiers, creators, dates | — | metadata (free key/value) |
| layout | — | — | — | — | yes (both representations) | — | — | yes (positions) |
| rates | — | — | — | — | — | yes | — | — |
| comments | `#` lines | `#` lines | `#` lines | unknown content, kept | — | `//`, `/* */`, `#` | — | — |
| constants | `true`, `false`, `0`, `1` | `0`, `1` | outside the grammar (warning) | constant levels | — | — | constant species | any formula, e.g. `1` |
| inputs | no function | identity `x, x` | `x* = x` | species with no rows | `input` flag | node with no attributes | species with a `thresholdLevel` | identity formula |

The Boolean formats (`.aeon`, `.bnet`, BooleanNet, MaBoSS) hold Boolean models only: a
multi-valued model reaches them through the multi-valued-to-Boolean encoding under
`Dynamics::Allow`, which moves the model one level at a time. MaBoSS never applies the encoding:
a multi-valued model is the error `multi-level-variable` under every option.

## What this crate does not do

- It does not simulate or analyse the models; it reads, writes and converts them.
- It does not hold the history of a model: a conversion drops what the target cannot express and
  says so in its report.
- Multi-valued variables in `.aeon`: the `.aeon` format this workspace reads is the Boolean one;
  nothing outside the `.aeon` crate and its converter may assume that an `.aeon` model is
  Boolean, and none does.

## Verification

Verification runs in four tiers (`make verify`, `make verify-corpus`, `make verify-matrix`,
`make verify-full`; the repository's `AGENTS.md` and `scripts/verify.sh` hold the policy and the
per-gate elapsed times). The fast tier (`make verify`) runs formatting, clippy over the whole
feature matrix, the test suites in debug (the corpus suites self-skip with a printed message
when `BIODIVINE_CORPUS` is unset), a real build on the minimum supported Rust version (1.95.0),
and rustdoc with warnings denied. The corpus tier (`make verify-corpus`) runs every corpus-gated
suite with its `*_REQUIRE` flag set, the release-mode converter and corpus suites, and the
conversion matrix in its default mode. The conversion matrix test (`tests/conversion_matrix.rs`,
one test per cohort) walks every ordered pair of the eight formats over stratified cohorts of
real models; run it in release with the corpus and the MaBoSS reference tree present:

```text
BIODIVINE_CORPUS=/path/to/corpus CONVERSION_MATRIX_REQUIRE=1 \
cargo test -p biodivine-lib-io-logical --all-features --release \
    --test conversion_matrix -- --nocapture
```

Add `CONVERSION_MATRIX_FULL=1` for the full mode (every pair of every model, both rounds); the
default mode runs every first-round conversion and comparison, the second round on a
deterministic sample of the pairs, and leaves out the models the measured work time excludes
(both lists are asserted in both directions by the test).

## Licence

MIT. See `LICENCE`.