use super::random::Random;
use super::{State, at_least, equal, function, model, name, selected, states};
use crate::{
    ComparisonOperator, Condition, Level, LevelKind, LogicalModel, ModelError, UpdateFunction,
    Variable,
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
    let encoded = model.boolean_encoding().expect("the levels are low");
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
    let model = model(&[("a", 1, None), ("b", 1, None), ("x", 3, Some(function))]);
    check_encoding(&model);
}

#[test]
fn a_model_with_boolean_variables_is_not_changed() {
    let function = UpdateFunction::boolean(!at_least("a", 1));
    let mut model = model(&[("a", 1, None), ("b", 0, None), ("c", 1, Some(function))]);
    let variable = model.find_variable_mut(&name("a")).unwrap();
    variable.set_display_name(Some("A".to_owned()));
    model.annotations_mut().notes.push("note".to_owned());
    assert_eq!(model.boolean_encoding(), Ok(model));
}

#[test]
fn conditions_use_the_new_variables() {
    let expect = |condition: Condition, expected: Condition| {
        let function = UpdateFunction::boolean(condition);
        let model = model(&[("x", 2, None), ("y", 1, Some(function))]);
        let encoded = model.boolean_encoding().unwrap();
        let actual = encoded.find_variable(&name("y")).unwrap().update_function();
        assert_eq!(actual, Some(&UpdateFunction::boolean(expected)));
    };
    let [one, two] = [at_least("x_b1", 1), at_least("x_b2", 1)];
    expect(at_least("x", 1), Condition::or([one.clone(), two.clone()]));
    expect(at_least("x", 2), two.clone());
    expect(at_least("x", 0), Condition::True);
    expect(at_least("x", 3), Condition::False);
    expect(equal("x", 0), !Condition::or([one, two.clone()]));
    expect(equal("x", 2), two);
}

#[test]
fn the_initial_level_is_kept() {
    let mut model = model(&[("x", 3, None)]);
    let variable = model.find_variable_mut(&name("x")).unwrap();
    variable.set_initial_level(Some(Level::new(2))).unwrap();
    let encoded = model.boolean_encoding().unwrap();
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
    let encoded = model.boolean_encoding().unwrap();
    let names: Vec<_> = encoded
        .variables()
        .iter()
        .map(|it| it.name().as_str())
        .collect();
    assert_eq!(names, ["x_b1", "x_b1_3", "x_b2", "x_b1_2"]);
}

#[test]
fn too_many_levels_are_rejected() {
    let maximum = LogicalModel::HIGHEST_ENCODED_LEVEL;
    let identity = |max_level: u32| {
        let mut model = model(&[("x", max_level, None)]);
        model.turn_inputs_into_identities();
        model
    };
    assert!(identity(maximum.value()).boolean_encoding().is_ok());
    let level = Level::new(maximum.value() + 1);
    let expected = ModelError::LevelTooHigh {
        kind: LevelKind::Maximum,
        level,
        maximum,
    };
    assert_eq!(identity(level.value()).boolean_encoding(), Err(expected));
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
            variable: name("x"),
            operator,
            level: Level::new(u32::MAX),
        };
        let function = UpdateFunction::boolean(condition);
        let model = model(&[("x", 2, Some(function))]);
        assert!(model.boolean_encoding().is_ok());
    }
}
