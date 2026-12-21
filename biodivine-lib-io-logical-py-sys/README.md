# biodivine-lib-io-logical-py-sys

The `_sys` layer of the Biodivine model I/O bindings: a thin [PyO3](https://pyo3.rs) mirror of
[`biodivine-lib-io-logical`](https://github.com/sybila/biodivine-lib-io-logical) and of the format
crates it converts through — one Python class or function per Rust item, delegating without adding
behaviour.

The crate is `publish = false`. It is not a Python extension on its own: it is a library of
`#[pyclass]` types that the aggregate extension of the
[`biodivine-py`](https://github.com/sybila/biodivine-py) repository (`biodivine-sys`) links into a
single native module and fills by calling `register`. Python users install `biodivine` and reach
these classes through `biodivine_sys.io_logical`; the pure-Python package adds the Pythonic API on
top (`biodivine.io_logical`).

## What is mirrored

One class per format model — `AeonModel`, `BnetModel`, `BooleannetModel`, `TabularQualModel`,
`GinsimModel`, `MaBoSSModel`, `BmaModel` — with the reading and writing entry points of each Rust
crate (`parse`, `read_bytes`, `read_parts`, `read_path`, `write_parts`, `write_path`, …; binary
and multi-file formats have the `read_*`/`write_*` shapes their Rust API has). The common
intermediate model (`LogicalModel` and its variables, update functions, conditions, regulations,
annotations), the conversion results (`Conversion` with its `ConversionReport`, the options and
their three closed enums), the diagnostics (`ParseError` with every diagnostic's `code`, `message`,
`line` and `column`), `ModelFormat` detection and the two converter functions per format
(`aeon_to_logical`, `aeon_from_logical`, …) are mirrored too.

Three shapes differ from the Rust API, and each is documented where it appears:

* a *newtype over a string or an integer* (`VariableName`, `Level`, `Position`) is a Python `str`
  or `int`, validated where the Rust constructor validates it;
* an *expression tree* (the shared expression layer) is a Python `str`: a getter prints the tree
  with the format's own printer, a setter parses the text with the format crate's own dialect;
* a *nested structure* the deep editing API of a format crate builds (the sheet rows of
  TabularQual, the graph construction of GINsim, …) is not mirrored item for item: the model class
  exposes the structure through inspection accessors, and the file format itself — the complete
  text or bytes — is always available through reading and writing, so nothing is unreachable.

## One SBML class, shared

The SBML converter takes and returns the `Sbml` class of
[`biodivine-lib-sbml-py-sys`](https://github.com/sybila/biodivine-lib-sbml): a document built or
read by the SBML wrapper is accepted here unchanged, and a converted document is one the SBML
wrapper reads, validates and writes. The crate depends on the SBML wrapper by path during the run
(marked `# release: switch to a version`), and the workspace `[patch]` resolves the XML DOM
wrapper's git dependency to the local checkout, so exactly one copy of each library backs the
whole graph.

## The GIL

Every entry point that parses, reads, writes or converts a model releases the GIL around the Rust
call (`Python::detach`). Everything else — accessors, editing, report inspection — holds the GIL:
it is a bounded read or write of already parsed data. `tests/gil.rs` is the behavioural proof: a
thread parses a model large enough that a debug build needs seconds, while another thread runs
Python; if the parse held the GIL, the second thread would not get the interpreter.

## Features

One feature per format, mirroring the features of `biodivine-lib-io-logical` one for one: a format
wrapper exists exactly when its converter exists. `default` is `aeon`, `bnet` and `booleannet`;
`tabular-qual`, `xlsx`, `ginsim`, `maboss`, `sbml` and `bma` are opt-in.

## Errors

| Rust | Python | carries |
| --- | --- | --- |
| `ParseError` (the shared parse error) | `ParseError` | `diagnostics`: `code`, `message`, `line`, `column`, `severity` |
| `ConversionError` | `ConversionError` | `entries`: `code`, `variable`, `message` |
| every other typed error | `FormatError` | the Rust error's message |

All four derive from `IoLogicalError`, which derives from `Exception`.