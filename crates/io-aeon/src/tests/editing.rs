//! Tests of creating and changing a model.

use super::{function, name, read};
use crate::{
    AeonModel, Annotation, Expression, InvalidAnnotation, ModelError, Regulation, Sign, Span,
    VariableName,
};
use std::hash::{BuildHasher, RandomState};

#[test]
fn a_model_can_be_built() {
    let mut model = AeonModel::new();
    let regulation = Regulation::new(name("a"), name("b"), Sign::Positive);
    model.add_regulation(regulation).expect("valid");
    let regulation = Regulation::new(name("b"), name("c"), Sign::Negative).with_essential(false);
    model.add_regulation(regulation).expect("valid");
    model
        .add_update_function(name("a"), function("b & !f(c)"))
        .expect("valid");
    model.add_comment(" text ").expect("valid");
    model.add_annotation(Annotation::new(["note"], "a: b").expect("valid"));
    let text = "a -> b\nb -|? c\n$a: b & !f(c)\n# text \n#!note:#`a: b`#\n";
    assert_eq!(model.to_string(), text);
    assert_eq!(read(text), model);
    let state = RandomState::new();
    assert_eq!(state.hash_one(read(text)), state.hash_one(model));
}

#[test]
fn set_update_function_replaces_the_function_in_place() {
    let mut model = read("$a: f(b)\n# x\n$b: a\n");
    // The arity of `f` can change, because nothing else uses it.
    model
        .set_update_function(name("a"), function("f(b, b)"))
        .expect("valid");
    model
        .set_update_function(name("c"), function("f(a, b)"))
        .expect("valid");
    let text = "$a: f(b, b)\n# x\n$b: a\n$c: f(a, b)\n";
    assert_eq!(model.to_string(), text);
    // Now the arity cannot change. The rejected function does not change the model.
    let error = model.set_update_function(name("a"), function("f(b)"));
    let expected = ModelError::InconsistentArity {
        name: "f".to_owned(),
        expected: 2,
        found: 1,
    };
    assert_eq!(error, Err(expected.clone()));
    assert_eq!(model, read(text));
    model.remove_update_function(2).expect("a function");
    assert_eq!(
        model.add_update_function(name("c"), function("f(b)")),
        Err(expected)
    );
}

#[test]
fn items_are_removed_by_their_own_index() {
    let mut model = read("#x\na -> b\n#!k:1\n$a: b\n#y\n$b: a\nb -> a\n#!k:2\n");
    assert_eq!(model.remove_comment(2), None);
    assert_eq!(model.remove_comment(1), Some("y".to_owned()));
    let annotation = model.remove_annotation(0).expect("an annotation");
    assert_eq!(annotation.value(), "1");
    assert_eq!(model.remove_annotation(1), None);
    let regulation = model.remove_regulation(1).expect("a regulation");
    assert_eq!(regulation.to_string(), "b -> a");
    assert_eq!(model.remove_regulation(1), None);
    let function = model.remove_update_function(0).expect("a function");
    assert_eq!(function.to_string(), "$a: b");
    assert_eq!(model.remove_update_function(1), None);
    assert_eq!(model.to_string(), "#x\na -> b\n$b: a\n#!k:2\n");
}

#[test]
fn a_removed_item_can_be_added_again() {
    let mut model = read("a -> b\n$b: f(a)\n");
    let regulation = model.remove_regulation(0).expect("a regulation");
    // The name `a` is no longer a variable, but a function without arguments.
    let names: Vec<_> = model.variables().map(VariableName::as_str).collect();
    assert_eq!(names, ["b"]);
    model
        .add_update_function(name("c"), function("a()"))
        .expect("valid");
    let clash = ModelError::VariableFunctionClash {
        name: "a".to_owned(),
    };
    assert_eq!(model.add_regulation(regulation.clone()), Err(clash));
    model.remove_update_function(1).expect("a function");
    model.add_regulation(regulation).expect("valid");
    assert_eq!(read(&model.to_string()), model);
}

