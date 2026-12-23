# biodivine-lib-io-maboss

Reading and writing the models of [MaBoSS](https://github.com/sysbio-curie/MaBoSS), a simulator of
Boolean networks where each change of a node has a rate. A model has a `.bnd` file with the network,
and `.cfg` files with the parameters and the settings of the simulation.

## Example

This example reads a network, adds an attribute to a node, and computes the Boolean function that
follows from the rates of the node.

```rust
use biodivine_lib_io_core::parse_expression;
use biodivine_lib_io_maboss::{Attribute, BndModel, RunConfigModel, dialect};

let file = "node A { logic = NOT B; rate_up = @logic ? $fast : 0; }\nB : A;";
let mut network = BndModel::parse(file).expect("valid").into_value();

let rate = parse_expression(dialect(), "B AND A ? 1 : 0").expect("valid").into_value();
let rate = Attribute::with_expression("rate_down", rate).expect("valid");
network.node_mut("A").expect("the node exists").set_attribute(rate);

let config = RunConfigModel::parse("$fast = 10;").expect("valid").into_value();
let parameters = config.parameter_values().expect("all values are known");
let nodes = network.derive_functions(&parameters).expect("all names are known");
assert_eq!(
    dialect().print_expression(nodes[0].function()),
    "!A & (!B ? 10 : 0) > 0 | A & !((B & A ? 1 : 0) > 0)"
);
```

## What the crate supports

- Networks with any attributes, the short form `A : B;`, and comments.
- Configurations with parameters, settings, attributes of nodes, schedules, and initial states of
  groups of nodes.
- Boolean functions that are computed from the rates, and a comparison with the attribute `logic`.
- All problems of a file are reported together, each with a line and a column.
- A model that is written and read again is equal to the original one.

Models with a population of cells (PopMaBoSS) are not supported. Conversions to other formats will be
a part of the crate `biodivine-lib-io-logical`.

The documentation of the crate describes the format and lists the codes of all diagnostics.

## License

MIT. See the `LICENSE` file at the root of the repository. The files in `tests/data` are a part of
MaBoSS and have another license, which is in the same folder.
