# biodivine-lib-io-logical-py-sys

Python classes for the libraries in this repository, made with [PyO3](https://pyo3.rs). The crate
is a thin layer: each class holds one value of a Rust type. Its function `register(module)` adds
all classes and functions to a Python module. The repository
[`biodivine-py`](https://github.com/sybila/biodivine-py) calls it to create the module
`biodivine_sys.io_logical`, and has a more convenient Python package on top of it.

## Example

This Python example reads a `.bnet` file, converts it to the BooleanNet format, and prints what
the conversion could not keep.

```python
file = io_logical.BnetModel.parse("targets, factors\n# A toggle.\na, !b\nb, !a\n").value

conversion = io_logical.bnet_to_logical(file)
for entry in conversion.report:
    print(entry.code, entry.message)

print(io_logical.booleannet_from_logical(conversion.value).value)
```

## What is wrapped

| Rust crate | Python | file |
| --- | --- | --- |
| [`io-core`](../crates/io-core) | `Diagnostic`, `Severity`, `Parsed` | `src/diagnostics.rs` |
| [`io-aeon`](../crates/io-aeon) | `AeonModel` and its parts | `src/aeon.rs` |
| [`io-bnet`](../crates/io-bnet) | `BnetModel` and its parts | `src/bnet.rs` |
| [`io-booleannet`](../crates/io-booleannet) | `BooleannetModel` and its parts | `src/booleannet.rs` |
| [`io-maboss`](../crates/io-maboss) | `MaBoSSModel`, `BndModel`, `RunConfigModel` and their parts | `src/maboss/` |
| [`io-tabular-qual`](../crates/io-tabular-qual) | `TabularQualModel` and its parts, also for XLSX files | `src/tabular_qual.rs` |
| [`io-ginsim`](../crates/io-ginsim) | `GinsimModel` and its parts | `src/ginsim/` |
| [`io-logical`](../crates/io-logical) | `LogicalModel` and its parts | `src/logical/` |
| | `ModelFormat` | `src/model_format.rs` |
| | `ConversionOptions`, `Conversion`, `ReportEntry` | `src/conversion.rs` |

The functions that convert a format, such as `bnet_to_logical` and `bnet_from_logical`, are in the
file of the format. The functions for BMA and SBML are in `src/bma.rs` and `src/sbml.rs`. They
use the class `BmaModel` of the crate
[`biodivine-lib-io-bma-py-sys`](https://github.com/sybila/biodivine-lib-io-bma/tree/v0.2.0/biodivine-lib-io-bma-py-sys)
and the class `Sbml` of the crate
[`biodivine-lib-sbml-py-sys`](https://github.com/sybila/biodivine-lib-sbml/tree/v0.3.1/biodivine-lib-sbml-py-sys),
so a Python extension has to register these crates too.

The documentation of the crate (`src/lib.rs`) has the rules that hold for all classes. The most
important one is that objects are never shared: everything that a model returns is a copy.
`src/errors.rs` lists the exceptions and their data.

## Adding a conversion

1. Add the functions `<format>_to_logical` and `<format>_from_logical` to the file of the format.
   They only call `convert_from` and `convert_to` from `src/conversion.rs`; `src/bnet.rs` is an
   example.
2. Add both functions to `register` in the same file.
3. Add the format to the documentation in `src/lib.rs` and to the test `all_formats_with_one_file` in
   `tests/conversions.rs`.

A format whose model class is in another wrapper crate gets its own file, as `src/bma.rs`.

## Verifying

`make verify-py-sys` runs all checks of this crate, and `make verify` runs the checks of the whole
repository. The tests are Python scripts in `tests/`, which start a Python interpreter, so Python
3 with its shared library is necessary. Cargo commands without `-p` or `--workspace` do not build
this crate.

The crate is not published on crates.io.

## License

MIT. See the `LICENSE` file at the root of the repository.
