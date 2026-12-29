use super::{at_least, function_name, model, name};
use crate::{
    Condition, Essentiality, FunctionSymbol, Level, LevelExpression, LogicalModel, Regulation,
    UpdateFunction,
};

fn regulate(model: &mut LogicalModel, source: &str, target: &str, threshold: Option<u32>) {
    let mut regulation = Regulation::new(name(source), name(target));
    if let Some(threshold) = threshold {
        regulation = regulation.with_threshold(Level::new(threshold));
    }
    model.add_regulation(regulation).unwrap();
}

/// The symbol and the arguments for a variable `y` that is regulated by `x` with these thresholds.
fn arguments(max_level: u32, thresholds: &[Option<u32>]) -> (Vec<Level>, Vec<LevelExpression>) {
    let mut model = model(&[("x", max_level, None), ("y", 1, None)]);
    for threshold in thresholds {
        regulate(&mut model, "x", "y", *threshold);
    }
    model.turn_unknown_functions_into_symbols();
    assert!(model.validate().unwrap().is_empty());
    let condition = model.variables()[1]
        .update_function()
        .unwrap()
        .selects_at_least(Level::ONE);
    let Condition::Comparison {
        expression: LevelExpression::Call { arguments, .. },
        ..
    } = condition
    else {
        panic!("the function is a call");
    };
    (model.functions()[1].argument_levels().to_vec(), arguments)
}

#[test]
fn arguments_have_only_the_information_of_the_regulations() {
    let level = |max_level| (vec![Level::new(max_level)], vec![name("x").into()]);
    let conditions = |thresholds: &[u32]| {
        let conditions = thresholds.iter().map(|it| at_least("x", *it).into());
        (vec![Level::ONE; thresholds.len()], conditions.collect())
    };
    assert_eq!(arguments(3, &[None]), level(3));
    assert_eq!(arguments(3, &[None, Some(2)]), level(3));
    assert_eq!(arguments(3, &[Some(0)]), level(3));
    assert_eq!(arguments(3, &[Some(2)]), conditions(&[2]));
    assert_eq!(arguments(3, &[Some(3), Some(1)]), conditions(&[1, 3]));
    assert_eq!(arguments(2, &[Some(2), Some(1)]), level(2));
    assert_eq!(arguments(3, &[Some(1), Some(2), Some(3)]), level(3));
    assert_eq!(arguments(1, &[Some(1)]), level(1));
}

#[test]
fn thresholds_of_inessential_regulations_are_skipped() {
    let mut model = model(&[("a", 3, None), ("x", 1, None)]);
    regulate(&mut model, "a", "x", Some(1));
    let inessential = Regulation::new(name("a"), name("x"))
        .with_threshold(3)
        .with_essentiality(Essentiality::Inessential);
    model.add_regulation(inessential).unwrap();
    model.turn_unknown_functions_into_symbols();
    let call = LevelExpression::call(function_name("f_x"), [at_least("a", 1).into()]);
    let expected = UpdateFunction::from_expression(call, 1).unwrap();
    assert_eq!(model.variables()[1].update_function(), Some(&expected));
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
    regulate(&mut model, "a", "f_x", None);
    regulate(&mut model, "a", "x", None);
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
