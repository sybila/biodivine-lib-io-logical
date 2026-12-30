//! Tests of the diagnostics for files with problems.

use super::{codes, document};
use crate::{GinsimModel, ReadError, Severity};

#[test]
fn documents_that_are_not_models_are_errors() {
    let deep = |depth: usize| document(&format!("{}{}", "<a>".repeat(depth), "</a>".repeat(depth)));
    for (text, code) in [
        ("", "invalid-xml"),
        ("A, B", "invalid-xml"),
        ("<gxl>", "invalid-xml"),
        ("<gxl><graph a=\"&unknown;\"/></gxl>", "invalid-xml"),
        ("<sbml/>", "invalid-document"),
        ("<sbml><graph/></sbml>", "invalid-document"),
        ("<gxl/>", "invalid-document"),
        (
            "<gxl><graph class=\"dynamical\"/></gxl>",
            "invalid-document",
        ),
        (&deep(120), "document-too-deep"),
        (&deep(100_000), "document-too-deep"),
        (&"<a>".repeat(100_000), "document-too-deep"),
    ] {
        let expected = (Some(Severity::Error), vec![code.to_owned()]);
        let start: String = text.chars().take(60).collect();
        assert_eq!(codes(GinsimModel::parse(text)), expected, "{start}");
    }
    assert_eq!(
        codes(GinsimModel::read_bytes(b"<gxl a=\"\xFF\"/>")).1,
        ["invalid-xml"]
    );
}

#[test]
fn text_that_looks_like_nested_elements_is_not_too_deep() {
    let many = "<a>".repeat(200);
    let graph = format!(
        "<!-- {many} --><?p {many}?><b><![CDATA[{many}]]></b><c a='\">' b=\"/>'\"/>{}",
        "<d a=\">\"/>".repeat(200)
    );
    assert!(GinsimModel::parse(&document(&graph)).is_ok());
}

#[test]
fn all_errors_of_a_document_are_reported_together() {
    let text = document(
        r#"<node/><node id=""/><node id="a b"/><node id="A"/><node id="A"/>
           <edge from="A"/><edge to="A"/><edge from="A" to="X"/><edge from="Y" to="A"/>"#,
    );
    let error = GinsimModel::parse(&text).expect_err("the document has problems");
    let messages: Vec<_> = error
        .diagnostics()
        .iter()
        .map(|d| format!("{}: {}", d.code(), d.message()))
        .collect();
    let no_id = "invalid-document: expected a node with an identifier without spaces, found";
    let no_end = "invalid-document: the edge `` needs the attributes `from` and `to`";
    assert_eq!(
        messages,
        [
            &format!("{no_id} ``"),
            &format!("{no_id} ``"),
            &format!("{no_id} `a b`"),
            "duplicate-variable: the model already has a variable `A`",
            no_end,
            no_end,
            "unknown-variable: the edge from `A` to `X` is not valid: the model has no variable `X`",
            "unknown-variable: the edge from `Y` to `A` is not valid: the model has no variable `Y`",
        ]
    );
}

#[test]
fn an_empty_link_is_ignored_without_a_warning() {
    for attribute in ["href", "xlink:href"] {
        let links = format!("<link {attribute}=\"\"/><link {attribute}=\"x:1\"/>");
        let graph = format!("<annotation><linklist>{links}</linklist></annotation>");
        let parsed = GinsimModel::parse(&document(&graph)).expect("valid");
        assert_eq!(parsed.warnings(), []);
        assert_eq!(parsed.value().annotation().links(), ["x:1"]);
    }
}

