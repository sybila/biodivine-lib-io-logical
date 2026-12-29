//! Tests of models that are created and changed with the API.

use super::{config_expression, expression, network};
use crate::{
    Attribute, BndModel, Comment, Element, Expression, IStateGroup, IStateTerm, ModelError,
    NodeAttribute, NodeDecl, NodeItem, NodeSchedule, ParameterAssignment, RunConfigElement,
    RunConfigModel, RunSetting, ScheduleEntry, Span,
};

#[test]
fn attributes_are_replaced_at_the_same_place() {
    let mut network = network("node A { a = 1; /*c*/ b = 2; a = \"x\"; }");
    let node = network.node_mut("A").expect("there is a node");
    node.set_attribute(Attribute::with_text("a", "\"\\\n").unwrap());
    node.set_attribute(Attribute::with_expression("c", expression("B OR @a")).unwrap());
    assert_eq!(
        node.remove_item(1),
        Some(NodeItem::Comment(Comment::new("c").unwrap()))
    );
    assert_eq!(node.remove_item(3), None);
    let expected = "node A {\n  a = \"\\\"\\\\\\n\";\n  b = 2;\n  c = B | @a;\n}\n";
    assert_eq!(network.to_string(), expected);
    assert_eq!(super::network(expected), network);
    assert!(network.node_mut("B").is_none());
    assert!(matches!(network.remove_element(0), Some(Element::Node(_))));
    assert_eq!(network.remove_element(0), None);
    assert_eq!(network, BndModel::new());
}

#[test]
fn a_created_config_can_be_read_again() {
    let one = || config_expression("$a ? 1 : -2");
    let term = IStateTerm::new(one(), vec![one(), config_expression("f(1)")]).unwrap();
    let entry = ScheduleEntry::new("0.5", one()).unwrap();
    let elements = [
        RunConfigElement::Parameter(ParameterAssignment::new("a", one()).unwrap()),
        RunConfigElement::Setting(RunSetting::new("b", one()).unwrap()),
        RunConfigElement::NodeAttribute(NodeAttribute::new("A", "istate", one()).unwrap()),
        RunConfigElement::NodeSchedule(
            NodeSchedule::new("A", "schedule", vec![entry.clone(), entry]).unwrap(),
        ),
        RunConfigElement::IStateGroup(IStateGroup::new(&["A", "B"], vec![term]).unwrap()),
        RunConfigElement::Comment(Comment::new("two\nlines").unwrap()),
    ];
    let mut config = RunConfigModel::new();
    elements
        .into_iter()
        .for_each(|element| config.add_element(element));
    let expected = "$a = $a ? 1 : -2;\nb = $a ? 1 : -2;\nA.istate = $a ? 1 : -2;\n\
                    A.schedule = 0.5: $a ? 1 : -2, 0.5: $a ? 1 : -2;\n\
                    [A, B].istate = ($a ? 1 : -2) [($a ? 1 : -2), (f(1))];\n/*two\nlines*/\n";
    assert_eq!(config.to_string(), expected);
    assert_eq!(super::config(expected), config);
    assert!(config.remove_element(5).is_some());
    assert!(config.remove_element(5).is_none());
}

#[test]
fn invalid_names_are_rejected() {
    let one = || config_expression("1");
    for name in [
        "",
        "1a",
        "a b",
        "é",
        "$a",
        "a;",
        "NoT",
        "node",
        "Single_Expression",
    ] {
        let error = ModelError::InvalidName {
            name: name.to_owned(),
        };
        assert_eq!(NodeDecl::new(name), Err(error.clone()));
        assert_eq!(Attribute::with_text(name, ""), Err(error.clone()));
        assert_eq!(Attribute::with_expression(name, one()), Err(error));
    }
    for name in ["", "$a", "a.b", "TRUE", "false"] {
        assert!(ParameterAssignment::new(name, one()).is_err());
        assert!(RunSetting::new(name, one()).is_err());
        assert!(NodeAttribute::new(name, "a", one()).is_err());
        assert!(NodeAttribute::new("a", name, one()).is_err());
        assert!(NodeSchedule::new("a", name, Vec::new()).is_err());
        assert!(IStateGroup::new(&[name], Vec::new()).is_err());
    }
    assert!(RunSetting::new("custom_pop_output", one()).is_err());
}

#[test]
fn invalid_expressions_are_rejected() {
    let at = Span::new(0, 0);
    let name = |name: &str| Expression::identifier(name, at);
    let mut deep = name("A");
    for _ in 0..=Expression::MAX_DEPTH {
        deep = Expression::prefix("!", deep);
    }
    let nested_and = Expression::Nary {
        operator: "&".to_owned(),
        operands: vec![expression("A & B"), name("C")],
    };
    let invalid = [
        name("A B"),
        name("A // B"),
        name("A;"),
        name("node"),
        name("$"),
        name("@and"),
        name(""),
        Expression::literal("-1", at),
        Expression::literal("inf", at),
        Expression::literal("0x1p3", at),
        Expression::infix(name("A"), "=>", name("B")),
        Expression::infix(name("A"), "&", name("B")),
        Expression::prefix("NOT", name("A")),
        Expression::call("$f", vec![], at),
        nested_and,
        deep,
    ];
    for expression in invalid {
        let result = Attribute::with_expression("a", expression.clone());
        assert!(
            matches!(result, Err(ModelError::InvalidExpression { .. })),
            "{expression:?}"
        );
        assert!(RunSetting::new("a", expression.clone()).is_err() || expression.depth() == 0);
    }
    // These are valid only in the other file.
    for expression in [name("A"), name("@a"), name("TRUE"), expression("$a & $b")] {
        assert!(Attribute::with_expression("a", expression.clone()).is_ok());
        assert!(RunSetting::new("a", expression).is_err());
    }
    assert!(RunSetting::new("a", Expression::literal("TRUE", at)).is_ok());
}

#[test]
fn invalid_lists_times_and_comments_are_rejected() {
    let one = || config_expression("1");
    let is_empty = |error| matches!(error, ModelError::EmptyList { .. });
    assert!(is_empty(NodeSchedule::new("A", "a", vec![]).unwrap_err()));
    assert!(is_empty(IStateTerm::new(one(), vec![]).unwrap_err()));
    let term = IStateTerm::new(one(), vec![one()]).unwrap();
    assert!(is_empty(IStateGroup::new(&[], vec![term]).unwrap_err()));
    assert!(is_empty(IStateGroup::new(&["A"], vec![]).unwrap_err()));
    for time in ["", "-1", "1 ", " 1", "TRUE", "$a", "1: 2", "1 1", "inf"] {
        let error = ScheduleEntry::new(time, one()).unwrap_err();
        assert!(matches!(error, ModelError::InvalidTime { .. }));
    }
    assert_eq!(Comment::new("a */\r"), Err(ModelError::InvalidComment));

    // All other texts are the same after they are written and read.
    for text in ["", "*/", "/", "*", "*\n", "/*\n", "\r", "\"", "é\r\n"] {
        let comment = Comment::new(text).unwrap();
        let mut network = BndModel::new();
        network.add_element(Element::Comment(comment.clone()));
        let mut node = NodeDecl::new("A").unwrap();
        node.add_item(NodeItem::Comment(comment));
        network.add_element(Element::Node(node));
        assert_eq!(super::network(&network.to_string()), network);
    }
}
