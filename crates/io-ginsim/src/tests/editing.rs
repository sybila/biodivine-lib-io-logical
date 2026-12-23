//! Tests of building and changing models.

use super::{check_writing, read};
use crate::{
    Annotation, Edge, ExpressionTerm, GinsimModel, InitialState, ModelError, Parameter, Sign,
    Variable,
};

fn variable(id: &str) -> Variable {
    Variable::new(id).expect("a valid identifier")
}

fn edge(source: &str, target: &str) -> Edge {
    Edge::new(source, target).expect("valid identifiers")
}

fn model(ids: &[&str]) -> GinsimModel {
    let mut model = GinsimModel::default();
    for id in ids {
        model.add_variable(variable(id)).expect("a new variable");
    }
    model
}

#[test]
fn a_new_model_has_everything_that_was_set() {
    let empty = Annotation::new().with_link("");
    assert_eq!(empty, Err(ModelError::Empty("a link")));
    let note = Annotation::new().with_link("pubmed:1").expect("valid");
    let note = note.with_comment(" a <b>\r\n").expect("valid");
    let mut model = model(&["A", "B"]);
    let mut a = variable("A");
    a.set_name("Gene \"A\"\t").expect("valid");
    a.set_max_level(2);
    a.set_base_level(Some(1));
    a.set_position(-3, 4);
    a.set_annotation(note.clone());
    let terms = [
        ExpressionTerm::new(2, ["A:2 & !B", "B"]).expect("valid"),
        ExpressionTerm::new(1, ["B"]).expect("valid"),
    ];
    a.set_expression_terms(terms.clone());
    let parameters = [
        Parameter::new(1, ["B:A"]).expect("valid"),
        Parameter::new(0, [""; 0]).expect("valid"),
    ];
    a.set_parameters(parameters.clone());
    model.set_variable(a.clone()).expect("it exists");

    let mut regulation = edge("B", "A");
    regulation.set_id("B:A:1").expect("valid");
    regulation.set_min_level(Some(1));
    regulation.set_max_level(Some(2));
    regulation.set_sign(Some(Sign::Dual));
    regulation.set_annotation(note.clone());
    model
        .add_edge(regulation.clone())
        .expect("both variables exist");
    model.set_annotation(note.clone());
    check_writing(&model);

    let read = GinsimModel::read_bytes(&model.write_bytes())
        .expect("valid")
        .into_value();
    let a = read.find_variable("A").expect("it exists");
    assert_eq!((a.name(), a.max_level()), (Some("Gene \"A\"\t"), 2));
    assert_eq!((a.base_level(), a.position()), (Some(1), Some((-3, 4))));
    assert_eq!(a.expression_terms().collect::<Vec<_>>(), terms);
    assert_eq!(a.parameters().collect::<Vec<_>>(), parameters);
    assert_eq!(read.edges(), [regulation]);
    for annotation in [
        read.annotation(),
        a.annotation(),
        read.edges()[0].annotation(),
    ] {
        assert_eq!(annotation, note);
    }
    assert_eq!(
        read.document_type(),
        Some("http://ginsim.org/GINML_2_2.dtd")
    );

    // The elements have the order that the format requires.
    let parts: Vec<_> = a.element().child_elements().map(|e| e.name()).collect();
    let expected = [
        "parameter",
        "parameter",
        "value",
        "value",
        "annotation",
        "nodevisualsetting",
    ];
    assert_eq!(parts, expected);
}

#[test]
fn every_property_can_be_removed() {
    let mut a = variable("A");
    let original = a.clone();
    a.set_name("name").expect("valid");
    a.set_base_level(Some(1));
    a.make_input();
    assert!(a.is_input());
    a.set_annotation(Annotation::new().with_comment("c").expect("valid"));
    a.set_parameters([Parameter::new(1, ["A:A"]).expect("valid")]);
    a.set_expression_terms([ExpressionTerm::new(1, ["A"]).expect("valid")]);

    a.set_name("").expect("valid");
    a.set_base_level(None);
    a.make_internal();
    a.set_annotation(Annotation::new());
    a.set_parameters([]);
    a.set_expression_terms([]);
    assert_eq!(a, original);

    let mut regulation = edge("A", "A");
    let original = regulation.clone();
    regulation.set_min_level(Some(1));
    regulation.set_max_level(Some(1));
    regulation.set_sign(Some(Sign::Positive));
    regulation.set_min_level(None);
    regulation.set_max_level(None);
    regulation.set_sign(None);
    assert_eq!(regulation, original);
}

#[test]
fn a_change_keeps_the_rest_of_a_variable() {
    let mut model = read(
        r#"<node id="A" tags="t">
             <value val="1"><exp str="A"/></value>
             <custom/>
             <annotation x="1"><custom2/><comment>old</comment></annotation>
             <nodevisualsetting><rect x="1" y="2" width="9"/></nodevisualsetting>
           </node>
           <edge from="A" to="A" effects="1:positive"/>"#,
    );
    let mut a = model.variables()[0].clone();
    a.set_position(5, 6);
    a.set_annotation(Annotation::new().with_comment("new").expect("valid"));
    a.set_parameters([Parameter::new(1, ["A:A"]).expect("valid")]);
    model.set_variable(a).expect("it exists");
    check_writing(&model);

    let a = &model.variables()[0];
    assert_eq!(
        (a.position(), a.annotation().comment()),
        (Some((5, 6)), "new")
    );
    let written = model.to_string();
    for kept in [
        "tags=\"t\"",
        "<custom/>",
        "<custom2/>",
        "x=\"1\"",
        "width=\"9\"",
        "str=\"A\"",
    ] {
        assert!(written.contains(kept), "{kept}");
    }

    // A sign replaces the effects.
    let mut regulation = model.remove_edge(0).expect("it exists");
    regulation.set_sign(Some(Sign::Negative));
    assert_eq!(regulation.effects().count(), 0);
    assert_eq!(regulation.sign(), Some(Sign::Negative));
}

