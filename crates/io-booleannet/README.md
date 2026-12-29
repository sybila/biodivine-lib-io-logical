# biodivine-lib-io-booleannet

Reading and writing Boolean networks in the text format of the Python package
[BooleanNet](https://github.com/ialbert/booleannet).

## Example

This example reads a model, replaces one update function, and writes the result.

```rust
use biodivine_lib_io_booleannet::{BooleannetModel, VariableName, dialect};
use biodivine_lib_io_core::parse_expression;

let file = "# The initial state.\nA = B = True\n1: A* = not B\n2: B* = A and B\n";
let mut model = BooleannetModel::parse(file).expect("valid").into_value();

let target = VariableName::new("B").expect("valid");
let function = parse_expression(dialect(), "A or B").expect("valid").into_value();
model.set_rule(target, function, Some(1)).expect("valid");

let expected = "# The initial state.\nA = B = True\n1: A* = not B\n1: B* = A or B\n";
assert_eq!(model.to_string(), expected);
```

## What the crate supports

- Update rules with and without a rank, initial values (also chains such as `A = B = True`, and
  the value `Random`), and comments. All of them keep the order of the file.
- The variants that other tools use, with a warning: `!`, `&` and `|` as operators, other letter cases
  such as `true`, and the numbers `0` and `1`.
- Names with `+` and `-`, such as `Ca2+c` and `IL-2`.
- All problems of a file are reported together, each with a line and a column.
- A model that is written and read again is equal to the original one.

The numeric parameters of the piecewise differential (PLDE) mode are not supported. Conversions to
other formats will be a part of the crate `biodivine-lib-io-logical`.

The documentation of the crate describes the format and lists the codes of all diagnostics.

## License

MIT. See the `LICENSE` file at the root of the repository.