#[test]
fn invalid_values_are_warnings_and_are_kept() {
    for (graph, code) in [
        ("<node id=\"A\" maxvalue=\"x\"/>", "invalid-level"),
        ("<node id=\"A\" maxvalue=\"-1\"/>", "invalid-level"),
        ("<node id=\"A\" basevalue=\"\"/>", "invalid-level"),
        (
            "<node id=\"A\"><parameter val=\"4294967296\"/></node>",
            "invalid-level",
        ),
        (
            "<node id=\"A\"><value val=\"1.5\"/></node>",
            "invalid-level",
        ),
        (
            "<node id=\"A\"><value val=\"1\"><exp/></value></node>",
            "invalid-expression",
        ),
        (
            "<node id=\"A\"><value val=\"1\"><exp str=\" \"/></value></node>",
            "invalid-expression",
        ),
        (
            "<node id=\"A\"><annotation><linklist><link/></linklist></annotation></node>",
            "invalid-link",
        ),
        (
            "<annotation><linklist><link/></linklist></annotation>",
            "invalid-link",
        ),
        ("<node id=\"1\"/>", "invalid-id"),
        (
            "<node id=\"A\"/><edge from=\"A\" to=\"A\" minvalue=\"a\"/>",
            "invalid-level",
        ),
        (
            "<node id=\"A\"/><edge from=\"A\" to=\"A\" maxvalue=\"a\"/>",
            "invalid-level",
        ),
        (
            "<node id=\"A\"/><edge from=\"A\" to=\"A\" sign=\"up\"/>",
            "invalid-sign",
        ),
        (
            "<node id=\"A\"/><edge from=\"A\" to=\"A\" effects=\"1:positive 2\"/>",
            "invalid-effect",
        ),
        (
            "<node id=\"A\"/><edge from=\"A\" to=\"A\" effects=\"1:up\"/>",
            "invalid-effect",
        ),
    ] {
        let parsed = GinsimModel::parse(&document(graph)).expect("only warnings");
        super::check_writing(parsed.value());
        let expected = (Some(Severity::Warning), vec![code.to_owned()]);
        assert_eq!(codes(Ok(parsed)), expected, "{graph}");
    }
}

#[test]
fn values_that_are_ignored_have_their_defaults() {
    let text = document(
        "<node id=\"A\" maxvalue=\"x\" basevalue=\"x\"><parameter/><value><exp/><exp str=\"\"/></value></node>\
         <edge from=\"A\" to=\"A\" minvalue=\"x\" sign=\"x\" effects=\"x 2:dual\"/>",
    );
    let model: GinsimModel = text.parse().expect("only warnings");
    let (variable, edge) = (&model.variables()[0], &model.edges()[0]);
    assert_eq!((variable.max_level(), variable.base_level()), (1, None));
    assert_eq!(
        variable.parameters().map(|p| p.level()).collect::<Vec<_>>(),
        [0]
    );
    assert_eq!(variable.expression_terms().count(), 0);
    assert_eq!(
        (edge.min_level(), edge.sign(), edge.effects().count()),
        (None, None, 1)
    );
}

#[test]
fn only_the_first_graph_is_used() {
    let text = "<gxl><graph id=\"a\"><node id=\"A\"/></graph><graph id=\"b\"/></gxl>";
    let parsed = GinsimModel::parse(text).expect("only warnings");
    assert_eq!(parsed.warnings()[0].code(), "multiple-graphs");
    let model = parsed.value();
    assert_eq!((model.id(), model.variables().len()), (Some("a"), 1));
    assert_eq!(
        model
            .unknown_elements()
            .next()
            .and_then(|e| e.attribute("id")),
        Some("b")
    );
    super::check_writing(model);
}

#[test]
fn a_file_that_cannot_be_read_is_an_error() {
    let missing = GinsimModel::read_path("this/file/does/not/exist.zginml");
    assert!(matches!(missing, Err(ReadError::Io(_))));
    // This file exists, but it is not a model.
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml");
    let error = GinsimModel::read_path(path).expect_err("not a model");
    assert!(matches!(&error, ReadError::Parse(e) if e.first().code() == "invalid-xml"));
    assert!(error.to_string().contains("not valid XML"));
}
