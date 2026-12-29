use super::{at_least, function_name, model, name};
use crate::{
    Essentiality, FunctionSymbol, Level, LevelExpression, LogicalModel, Regulation, UpdateFunction,
};

fn regulate(model: &mut LogicalModel, source: &str, target: &str) {
    let regulation = Regulation::new(name(source), name(target));
    model.add_regulation(regulation).unwrap();
}

#[test]
fn arguments_are_the_levels_of_the_regulators() {
    let mut model = model(&[("a", 1, None), ("b", 3, None), ("x", 2, None)]);
    for source in ["b", "x", "a"] {
        regulate(&mut model, source, "x");
    }
    model.turn_unknown_functions_into_symbols();
    let symbol = FunctionSymbol::new(function_name("f_x"), [3, 2, 1], 2).unwrap();
    assert_eq!(model.functions()[2], symbol);
    let arguments = ["b", "x", "a"].map(|it| name(it).into());
    let call = LevelExpression::call(function_name("f_x"), arguments);
    let expected = UpdateFunction::from_expression(call, 2).unwrap();
    assert_eq!(model.variables()[2].update_function(), Some(&expected));
    assert!(model.validate().unwrap().is_empty());
}

#[test]
fn only_unknown_functions_are_replaced() {
    let known = UpdateFunction::boolean(at_least("a", 1));
    let mut model = model(&[
        ("a", 1, None),
        ("f_x", 1, Some(known)),
        ("x", 2, None),
        ("y", 1, None),
    ]);
    regulate(&mut model, "a", "f_x");
    regulate(&mut model, "a", "x");
    let regulation = Regulation::new(name("a"), name("y"));
    let regulation = regulation.with_essentiality(Essentiality::Inessential);
    model.add_regulation(regulation).unwrap();
    let original = model.clone();

    model.turn_unknown_functions_into_symbols();
    // The name `f_x` is a variable, and `y` has no essential regulators.
    let two = Level::new(2);
    let symbols = [
        FunctionSymbol::boolean(function_name("f_a"), 0),
        FunctionSymbol::new(function_name("f_x_2"), [Level::ONE], two).unwrap(),
        FunctionSymbol::boolean(function_name("f_y"), 0),
    ];
    assert_eq!(model.functions(), symbols);
    let call = LevelExpression::call(function_name("f_x_2"), [name("a").into()]);
    let expected = UpdateFunction::from_expression(call, two).unwrap();
    assert_eq!(model.variables()[2].update_function(), Some(&expected));
    assert_eq!(model.regulations(), original.regulations());
    assert!(
        !model
            .find_variable(&name("x"))
            .unwrap()
            .is_fully_specified()
    );

    let unchanged = model.clone();
    model.turn_unknown_functions_into_symbols();
    assert_eq!(model, unchanged);
}

#[test]
fn unknown_constants_become_functions_without_arguments() {
    let mut model = model(&[("x", 2, None)]);
    let mut input = model.clone();
    model.turn_unknown_functions_into_symbols();
    let symbol = FunctionSymbol::new(function_name("f_x"), Vec::<Level>::new(), 2).unwrap();
    assert_eq!(model.functions(), [symbol]);

    input.turn_unknown_constants_into_inputs();
    let original = input.clone();
    input.turn_unknown_functions_into_symbols();
    assert_eq!(input, original);
}
