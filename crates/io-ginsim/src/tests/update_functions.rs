//! Tests of the meaning of expressions and parameters.

use super::{document, read};
use crate::{Expression, GinsimModel};

/// The regulators `A`, `B` and `C` of a variable `T` with the highest level 2:
///
/// - `A` has a separate edge for level 1, for level 2, and for the levels above;
/// - `B` has an edge without a level;
/// - `C` has an edge with effects from level 2.
///
/// `D` is not a regulator.
fn with_target(content: &str) -> GinsimModel {
    read(&format!(
        r#"<node id="A" maxvalue="4"/><node id="B" maxvalue="2"/><node id="C" maxvalue="3"/>
           <node id="D" maxvalue="2"/><node id="T" maxvalue="2" {content}</node>
           <edge id="A:T:7" from="A" to="T" minvalue="1" maxvalue="1" sign="positive"/>
           <edge id="A:T:1" from="A" to="T" minvalue="2" maxvalue="2" sign="negative"/>
           <edge id="A:T:3" from="A" to="T" minvalue="3" sign="positive"/>
           <edge id="B:T" from="B" to="T"/>
           <edge id="C:T" from="C" to="T" effects="3:positive 2:negative"/>
           <edge id="T:A" from="T" to="A" minvalue="2"/>"#
    ))
}

/// The terms of the update function of `T`, as text.
fn terms(content: &str) -> Vec<String> {
    let function = with_target(content).update_function("T").expect("valid");
    let function = function.expect("there is a function");
    function
        .terms()
        .iter()
        .map(|term| term.to_string())
        .collect()
}

/// The condition for one expression.
fn condition(expression: &str) -> String {
    let expression = expression.replace('&', "&amp;");
    let terms = terms(&format!(
        "><value val=\"1\"><exp str=\"{expression}\"/></value>"
    ));
    terms[0].strip_prefix("1: ").expect("one term").to_owned()
}

#[test]
fn a_level_after_a_colon_selects_an_edge() {
    for (reference, expected) in [
        ("A:1", "A >= 1 & A <= 1"),
        ("A:2", "A >= 2 & A <= 2"),
        ("A:3", "A >= 3"),
        ("B:1", "B >= 1"),
        // One edge with several effects is the same as several edges.
        ("C:2", "C >= 2 & C <= 2"),
        ("C:3", "C >= 3"),
    ] {
        assert_eq!(condition(reference), expected, "{reference}");
    }
    // The end of an identifier and edges to other variables do not matter.
    for reference in ["A:4", "A:7", "A:0", "C:1", "T:2", "D:2", "D", "T"] {
        let model = with_target(&format!(
            "><value val=\"1\"><exp str=\"{reference}\"/></value>"
        ));
        let error = model.update_function("T").expect_err("there is no edge");
        assert_eq!(error.first().code(), "unknown-edge", "{reference}");
    }
}

#[test]
fn an_edge_ends_where_the_next_one_begins() {
    let model = read(
        "<node id=\"A\" maxvalue=\"4\"><value val=\"1\"><exp str=\"A:1 | A:4\"/></value></node>\
         <edge from=\"A\" to=\"A\" minvalue=\"4\" maxvalue=\"4\"/>\
         <edge from=\"A\" to=\"A\"/><edge from=\"A\" to=\"A\" minvalue=\"3\"/>",
    );
    let function = model.update_function("A").expect("valid");
    let function = function.expect("a function");
    let expected = "1: A >= 1 & A <= 2 | A >= 4";
    assert_eq!(function.terms()[0].to_string(), expected);
}

#[test]
fn a_reference_without_a_level_starts_at_the_first_edge() {
    for (reference, expected) in [("A", "A >= 1"), ("B", "B >= 1"), ("C", "C >= 2")] {
        assert_eq!(condition(reference), expected, "{reference}");
    }
    let model = read(
        "<node id=\"A\"><value val=\"1\"><exp str=\"A\"/></value></node>\
         <edge from=\"A\" to=\"A\" minvalue=\"3\"/><edge from=\"A\" to=\"A\" minvalue=\"2\"/>",
    );
    let function = model
        .update_function("A")
        .expect("valid")
        .expect("a function");
    assert_eq!(function.terms()[0].to_string(), "1: A >= 2");
}

#[test]
fn operators_have_their_usual_priority() {
    for (expression, expected) in [
        ("B | C & !A", "B >= 1 | C >= 2 & !(A >= 1)"),
        ("(B|C)&A", "(B >= 1 | C >= 2) & A >= 1"),
        ("!(A:1 | !!B)", "!(A >= 1 & A <= 1 | !!(B >= 1))"),
        ("B & A:1 & C", "B >= 1 & A >= 1 & A <= 1 & C >= 2"),
    ] {
        assert_eq!(condition(expression), expected, "{expression}");
    }
}

