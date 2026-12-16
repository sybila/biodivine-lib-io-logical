//! The update functions of two models, compared as BDDs: the helper finds and localises a
//! difference in value, in the level of a term, in the default level, and in missing variables.

mod common;

use biodivine_lib_io_logical::{
    ComparisonOperator, Condition, Level, LogicalModel, Regulation, Term, UpdateFunction, Variable,
    VariableName,
};
use common::{DifferenceKind, first_difference};

fn name(text: &str) -> VariableName {
    VariableName::new(text).unwrap()
}

fn comparison(variable: &str, operator: ComparisonOperator, level: u32) -> Condition {
    Condition::comparison(name(variable), operator, Level::new(level))
}

/// A two-variable model: `y` is Boolean, `x` follows `y` through one term.
fn base_model(term_level: u32, condition: Condition, default: u32) -> LogicalModel {
    let mut model = LogicalModel::new();
    let mut y = Variable::new(name("y"));
    y.set_max_level(Level::new(1)).unwrap();
    model.add_variable(y).unwrap();
    let mut x = Variable::new(name("x"));
    x.set_max_level(Level::new(2)).unwrap();
    model.add_variable(x).unwrap();
    model
        .set_update_function(
            &name("x"),
            UpdateFunction::Specified {
                terms: vec![Term::new(Level::new(term_level), condition)],
                default_level: Level::new(default),
            },
        )
        .unwrap();
    model
}

#[test]
fn equal_models_have_no_difference() {
    let a = base_model(1, comparison("y", ComparisonOperator::GreaterOrEqual, 1), 0);
    let b = base_model(1, comparison("y", ComparisonOperator::GreaterOrEqual, 1), 0);
    assert_eq!(first_difference(&a, &b), Ok(None));
    assert_eq!(first_difference(&b, &a), Ok(None));
}

#[test]
fn a_different_condition_is_found_and_localised() {
    // `x` follows `y >= 1` in the first model and `y >= 2`... but `y` is Boolean, so `y >= 2`
    // is always false: the functions differ exactly where `y = 1`.
    let a = base_model(1, comparison("y", ComparisonOperator::GreaterOrEqual, 1), 0);
    let b = base_model(1, comparison("y", ComparisonOperator::GreaterOrEqual, 2), 0);
    let difference = first_difference(&a, &b)
        .expect("comparable")
        .expect("a difference");
    assert_eq!(difference.kind, DifferenceKind::UpdateFunction);
    assert_eq!(difference.variable, "x");
    assert_eq!(difference.first, Some(1));
    assert_eq!(difference.second, Some(0));
    let state = difference.state.expect("a witness state");
    assert!(state.contains(&("y".to_owned(), 1u32)));
    assert!(difference.message.contains("x"));
    assert!(difference.message.contains("conditions differ"));
}

#[test]
fn a_different_term_level_is_found_and_localised() {
    // Same condition, different level selected by the term.
    let condition = || comparison("y", ComparisonOperator::GreaterOrEqual, 1);
    let a = base_model(1, condition(), 0);
    let b = base_model(2, condition(), 0);
    let difference = first_difference(&a, &b)
        .expect("comparable")
        .expect("a difference");
    assert_eq!(difference.kind, DifferenceKind::TermLevel);
    assert_eq!(difference.variable, "x");
    assert_eq!(difference.first, Some(1));
    assert_eq!(difference.second, Some(2));
    assert!(difference.message.contains("term at position 0"));
}

#[test]
fn a_different_default_level_is_found_and_localised() {
    // Same terms, different default: the difference shows exactly in the states no term
    // matches, here `y = 0`.
    let condition = || comparison("y", ComparisonOperator::GreaterOrEqual, 1);
    let a = base_model(1, condition(), 0);
    let b = base_model(1, condition(), 2);
    let difference = first_difference(&a, &b)
        .expect("comparable")
        .expect("a difference");
    assert_eq!(difference.kind, DifferenceKind::DefaultLevel);
    assert_eq!(difference.variable, "x");
    assert_eq!(difference.first, Some(0));
    assert_eq!(difference.second, Some(2));
    let state = difference.state.expect("a witness state");
    assert!(state.contains(&("y".to_owned(), 0u32)));
    assert!(difference.message.contains("default levels differ"));
}

#[test]
fn a_missing_variable_is_found_and_localised() {
    let a = base_model(1, comparison("y", ComparisonOperator::GreaterOrEqual, 1), 0);
    let mut b = LogicalModel::new();
    b.add_variable(Variable::new(name("x"))).unwrap();
    let difference = first_difference(&a, &b)
        .expect("comparable")
        .expect("a difference");
    assert_eq!(difference.kind, DifferenceKind::MissingVariable);
    assert_eq!(difference.variable, "y");
    assert!(difference.message.contains("second model has no variable"));
}

#[test]
fn a_partially_specified_variable_makes_the_comparison_impossible() {
    // `x` has no update function, but something regulates it, so it is only partially
    // specified and has no BDD.
    let mut a = LogicalModel::new();
    a.add_variable(Variable::new(name("x"))).unwrap();
    a.add_variable(Variable::new(name("y"))).unwrap();
    a.add_regulation(Regulation::new(name("y"), name("x")))
        .unwrap();
    let b = a.clone();
    let error = first_difference(&a, &b).unwrap_err();
    assert!(error.message().contains("partially") || error.message().contains("unknown"));
}

#[test]
fn an_input_and_a_specified_variable_are_a_difference() {
    // The first model leaves `x` unspecified (an input, so its level never changes); the
    // second keeps it at 0 always.
    let mut a = LogicalModel::new();
    let mut x = Variable::new(name("x"));
    x.set_max_level(Level::new(1)).unwrap();
    a.add_variable(x).unwrap();
    let mut b = LogicalModel::new();
    let mut x = Variable::new(name("x"));
    x.set_max_level(Level::new(1)).unwrap();
    b.add_variable(x).unwrap();
    b.add_regulation(Regulation::new(name("x"), name("x")))
        .unwrap();
    b.set_update_function(
        &name("x"),
        UpdateFunction::Specified {
            terms: Vec::new(),
            default_level: Level::new(0),
        },
    )
    .unwrap();
    let difference = first_difference(&a, &b)
        .expect("comparable")
        .expect("a difference");
    assert_eq!(difference.kind, DifferenceKind::UpdateFunction);
    assert_eq!(difference.variable, "x");
    assert!(difference.message.contains("input"));
}

#[test]
fn an_uninterpreted_call_makes_the_comparison_impossible() {
    let mut a = LogicalModel::new();
    let mut x = Variable::new(name("x"));
    x.set_max_level(Level::new(1)).unwrap();
    a.add_variable(x).unwrap();
    a.set_update_function(
        &name("x"),
        UpdateFunction::Specified {
            terms: vec![Term::new(
                Level::new(1),
                Condition::call("magic", vec![Condition::True]),
            )],
            default_level: Level::new(0),
        },
    )
    .unwrap();
    let b = a.clone();
    let error = first_difference(&a, &b).unwrap_err();
    assert!(error.message().contains("magic"));
}