#[test]
fn removing_a_variable_removes_its_edges_and_initial_levels() {
    let mut model = model(&["A", "B", "C"]);
    for (source, target) in [("A", "B"), ("B", "C"), ("C", "A"), ("C", "C")] {
        model
            .add_edge(edge(source, target))
            .expect("the variables exist");
    }
    let state = InitialState::new("s", [("A", vec![1]), ("B", vec![0, 1])]).expect("valid");
    model
        .set_initial_states([state])
        .expect("the variables exist");

    assert_eq!(model.remove_variable("B"), Some(variable("B")));
    assert_eq!(model.remove_variable("B"), None);
    let ids: Vec<_> = model.edges().iter().filter_map(|e| e.id()).collect();
    assert_eq!(ids, ["C:A", "C:C"]);
    assert_eq!(model.find_variable("C").map(|v| v.id()), Some("C"));
    let state = model.initial_states().next().expect("it is kept");
    assert_eq!(state.levels().collect::<Vec<_>>(), [("A", [1].as_slice())]);
    check_writing(&model);

    assert_eq!(model.remove_edge(2), None);
    assert_eq!(model.remove_edge(0), Some(edge("C", "A")));
    assert_eq!(model.edges(), [edge("C", "C")]);
}

#[test]
fn changes_that_break_the_model_are_rejected() {
    let mut model = model(&["A"]);
    let original = model.clone();
    let id = || "X".to_owned();
    let duplicate = ModelError::DuplicateVariable { id: "A".to_owned() };
    let unknown = ModelError::UnknownVariable { id: id() };
    assert_eq!(model.add_variable(variable("A")), Err(duplicate));
    assert_eq!(model.set_variable(variable("X")), Err(unknown.clone()));
    assert_eq!(model.add_edge(edge("A", "X")), Err(unknown.clone()));
    assert_eq!(model.add_edge(edge("X", "A")), Err(unknown.clone()));
    let state = || [InitialState::new("s", [("X", vec![1])]).expect("valid")];
    assert_eq!(model.set_initial_states(state()), Err(unknown.clone()));
    assert_eq!(model.set_initial_input_states(state()), Err(unknown));
    assert_eq!(model, original);
}

#[test]
fn content_with_a_namespace_of_another_file_is_rejected() {
    let other: GinsimModel = "<gxl xmlns:p=\"urn:p\"><graph>\
        <node id=\"A\" p:x=\"1\"/><node id=\"B\"><p:y/></node>\
        <node id=\"C\" xmlns:q=\"urn:q\" xml:lang=\"en\"><q:y/></node>\
        <edge from=\"C\" to=\"C\" p:x=\"\"/></graph></gxl>"
        .parse()
        .expect("valid");
    let mut model = model(&["A"]);
    let error = ModelError::UndeclaredPrefix {
        prefix: "p".to_owned(),
    };
    let [a, b, c] = other.variables() else {
        panic!("expected three variables");
    };
    assert_eq!(model.set_variable(a.clone()), Err(error.clone()));
    assert_eq!(model.add_variable(b.clone()), Err(error.clone()));
    assert_eq!(model.add_variable(c.clone()), Ok(()));
    assert_eq!(model.add_edge(other.edges()[0].clone()), Err(error));
    check_writing(&model);
}

#[test]
fn invalid_parts_cannot_be_created() {
    for id in ["", "1a", "a b", "a:b", "-a", "é", "a;b"] {
        let expected = ModelError::InvalidId { id: id.to_owned() };
        assert_eq!(Variable::new(id), Err(expected.clone()));
        assert_eq!(Edge::new("A", id), Err(expected.clone()));
        assert_eq!(Edge::new(id, "A"), Err(expected));
    }
    let is_text_error = |error| matches!(error, Some(ModelError::InvalidText { .. }));
    for text in ["\0", "a\u{1}", "\u{FFFF}"] {
        assert!(is_text_error(variable("A").set_name(text).err()));
        assert!(is_text_error(Annotation::new().with_link(text).err()));
        assert!(is_text_error(Annotation::new().with_comment(text).err()));
        assert!(is_text_error(
            InitialState::new(text, [("A", vec![1])]).err()
        ));
    }
    for word in ["", "a b", "a\n"] {
        assert!(is_text_error(edge("A", "B").set_id(word).err()));
        assert!(is_text_error(Parameter::new(1, [word]).err()));
        assert!(is_text_error(
            InitialState::new("", [(word, vec![1])]).err()
        ));
    }
    assert!(is_text_error(
        InitialState::new("", [("A;1", vec![1])]).err()
    ));

    let empty = InitialState::new("", [("A", vec![])]).expect_err("no levels");
    assert_eq!(
        empty.to_string(),
        "the list of levels of a variable must not be empty"
    );
    let empty = ExpressionTerm::new(1, [""; 0]).expect_err("no expressions");
    assert_eq!(
        empty.to_string(),
        "the list of expressions must not be empty"
    );
    for text in ["", "A &", "A >= 1", "1", "A:", "A:x", "A | B:-1"] {
        let error = ExpressionTerm::new(1, ["A", text]).expect_err(text);
        assert!(
            matches!(error, ModelError::InvalidExpression { expression, .. }
            if expression == text)
        );
    }
}
