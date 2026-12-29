//! Tests of creating and changing a model.

use crate::{BooleannetModel, Expression, InitialValue, ModelError, Span, VariableName, dialect};
use biodivine_lib_io_core::parse_expression;

fn name(name: &str) -> VariableName {
    name.parse().expect("a valid name")
}

fn function(text: &str) -> Expression {
    parse_expression(dialect(), text)
        .expect("valid")
        .into_value()
}

fn read(input: &str) -> BooleannetModel {
    BooleannetModel::parse(input).expect("valid").into_value()
}

#[test]
fn a_model_can_be_built() {
    let mut model = BooleannetModel::new();
    // The spaces at the end are kept.
    model.add_comment(" text # 1  ").expect("valid");
    model.add_initial_value(name("IL-2"), InitialValue::Random);
    model
        .add_rule(name("A"), function("not IL-2"), None)
        .expect("valid");
    model
        .add_rule(name("IL-2"), function("A or True"), Some(3))
        .expect("valid");
    let text = "# text # 1  \nIL-2 = Random\nA* = not IL-2\n3: IL-2* = A or True\n";
    assert_eq!(model.to_string(), text);
    assert_eq!(read(text), model);
}

#[test]
fn set_rule_replaces_the_first_rule_in_place() {
    let mut model = read("1: A* = B\n# x\nB* = A\nA* = C\n");
    model
        .set_rule(name("A"), function("True"), Some(2))
        .expect("valid");
    let expected = "2: A* = True\n# x\nB* = A\nA* = C\n";
    assert_eq!(model.to_string(), expected);
    model
        .set_rule(name("C"), function("B"), None)
        .expect("valid");
    assert_eq!(model.to_string(), format!("{expected}C* = B\n"));
}

#[test]
fn parts_are_removed_by_their_own_index() {
    let mut model = read("#x\nA = B = C = True\nA* = B\n#y\nB* = A\nD = False\n");
    assert_eq!(model.remove_comment(2), None);
    assert_eq!(model.remove_comment(1), Some("y".to_owned()));
    assert_eq!(model.remove_rule(2), None);
    let rule = model.remove_rule(1).expect("a rule");
    assert_eq!(rule.to_string(), "B* = A");
    assert_eq!(model.remove_initial_value(4), None);
    let mut remove = |index| {
        let (target, value) = model.remove_initial_value(index).expect("a value");
        format!("{target} {value}")
    };
    assert_eq!(remove(3), "D False");
    assert_eq!(remove(1), "B True");
    assert_eq!(model.to_string(), "#x\nA = C = True\nA* = B\n");
    // A line without variables does not stay in the model.
    model.remove_initial_value(0);
    model.remove_initial_value(0);
    assert_eq!(model, read("#x\nA* = B\n"));
}

#[test]
fn invalid_content_is_rejected_and_changes_nothing() {
    let original = read("A* = B\n");
    let mut model = original.clone();
    let id = |name: &str| Expression::identifier(name, Span::new(0, 0));
    let mut deep = id("a");
    for _ in 0..=Expression::MAX_DEPTH {
        deep = Expression::prefix("not", deep);
    }
    for invalid in [
        id("not a name"),
        id("a#b"),
        id("a\n"),
        id(""),
        id("and"),
        Expression::literal("True", Span::new(0, 0)),
        Expression::call("f", vec![id("a"), id("b")], Span::new(0, 0)),
        Expression::prefix("!", id("a")),
        Expression::infix(id("a"), "and", id("b")),
        Expression::infix(id("a"), "=>", id("b")),
        Expression::conditional(id("a"), id("b"), id("c")),
        deep,
    ] {
        let result = model.set_rule(name("A"), invalid.clone(), None);
        let is_expected = matches!(result, Err(ModelError::InvalidFunction { .. }));
        assert!(is_expected, "{invalid:?}: {result:?}");
    }
    for text in ["a\nb", "a\r"] {
        assert_eq!(model.add_comment(text), Err(ModelError::InvalidComment));
    }
    assert_eq!(model, original);
}

#[test]
fn constants_of_added_rules_get_the_standard_form() {
    let mut model = BooleannetModel::new();
    let function = function("!(a & true) or RANDOM");
    model.add_rule(name("a"), function, None).unwrap();
    assert_eq!(model.to_string(), "a* = not (a and True) or Random\n");
    assert_eq!(read(&model.to_string()), model);
}

#[test]
fn names_are_checked() {
    for valid in ["A", "_", "+", "-1", "Ca2+c", "IL-2", "Nota", "truE1"] {
        assert_eq!(name(valid).to_string(), valid);
    }
    let reserved = [
        "and", "or", "not", "True", "False", "Random", "AND", "Not", "true",
    ];
    let malformed = ["", "1", "9A", "A B", "A.B", "A*", "é", "A\n"];
    for invalid in reserved.into_iter().chain(malformed) {
        let error = VariableName::new(invalid).unwrap_err();
        assert!(matches!(error, ModelError::InvalidName { name } if name == invalid));
    }
}
