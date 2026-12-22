//! Tests of creating and changing a model.

use biodivine_lib_io_bnet::{BnetModel, Expression, ModelError, Span, VariableName, dialect};
use biodivine_lib_io_core::parse_expression;

fn name(name: &str) -> VariableName {
    VariableName::new(name).expect("a valid name")
}

fn function(text: &str) -> Expression {
    parse_expression(dialect(), text)
        .expect("valid")
        .into_value()
}

fn read(input: &str) -> BnetModel {
    BnetModel::parse(input).expect("valid").into_value()
}

#[test]
fn a_model_can_be_built() {
    let mut model = BnetModel::new();
    model.add_comment(" text").expect("valid");
    model
        .add_rule(name("A"), function("!B"), None)
        .expect("valid");
    model
        .add_rule(name("B"), function("A"), Some(0.25))
        .expect("valid");
    let text = "targets, factors, probabilities\n# text\nA, !B\nB, A, 0.25\n";
    assert_eq!(model.to_string(), text);
    assert_eq!(read(text), model);
}

#[test]
fn set_rule_replaces_the_first_rule_in_place() {
    let mut model = read("targets, factors\nA, B\n# x\nB, A\nA, C\n");
    model
        .set_rule(name("A"), function("1"), None)
        .expect("valid");
    assert_eq!(
        model.to_string(),
        "targets, factors\nA, 1\n# x\nB, A\nA, C\n"
    );
    model
        .set_rule(name("C"), function("B"), None)
        .expect("valid");
    assert_eq!(
        model.to_string(),
        "targets, factors\nA, 1\n# x\nB, A\nA, C\nC, B\n"
    );
    let rule = model.find_rule(&name("A")).expect("a rule");
    assert_eq!(rule.function(), &function("1"));
}

#[test]
fn rules_and_comments_are_removed_by_their_own_index() {
    let mut model = read("targets, factors\n#x\nA, B\n#y\nB, A\n");
    assert_eq!(model.remove_comment(2), None);
    assert_eq!(model.remove_comment(1), Some("y".to_owned()));
    let rule = model.remove_rule(1).expect("a rule");
    assert_eq!(rule.target(), &name("B"));
    assert_eq!(model.remove_rule(1), None);
    assert_eq!(model.to_string(), "targets, factors\n#x\nA, B\n");
}

#[test]
fn invalid_content_is_rejected_and_changes_nothing() {
    let original = read("targets, factors\nA, B\n");
    let mut model = original.clone();
    let span = Span::new(0, 0);
    let a = || Expression::identifier("a", span);
    let mut deep = a();
    for _ in 0..=Expression::MAX_DEPTH {
        deep = Expression::prefix("!", deep);
    }
    for invalid in [
        function("foo(a)"),
        function("sumgt(a, b)"),
        function("2"),
        Expression::identifier("not a name", span),
        Expression::identifier("", span),
        Expression::prefix("~", a()),
        Expression::infix(a(), "&", a()),
        deep,
    ] {
        let result = model.set_rule(name("A"), invalid.clone(), None);
        let is_expected = matches!(result, Err(ModelError::InvalidFunction { .. }));
        assert!(is_expected, "{invalid:?}: {result:?}");
    }
    for value in [1.5, -0.5, f64::NAN, f64::INFINITY] {
        let result = model.add_rule(name("A"), function("B"), Some(value));
        assert!(matches!(result, Err(ModelError::InvalidProbability { .. })));
    }
    for text in ["a\nb", "a\r"] {
        assert_eq!(model.add_comment(text), Err(ModelError::InvalidComment));
    }
    assert_eq!(model, original);
}

#[test]
fn names_are_checked() {
    for valid in ["A", "_", "gene_1", "all", "targets"] {
        assert_eq!(name(valid).as_str(), valid);
    }
    for invalid in ["", "1", "#A", "A B", "A[1]", "é", "A\n"] {
        let error = VariableName::new(invalid).unwrap_err();
        assert!(matches!(error, ModelError::InvalidName { name } if name == invalid));
    }
}
