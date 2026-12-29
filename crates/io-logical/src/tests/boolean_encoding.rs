use super::random::Random;
use super::{State, at_least, call, equal, function, function_name, model, name, selected, states};
use crate::{
    ComparisonOperator, Condition, FunctionSymbol, Level, LevelExpression, LogicalModel,
    Regulation, UpdateFunction, Variable,
};

/// The state of the encoded model for a state of the original one.
fn encode(model: &LogicalModel, encoded: &LogicalModel, state: &State) -> State {
    let mut names = encoded.variables().iter().map(Variable::name);
    let mut result = State::new();
    for variable in model.variables() {
        let value = state[variable.name()];
        for level in 1..=variable.max_level().value().max(1) {
            let is_active = value >= Level::new(level);
            let encoded = if is_active { Level::ONE } else { Level::ZERO };
            result.insert(names.next().expect("a variable").clone(), encoded);
        }
    }
    assert_eq!(names.next(), None);
    result
}

/// Checks that every state of the encoded model that represents a state of the original one is
/// updated to the state in which each variable changed by one level toward the selected one.
fn check_encoding(model: &LogicalModel) {
    let encoded = model.boolean_encoding();
    for state in states(model) {
        let next: State = model
            .variables()
            .iter()
            .map(|variable| {
                let level = state[variable.name()].value();
                let level = match selected(variable, &state).value() {
                    selected if variable.max_level() <= Level::ONE => selected,
                    selected if selected > level => level + 1,
                    selected if selected < level => level - 1,
                    _ => level,
                };
                (variable.name().clone(), Level::new(level))
            })
            .collect();
        let encoded_state = encode(model, &encoded, &state);
        let encoded_next: State = encoded
            .variables()
            .iter()
            .map(|it| (it.name().clone(), selected(it, &encoded_state)))
            .collect();
        assert_eq!(encoded_next, encode(model, &encoded, &next), "{model:#?}");
    }
}

#[test]
fn variables_change_by_one_level_in_each_step() {
    for seed in 0..500 {
        check_encoding(&Random::new(seed).model());
    }
}

#[test]
fn an_earlier_term_with_a_lower_level_has_priority() {
    let function = function(&[(0, at_least("a", 1)), (3, at_least("b", 1))], 1);
    let mut model = model(&[("a", 1, None), ("b", 1, None), ("x", 3, Some(function))]);
    model.turn_unknown_constants_into_inputs();
    check_encoding(&model);
}

#[test]
fn a_model_with_boolean_variables_is_not_changed() {
    let function = UpdateFunction::boolean(!at_least("a", 1));
    let mut model = model(&[("a", 1, None), ("b", 0, None), ("c", 1, Some(function))]);
    let variable = model.find_variable_mut(&name("a")).unwrap();
    variable.set_display_name(Some("A".to_owned()));
    model.annotations_mut().notes.push("note".to_owned());
    model.turn_unknown_constants_into_inputs();
    assert_eq!(model.boolean_encoding(), model);
}

#[test]
fn annotations_of_parts_that_are_not_replaced_are_kept() {
    let mut model = model(&[("a", 1, None), ("b", 1, None), ("x", 2, None)]);
    model.set_name(Some("A model".to_owned()));
    for source in ["a", "x"] {
        let mut regulation = Regulation::new(name(source), name("b"));
        regulation.annotations_mut().notes.push(source.to_owned());
        model.add_regulation(regulation).unwrap();
    }
    // Only the function `g` has several levels, so it is replaced by two functions.
    for (function, maximum) in [("f", 1), ("g", 2)] {
        let mut symbol = FunctionSymbol::new(function_name(function), [2], maximum).unwrap();
        symbol.annotations_mut().notes.push(function.to_owned());
        model.add_function(symbol).unwrap();
    }
    let encoded = model.boolean_encoding();
    let regulations = encoded.regulations().iter().map(Regulation::annotations);
    let functions = encoded.functions().iter().map(FunctionSymbol::annotations);
    let notes = regulations.chain(functions).flat_map(|it| &it.notes);
    assert_eq!(notes.collect::<Vec<_>>(), ["a", "f"]);
    assert_eq!(encoded.name(), Some("A model"));
}

#[test]
fn conditions_use_the_new_variables() {
    let expect = |condition: Condition, expected: Condition| {
        let function = UpdateFunction::boolean(condition);
        let model = model(&[("x", 2, None), ("y", 1, Some(function))]);
        let encoded = model.boolean_encoding();
        let actual = encoded.find_variable(&name("y")).unwrap().update_function();
        assert_eq!(actual, Some(&UpdateFunction::boolean(expected)));
    };
    let [one, two] = [at_least("x_b1", 1), at_least("x_b2", 1)];
    let both = Condition::and([one.clone(), two]);
    expect(at_least("x", 1), one.clone());
    expect(at_least("x", 2), both.clone());
    expect(at_least("x", 0), Condition::True);
    expect(at_least("x", 3), Condition::False);
    expect(equal("x", 0), !one);
    expect(equal("x", 2), both);
}

#[test]
fn the_initial_level_is_kept() {
    let mut model = model(&[("x", 3, None)]);
    let variable = model.find_variable_mut(&name("x")).unwrap();
    variable.set_initial_level(Some(Level::new(2))).unwrap();
    let encoded = model.boolean_encoding();
    let levels: Vec<_> = encoded
        .variables()
        .iter()
        .map(Variable::initial_level)
        .collect();
    assert_eq!(
        levels,
        [Some(Level::ONE), Some(Level::ONE), Some(Level::ZERO)]
    );
}