#[test]
fn terms_are_ordered_by_level_and_expressions_are_alternatives() {
    let content = "><value val=\"0\"><exp str=\"C\"/></value>\
                   <value val=\"2\"><exp str=\"B\"/><exp str=\"A:3\"/></value>\
                   <value val=\"1\"><exp str=\"B\"/></value><value val=\"2\"><exp str=\"C\"/></value>";
    let expected = ["2: B >= 1 | A >= 3", "2: C >= 2", "1: B >= 1", "0: C >= 2"];
    assert_eq!(terms(content), expected);
}

#[test]
fn a_parameter_applies_when_no_other_edge_is_active() {
    for (interactions, expected) in [
        ("", "A <= 0 & B <= 0 & C <= 1"),
        // The only edge from a variable does not need its exact identifier.
        ("B:T C:T:3", "B >= 1 & C >= 3 & A <= 0"),
        // This is an identifier of an edge, and not a level.
        ("A:T:1", "A >= 2 & A <= 2 & B <= 0 & C <= 1"),
        // This is a level.
        ("A:T:2", "A >= 2 & A <= 2 & B <= 0 & C <= 1"),
        // Two edges of one regulator are never active together.
        ("A:T:1 A:T:3", "A >= 2 & A <= 2 & A >= 3 & B <= 0 & C <= 1"),
    ] {
        let content = format!("><parameter idActiveInteractions=\"{interactions}\" val=\"1\"/>");
        assert_eq!(
            terms(&content),
            [format!("1: {expected}")],
            "{interactions}"
        );
    }
}

#[test]
fn edges_that_begin_at_the_same_level_are_active_together() {
    let model = read(
        "<node id=\"A\"><parameter idActiveInteractions=\"x\" val=\"1\"/></node>\
         <edge id=\"x\" from=\"A\" to=\"A\"/><edge id=\"y\" from=\"A\" to=\"A\"/>",
    );
    let function = model.update_function("A").expect("valid");
    let function = function.expect("a function");
    assert_eq!(function.terms()[0].to_string(), "1: A >= 1");
}

#[test]
fn an_edge_can_be_found_by_its_ends_when_it_has_another_identifier() {
    let model = read(
        "<node id=\"A\"><parameter idActiveInteractions=\"A:A\" val=\"1\"/></node>\
         <edge id=\"A:A:1\" from=\"A\" to=\"A\" minvalue=\"0\" maxvalue=\"0\"/>",
    );
    let function = model
        .update_function("A")
        .expect("valid")
        .expect("a function");
    assert_eq!(function.terms()[0].to_string(), "1: A >= 0");
}

#[test]
fn the_base_level_is_a_parameter_without_interactions() {
    let model = |content: &str| {
        read(&format!(
            "<node id=\"A\" basevalue=\"1\">{content}</node><edge from=\"A\" to=\"A\"/>"
        ))
    };
    let function = model("")
        .update_function("A")
        .expect("valid")
        .expect("a function");
    assert_eq!(function.terms()[0].to_string(), "1: A <= 0");
    let explicit = model("<parameter val=\"1\"/>")
        .update_function("A")
        .expect("valid");
    let [first, second] = explicit.as_ref().expect("a function").terms() else {
        panic!("expected two terms");
    };
    assert_eq!(first, second);

    // Without edges, the condition always holds. An edge that is always active never does.
    let constant = read("<node id=\"A\" basevalue=\"1\"/>").update_function("A");
    let constant = constant.expect("valid").expect("a function");
    assert!(
        matches!(constant.terms()[0].condition(), Expression::Literal { text, .. } if text == "1")
    );
    assert_eq!(constant.evaluate(|_| 0), 1);
    let never = read("<node id=\"A\" basevalue=\"1\"/><edge from=\"A\" to=\"A\" minvalue=\"0\"/>");
    let never = never
        .update_function("A")
        .expect("valid")
        .expect("a function");
    assert_eq!(
        (never.terms()[0].to_string().as_str(), never.evaluate(|_| 0)),
        ("1: 0", 0)
    );
}

#[test]
fn the_value_is_the_highest_level_of_expressions_and_parameters() {
    let model = with_target(
        "basevalue=\"1\"><parameter idActiveInteractions=\"B:T\" val=\"2\"/>\
         <value val=\"2\"><exp str=\"A:2\"/></value><value val=\"1\"><exp str=\"B &amp; C\"/></value>",
    );
    let function = model
        .update_function("T")
        .expect("valid")
        .expect("a function");
    let value = |a, b, c| {
        function.evaluate(|variable| match variable {
            "A" => a,
            "B" => b,
            "C" => c,
            other => panic!("unexpected variable {other}"),
        })
    };
    for ((a, b, c), expected) in [
        ((0, 0, 0), 1), // the base level
        ((0, 1, 0), 2), // the parameter
        ((2, 1, 2), 2), // the first expression is higher than the second one
        ((3, 1, 2), 1), // the second expression
        ((3, 1, 1), 0), // nothing applies
        ((1, 0, 0), 0),
    ] {
        assert_eq!(value(a, b, c), expected, "{a} {b} {c}");
    }
}

