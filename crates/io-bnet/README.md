# biodivine-lib-io-bnet

Reading and writing Boolean networks in the `.bnet` format, which was introduced by the R package
[BoolNet](https://cran.r-project.org/package=BoolNet) and is used by many other tools.

## Example

This example reads a model, replaces one update function, and writes the result.

```rust
use biodivine_lib_io_bnet::{BnetModel, VariableName, dialect};
use biodivine_lib_io_core::parse_expression;

let file = "targets, factors\n# An input.\nA, A\nB, A & !C\nC, B\n";
let mut model = BnetModel::parse(file).expect("valid").into_value();

let target = VariableName::new("B").expect("valid");
let function = parse_expression(dialect(), "A | C").expect("valid").into_value();
model.set_rule(target, function, None).expect("valid");

assert_eq!(model.to_string(), "targets, factors\n# An input.\nA, A\nB, A | C\nC, B\n");
```

## What the crate supports

- The whole format, including the functions `all`, `any`, `maj`, `sumgt` and `sumlt`, constants,
  comments, and probabilistic networks.
- All problems of a file are reported together, each with a line and a column.
- A model that is written and read again is equal to the original one.

The extended format of BoolNet with temporal operators is not supported. Conversions to other
formats will be a part of the crate `biodivine-lib-io-logical`.

The documentation of the crate describes the format and lists the codes of all diagnostics.

## License

MIT. See the `LICENSE` file at the root of the repository.
