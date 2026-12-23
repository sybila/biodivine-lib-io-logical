# biodivine-lib-io-logical

A common model of Boolean and multi-valued networks, with conversions to and from file formats.

## Examples

This example converts a `.bnet` file to the BooleanNet format.

```rust
use biodivine_lib_io_bnet::BnetModel;
use biodivine_lib_io_logical::{ConversionOptions, bnet, booleannet};

let file: BnetModel = "targets, factors\na, !b\nb, !a\n".parse().expect("valid");
let model = bnet::to_logical(&file).expect("the model is not probabilistic");
let options = ConversionOptions::default();
let result = booleannet::from_logical(model.value(), &options).expect("the model is Boolean");
assert_eq!(result.value().to_string(), "a* = not b\nb* = not a\n");
```

This example creates a model in which `b` is active when `a` is not, and checks it. The
update function of `a` is not known.

```rust
use biodivine_lib_io_logical::{
    ComparisonOperator, Condition, Level, LogicalModel, UpdateFunction, Variable, VariableName,
};

let [a, b] = ["a", "b"].map(|name| VariableName::new(name).expect("not empty"));
let mut model = LogicalModel::new();
model.add_variable(Variable::new(a.clone())).expect("a new name");
model.add_variable(Variable::new(b.clone())).expect("a new name");

let inactive = Condition::comparison(a.clone(), ComparisonOperator::Less, Level::ONE);
let function = UpdateFunction::boolean(inactive);
model.set_update_function(&b, Some(function)).expect("the variable exists");

assert!(model.is_partially_specified(&a) && !model.is_partially_specified(&b));
assert_eq!(model.validate(), Ok(vec![]));
```

## What the crate supports

- Conversions to and from `.aeon`, `.bnet`, BooleanNet, MaBoSS, BMA, TabularQual, GINsim and
  SBML-qual. Every conversion has a report of what is different. By default, it fails when it would
  change the names or the behavior of the model.
- Variables with levels up to 100, update functions, regulations and annotations.
- Models that are not complete: variables without an update function, and uninterpreted functions.
- Validation of models, including update functions with terms that are in conflict or never used.
- The conversion of multi-valued models to Boolean ones.

The formats themselves are supported by separate crates, such as `biodivine-lib-io-bnet`.
SBML-qual and BMA are supported by `biodivine-lib-sbml` and `biodivine-lib-io-bma`.

## License

MIT. See the `LICENSE` file at the root of the repository.