#[test]
fn names_that_are_already_used_get_a_number() {
    let model = model(&[("x_b1", 1, None), ("x", 2, None), ("x_b1_2", 1, None)]);
    let encoded = model.boolean_encoding();
    let names: Vec<_> = encoded
        .variables()
        .iter()
        .map(|it| it.name().as_str())
        .collect();
    assert_eq!(names, ["x_b1", "x_b1_3", "x_b2", "x_b1_2"]);
}

#[test]
fn the_highest_level_is_encoded() {
    let maximum = Variable::HIGHEST_MAX_LEVEL.value();
    let mut model = model(&[("x", maximum, None)]);
    model.turn_unknown_constants_into_inputs();
    assert_eq!(model.boolean_encoding().variables().len(), 100);
}

#[test]
fn every_state_represents_a_level_after_one_step() {
    for seed in 0..500 {
        let original = Random::new(seed).model();
        let encoded = original.boolean_encoding();
        for state in states(&encoded) {
            let next = |variable| selected(variable, &state) > Level::ZERO;
            let mut next = encoded.variables().iter().map(next);
            for variable in original.variables() {
                let is_specified = !original.is_partially_specified(variable.name());
                let count = usize::try_from(variable.max_level().value().max(1)).unwrap();
                let bits: Vec<bool> = next.by_ref().take(count).collect();
                assert!(!is_specified || bits.is_sorted_by(|lower, higher| lower >= higher));
            }
        }
    }
}

#[test]
fn inputs_keep_their_level() {
    let mut model = model(&[("a", 1, None), ("x", 2, None)]);
    model.turn_unknown_constants_into_inputs();
    let encoded = model.boolean_encoding();
    let [input, one, two] = ["a", "x_b1", "x_b2"].map(|name| at_least(name, 1));
    let keep = [one.clone(), Condition::and([one, two])];
    let [first, second] = keep.map(|it| Some(UpdateFunction::boolean(it)));
    let input = Some(UpdateFunction::boolean(input));
    let functions = encoded.variables().iter();
    let functions: Vec<_> = functions.map(|it| it.update_function().cloned()).collect();
    assert_eq!(functions, [input, first, second]);
}

#[test]
fn unknown_functions_become_symbols() {
    let regulate = |model: &mut LogicalModel, source: &str, target: &str| {
        let regulation = Regulation::new(name(source), name(target));
        model.add_regulation(regulation).unwrap();
    };
    let mut model = model(&[("a", 1, None), ("b", 1, None), ("x", 2, None)]);
    regulate(&mut model, "a", "b");
    regulate(&mut model, "x", "b");
    regulate(&mut model, "x", "x");
    let encoded = model.boolean_encoding();
    let symbols = [("f_a", 0), ("f_b", 3), ("f_x_b1", 2), ("f_x_b2", 2)];
    let symbols = symbols.map(|(name, arity)| FunctionSymbol::boolean(function_name(name), arity));
    assert_eq!(encoded.functions(), symbols);
    let [one, two] = ["x_b1", "x_b2"].map(|name| at_least(name, 1));
    let level = [
        name("x_b1").into(),
        LevelExpression::from(Condition::and([one.clone(), two])),
    ];
    let call = |function: &str, arguments: Vec<LevelExpression>| {
        let call = LevelExpression::call(function_name(function), arguments);
        Condition::comparison(call, ComparisonOperator::GreaterOrEqual, Level::ONE)
    };
    let function = |variable: &str| encoded.find_variable(&name(variable))?.update_function();
    let arguments = std::iter::once(name("a").into()).chain(level.clone());
    let expected = UpdateFunction::boolean(call("f_b", arguments.collect()));
    assert_eq!(function("b"), Some(&expected));
    let calls = ["f_x_b1", "f_x_b2"].map(|it| call(it, level.to_vec()));
    let expected = UpdateFunction::boolean(Condition::and([one].into_iter().chain(calls)));
    assert_eq!(function("x_b2"), Some(&expected));
    assert!(encoded.validate().unwrap().is_empty());
}

#[test]
fn an_unknown_function_of_a_threshold_uses_only_the_threshold() {
    let mut model = model(&[("b", 1, None), ("x", 3, None)]);
    let regulation = Regulation::new(name("x"), name("b")).with_threshold(Level::new(2));
    model.add_regulation(regulation).unwrap();
    let encoded = model.boolean_encoding();
    let active = Condition::and(["x_b1", "x_b2"].map(|name| at_least(name, 1)));
    let expected = UpdateFunction::boolean(call("f_b", &[active]));
    assert_eq!(encoded.variables()[0].update_function(), Some(&expected));
}

#[test]
fn update_functions_use_the_other_variables_of_the_same_level() {
    let function = function(&[(2, at_least("a", 1))], 0);
    let model = model(&[("a", 1, None), ("x", 2, Some(function))]);
    let encoded = model.boolean_encoding();
    let [a, one, two] = ["a", "x_b1", "x_b2"].map(|name| at_least(name, 1));
    let expected = [
        Condition::or([a.clone(), Condition::and([one.clone(), two])]),
        Condition::and([one, a]),
    ];
    for (variable, expected) in encoded.variables()[1..].iter().zip(expected) {
        let expected = UpdateFunction::boolean(expected);
        assert_eq!(variable.update_function(), Some(&expected));
    }
}

#[test]
fn comparisons_can_have_the_highest_level() {
    let operators = [
        ComparisonOperator::Less,
        ComparisonOperator::LessOrEqual,
        ComparisonOperator::Equal,
        ComparisonOperator::GreaterOrEqual,
        ComparisonOperator::Greater,
    ];
    for operator in operators {
        let condition = Condition::Comparison {
            expression: name("x").into(),
            operator,
            level: Level::new(u32::MAX),
        };
        let function = UpdateFunction::boolean(condition);
        let model = model(&[("x", 2, Some(function))]);
        assert_eq!(model.boolean_encoding().variables().len(), 2);
    }
}