#[test]
fn conflicts_with_the_model_are_rejected() {
    let original = read("a -> b\n$b: f(a) | g\n");
    let mut model = original.clone();
    let regulation = |a: &str, b: &str| Regulation::new(name(a), name(b), Sign::Unknown);
    let duplicate = ModelError::DuplicateRegulation {
        source_name: "a".to_owned(),
        target: "b".to_owned(),
    };
    let clash = |name: &str| ModelError::VariableFunctionClash {
        name: name.to_owned(),
    };
    assert_eq!(model.add_regulation(regulation("a", "b")), Err(duplicate));
    assert_eq!(model.add_regulation(regulation("a", "f")), Err(clash("f")));
    for (target, text, expected) in [
        (
            "b",
            "a",
            ModelError::DuplicateFunction {
                target: "b".to_owned(),
            },
        ),
        ("f", "1", clash("f")),
        ("c", "c(a)", clash("c")),
        ("c", "a(c)", clash("a")),
        (
            "c",
            "g(a)",
            ModelError::InconsistentArity {
                name: "g".to_owned(),
                expected: 0,
                found: 1,
            },
        ),
    ] {
        let result = model.add_update_function(name(target), function(text));
        assert_eq!(result, Err(expected));
    }
    assert_eq!(model, original);
}

#[test]
fn functions_that_cannot_be_written_are_rejected() {
    let original = read("$a: b\n");
    let mut model = original.clone();
    let span = Span::new(0, 0);
    let a = || Expression::identifier("a", span);
    let mut deep = a();
    for _ in 0..=Expression::MAX_DEPTH {
        deep = Expression::prefix("!", deep);
    }
    for invalid in [
        function("1(a)"),
        function("True()"),
        Expression::literal("1", span),
        Expression::identifier("not a name", span),
        Expression::identifier("a & b", span),
        Expression::identifier("a\n", span),
        Expression::identifier("", span),
        Expression::call("", vec![a()], span),
        Expression::prefix("~", a()),
        Expression::infix(a(), "&", a()),
        Expression::conditional(a(), a(), a()),
        deep,
    ] {
        let result = model.set_update_function(name("a"), invalid.clone());
        let is_expected = matches!(result, Err(ModelError::InvalidFunction { .. }));
        assert!(is_expected, "{invalid:?}: {result:?}");
    }
    assert_eq!(model, original);
}

#[test]
fn comments_and_annotations_are_checked() {
    let mut model = AeonModel::new();
    for text in ["a\nb", "a\r", "!a"] {
        assert_eq!(model.add_comment(text), Err(ModelError::InvalidComment));
    }
    for (key, value) in [("a`b", ""), ("a\n", ""), ("a\r", ""), ("a", "b\nc")] {
        let result = Annotation::new([key], value);
        assert_eq!(result, Err(InvalidAnnotation));
    }
    for key in ["", " ", "a", "a:b", "é", "#", "!"] {
        for value in [
            "", " ", "`", ":", "`a`", "`a`:", "#`", "`#", "#`#", "#``#", "a ", "!",
        ] {
            for path in [vec![], vec![key], vec![key, key]] {
                model.add_annotation(Annotation::new(path, value).expect("valid"));
            }
        }
    }
    assert_eq!(read(&model.to_string()), model);
}

#[test]
fn names_are_checked() {
    for valid in ["A", "_", "1a", "12", "a{1}", "β", "TRUE"] {
        assert_eq!(name(valid).to_string(), valid);
        assert_eq!(valid.parse(), Ok(name(valid)));
    }
    for invalid in ["", "a b", "a-b", "a.b", "$a", "a\n", "a(b)"] {
        let error = VariableName::new(invalid).unwrap_err();
        assert!(matches!(error, ModelError::InvalidName { name } if name == invalid));
    }
    for constant in ["0", "1", "true", "false", "True", "False"] {
        let error = VariableName::new(constant).unwrap_err();
        assert!(matches!(error, ModelError::ConstantName { name } if name == constant));
    }
}
