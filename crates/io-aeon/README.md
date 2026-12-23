# biodivine-lib-io-aeon

Reading and writing Boolean networks in the `.aeon` format, which was introduced by the tool
[AEON](https://biodivine.fi.muni.cz/aeon/). A network in this format can be partially unknown: it
has regulations between variables, and update functions that can contain uninterpreted functions.

## Example

This example reads a model, replaces one update function, and writes the result.

```rust
use biodivine_lib_io_aeon::{AeonModel, VariableName, dialect};
use biodivine_lib_io_core::parse_expression;

let file = "# A toggle.\na -| b\nb -| a\n$a: !b\n$b: !a\n";
let mut model = AeonModel::parse(file).expect("valid").into_value();

let target = VariableName::new("a").expect("valid");
let function = parse_expression(dialect(), "f(b)").expect("valid").into_value();
model.set_update_function(target, function).expect("valid");

assert_eq!(model.to_string(), "# A toggle.\na -| b\nb -| a\n$a: f(b)\n$b: !a\n");
```

## What the crate supports

- The whole format: regulations with a sign and observability, update functions with uninterpreted
  functions, comments, and `#!` annotations.
- All problems of a file are reported together, each with a line and a column.
- A model that is written and read again is equal to the original one.

The format has no multi-valued variables. Conversions to other formats will be a part of the crate
`biodivine-lib-io-logical`.

The documentation of the crate describes the format and lists the codes of all diagnostics.

## License

MIT. See the `LICENSE` file at the root of the repository.
