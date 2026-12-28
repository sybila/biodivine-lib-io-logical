# biodivine-lib-io-logical

A common model of Boolean and multi-valued networks, independent of file formats.

## Example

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

- Variables with levels up to 100, update functions, regulations and annotations.
- Models that are not complete: variables without an update function, and uninterpreted functions.
- Validation of models, including update functions with terms that are in conflict or never used, and
  regulations that do not agree with the update function.
- The conversion of multi-valued models to Boolean ones.

Conversions between this model and the file formats will be added to this crate. The formats
themselves are supported by separate crates, such as `biodivine-lib-io-bnet`.

## License

MIT. See the `LICENSE` file at the root of the repository.
