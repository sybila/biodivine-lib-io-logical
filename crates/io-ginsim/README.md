# biodivine-lib-io-ginsim

Reading and writing models of [GINsim](https://ginsim.github.io), a tool for logical models of
regulatory networks. The crate supports `.zginml` archives and `.ginml` documents.

## Example

This example reads a model, replaces one update function, and writes the result as an archive.

```rust
use biodivine_lib_io_ginsim::{ExpressionTerm, GinsimModel};

let file = r#"<gxl><graph class="regulatory" id="example" nodeorder="A B">
    <node id="A" maxvalue="2" input="true"/>
    <node id="B" maxvalue="1"><value val="1"><exp str="A"/></value></node>
    <edge id="A:B" from="A" to="B" minvalue="2" sign="positive"/>
</graph></gxl>"#;
let mut model = GinsimModel::read_bytes(file.as_bytes()).expect("valid").into_value();

let mut variable = model.find_variable("B").expect("it exists").clone();
variable.set_expression_terms([ExpressionTerm::new(1, ["!A"]).expect("valid")]);
model.set_variable(variable).expect("it exists");

let archive: Vec<u8> = model.write_bytes();
let again = GinsimModel::read_bytes(&archive).expect("valid").into_value();
assert_eq!(again, model);

// The edge from `A` to `B` needs level 2, so `!A` means that `A` has a lower level.
let function = again.update_function("B").expect("valid").expect("there is a function");
assert_eq!(function.terms()[0].to_string(), "1: !(A >= 2)");
```

## What the crate supports

- Variables with several levels, inputs, edges with signs and levels, annotations, positions, and
  initial states.
- Update functions given by expressions, by logical parameters, or by both. The crate can compute
  their meaning as conditions on the levels of variables.
- All other content of a file, such as colors, perturbations and simulation settings, is kept when
  a model is changed and written.
- A model that is written and read again is equal to the original one.

State transition graphs, which GINsim saves in the same format, are not supported. Conversions to
other formats will be a part of the crate `biodivine-lib-io-logical`.

The documentation of the crate describes the format, explains the meaning of update functions, and
lists the codes of all diagnostics.

## License

MIT. See the `LICENSE` file at the root of the repository.