#[test]
fn a_variable_without_rules_has_no_update_function() {
    let model = with_target("><value val=\"1\"/>");
    assert_eq!(model.update_function("T"), Ok(None));
    let functions: Vec<_> = model.update_functions().map(|(v, f)| (v.id(), f)).collect();
    let expected = ["A", "B", "C", "D", "T"].map(|id| (id, Ok(None)));
    assert_eq!(functions, expected);
    let error = model
        .update_function("X")
        .expect_err("there is no such variable");
    assert_eq!(error.first().code(), "unknown-variable");
}

#[test]
fn all_problems_of_an_update_function_are_reported() {
    let text = document(
        r#"<node id="A"/>
           <node id="T"><value val="1"><exp str="A &amp;"/><exp str="X | A:x"/>
             <exp str="X | A:2 | Y:1"/></value>
             <parameter val="1" idActiveInteractions="A:T"/>
             <parameter val="1" idActiveInteractions="A:T:2"/>
             <parameter val="1" idActiveInteractions="A:A"/>
             <parameter val="1" idActiveInteractions="A"/>
             <parameter val="1" idActiveInteractions="X:T:1"/>
             <parameter val="1" idActiveInteractions="A:T:x"/>
           </node>
           <edge id="e" from="A" to="T" minvalue="2" sign="positive"/>
           <edge id="A:T:2" from="A" to="T" minvalue="2" sign="negative"/>
           <edge id="A:T:2" from="A" to="T" minvalue="3" sign="negative"/>"#,
    );
    let model: GinsimModel = text.parse().expect("valid");
    let error = model.update_function("T").expect_err("there are problems");
    let codes: Vec<_> = error
        .diagnostics()
        .iter()
        .map(|d| (d.code(), d.position().column()))
        .collect();
    assert_eq!(
        codes,
        [
            ("unexpected-end-of-input", 4),
            ("invalid-reference", 5),
            ("unknown-variable", 1),
            ("ambiguous-reference", 5),
            ("unknown-variable", 11),
            ("ambiguous-reference", 1),
            ("ambiguous-reference", 1),
            ("unknown-edge", 1),
            ("unknown-edge", 1),
            ("unknown-edge", 1),
            ("unknown-edge", 1),
        ]
    );
    let message = error.diagnostics()[2].message();
    assert_eq!(
        message,
        "in the variable `T`: the model has no variable `X` (in `X | A:2 | Y:1`)"
    );
}

#[test]
fn large_inputs_are_accepted_or_rejected_quickly() {
    let with_expression = |expression: &str| {
        let text = document(&format!(
            "<node id=\"A\"><value val=\"1\"><exp str=\"{expression}\"/></value></node>\
             <edge from=\"A\" to=\"A\"/><edge from=\"A\" to=\"A\" minvalue=\"2\"/>"
        ));
        text.parse::<GinsimModel>()
            .expect("valid")
            .update_function("A")
    };
    let chain = with_expression(&vec!["A"; 100_000].join(" | "));
    let chain = chain.expect("valid").expect("a function");
    assert_eq!(chain.terms()[0].condition().children().count(), 100_000);

    // The condition for `A:1` is deeper than the reference.
    let depth = Expression::MAX_DEPTH;
    assert!(with_expression(&format!("{}A:1", "!".repeat(depth - 3))).is_ok());
    let error = with_expression(&format!("{}A:1", "!".repeat(depth - 1)));
    assert_eq!(
        error.expect_err("too deep").first().code(),
        "expression-too-deep"
    );
    assert!(with_expression(&"(".repeat(100_000)).is_err());

    // Messages do not repeat a long expression.
    let error = with_expression(&vec!["X"; 20_000].join("|")).expect_err("no variable `X`");
    let lengths = error.diagnostics().iter().map(|d| d.message().len());
    assert_eq!(
        (error.diagnostics().len(), lengths.max() < Some(200)),
        (20_000, true)
    );

    // The conditions of parameters contain every regulator.
    for (count, is_valid) in [(1_000, true), (1_500, false)] {
        let ids: Vec<_> = (0..count).map(|index| format!("V{index:05}")).collect();
        let nodes: String = ids
            .iter()
            .map(|id| format!("<node id=\"{id}\"/>"))
            .collect();
        let edges = ids
            .iter()
            .map(|id| format!("<edge from=\"{id}\" to=\"T\"/>"));
        let edges: String = edges.collect();
        let parameters = "<parameter val=\"1\"/>".repeat(count);
        let text = format!("{nodes}<node id=\"T\">{parameters}</node>{edges}");
        let model: GinsimModel = document(&text).parse().expect("valid");
        let result = model.update_function("T");
        assert_eq!(result.is_ok(), is_valid, "{count}");
        if let Err(error) = result {
            assert_eq!(error.first().code(), "too-many-parameters");
        }
    }
}
