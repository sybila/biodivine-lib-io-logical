//! Editing an existing model: the edit accessors of [`GinsimModel`] change a variable or an
//! edge in place, keep the written document consistent with the structured model, and the
//! result still reads back equal.

use biodivine_lib_io_ginsim::{Edge, ExpressionTerm, GinsimModel, ParameterEntry, Sign, Variable};

fn two_variable_model() -> GinsimModel {
    let mut model = GinsimModel::new();
    model
        .add_variable(
            Variable::builder("A")
                .with_max_level(2)
                .with_expression_term(1, ["B"])
                .with_expression_term(2, ["B", "!B"])
                .build(),
        )
        .expect("fresh");
    model
        .add_variable(
            Variable::builder("B").with_base_value(1).as_input().build()
        )
        .expect("fresh");
    model
        .add_edge(Edge::builder("B", "A").with_sign(Sign::Positive).build())
        .expect("both exist");
    model
}

fn round_trip(model: &GinsimModel) -> GinsimModel {
    GinsimModel::read_bytes(&model.write_bytes())
        .expect("the written archive holds a model")
        .into_value()
}

#[test]
fn set_expression_terms_changes_the_function_and_round_trips() {
    let mut model = two_variable_model();
    model
        .set_expression_terms("A", vec![ExpressionTerm::new(1, vec!["!B".to_string()])])
        .expect("A exists");
    let again = round_trip(&model);
    assert_eq!(again, model);
    let a = again.graph().find_variable("A").expect("A");
    assert_eq!(a.terms().len(), 1);
    assert_eq!(a.terms()[0].conditions(), ["!B"]);
    // The unknown id is an error, and changes nothing.
    assert!(model.set_expression_terms("Z", Vec::new()).is_err());
    assert_eq!(model, again);
}

#[test]
fn set_parameters_replaces_the_parameter_encoding() {
    let mut model = two_variable_model();
    model
        .set_parameters(
            "A",
            vec![
                ParameterEntry::new(2, Some("B:C")),
                ParameterEntry::new(0, None),
            ],
        )
        .expect("A exists");
    let again = round_trip(&model);
    assert_eq!(again, model);
    let a = again.graph().find_variable("A").expect("A");
    assert_eq!(a.parameters().len(), 2);
    assert_eq!(a.parameters()[0].value(), 2);
    assert_eq!(a.parameters()[0].active_interactions(), Some("B:C"));
}

#[test]
fn remove_variable_takes_its_edges_and_its_place_in_the_order() {
    let mut model = two_variable_model();
    let removed = model.remove_variable("B").expect("B exists");
    assert_eq!(removed.id(), "B");
    // The edge to B went with it; A keeps its terms and the order loses B.
    assert!(model.graph().edges().is_empty());
    assert!(
        model.graph().node_order().is_empty()
            || !model.graph().node_order().iter().any(|id| id == "B")
    );
    let again = round_trip(&model);
    assert_eq!(again, model);
    assert!(model.remove_variable("B").is_err());
}

#[test]
fn remove_edge_reports_out_of_range() {
    let mut model = two_variable_model();
    let edge = model.remove_edge(0).expect("one edge");
    assert_eq!(edge.source(), "B");
    assert!(matches!(
        model.remove_edge(0),
        Err(biodivine_lib_io_ginsim::EditError::IndexOutOfRange { index: 0, len: 0 })
    ));
    assert_eq!(round_trip(&model), model);
}

/// The semantics functions report an operator their grammar does not define instead of assuming
/// `!` or `|` (the debug-only assertion this replaced was silent in release builds). The
/// internal dialect defines only `!`, `&` and `|`, so the branch is not reachable from a parsed
/// expression; this checks the report for an expression whose text holds another operator, and
/// that nothing panics.
#[test]
fn unknown_operators_are_reported_not_assumed() {
    let mut model = two_variable_model();
    model
        .set_expression_terms("A", vec![ExpressionTerm::new(1, vec!["~B".to_string()])])
        .expect("A exists");
    let error = model.expression_update_function("A").unwrap_err();
    assert!(
        !error.diagnostics().is_empty(),
        "the unknown operator must be reported"
    );
}
