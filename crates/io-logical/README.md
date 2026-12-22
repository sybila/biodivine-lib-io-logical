# biodivine-lib-io-logical

A common model of Boolean and multi-valued networks, independent of file formats.

## Example

This example creates a model in which `b` is active when the input `a` is not, and checks it.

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

assert!(model.is_input(&a));
assert_eq!(model.validate(), Ok(vec![]));
```

## What the crate supports

- Variables with any number of levels, update functions, regulations and annotations.
- Models that are not complete: inputs, variables without an update function, and uninterpreted
  functions.
- Validation of models, including update functions with terms that are in conflict or never used.
- The conversion of multi-valued models to Boolean ones.

Conversions between this model and the file formats will be added to this crate. The formats
themselves are supported by separate crates, such as `biodivine-lib-io-bnet`.

## License

MIT. See the `LICENSE` file at the root of the repository.
