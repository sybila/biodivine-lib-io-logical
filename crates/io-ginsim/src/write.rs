//! Writing a `.ginml` document and the archive around it.
//!
//! The writer regenerates the model document from the structured model and passes every other
//! archive entry through byte for byte, in the order the model keeps them. The output is
//! **deterministic**: the same model always gives the same bytes (fixed entry order, fixed zip
//! metadata — every entry is deflated, dated 1980-01-01, with Unix permissions `0644`).
//!
//! Two invariants hold on every written document:
//!
//! - the document type declaration, when the model carries one, is written exactly as the model
//!   holds it (the identifier the file wrote); a model built with [`GinsimModel::new`](crate::GinsimModel::new)
//!   declares the GINML 2.2 identifier of the local table. No writing path resolves a document
//!   type, fetches anything, or invents an identifier that is not one of the two sources above;
//! - every name that needs a namespace declaration gets one: the `xlink` prefix is bound to the
//!   XLink namespace, and a prefix the reader could not carry a binding for is bound to a reserved
//!   placeholder (see [`LOST_NAMESPACE_URI`]). The GINML format uses the `xlink` prefix and
//!   nothing else, so no document the GINsim software writes is affected by the placeholder.
//!
//! Whitespace between elements is the writer's own; the reader skips it, so it is not model
//! content. Text the model keeps — the text of a comment, the text runs inside ignored content —
//! is written character for character, with the XML escaping that makes it parse back to exactly
//! those characters.

use std::collections::BTreeSet;

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, System, ZipWriter};

use crate::dtd::DocumentType;
use crate::ignored::{IgnoredChild, IgnoredElement};
use crate::initial::InitialConditions;
use crate::types::*;

/// The namespace the GINML format binds the `xlink` prefix to.
const XLINK_NAMESPACE: &str = "http://www.w3.org/1999/xlink";

/// The reserved URI a namespace prefix the reader could not carry a binding for is bound to on
/// writing. The reader keeps prefixed names as `prefix:local` strings and drops the prefix
/// bindings of the document, so the URI of a prefix other than `xlink` is not recoverable; the
/// placeholder keeps the written document well formed and the name readable back exactly as the
/// model holds it. The GINML format uses only `xlink`, so this never fires on a GINsim document.
const LOST_NAMESPACE_URI: &str = "urn:biodivine:io-ginsim:lost-namespace:";

/// The XML declaration every written document starts with.
const XML_DECLARATION: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
"#;

/// Renders the model document of a model: the prolog, the `<gxl>` root with the graph and the
/// ignored elements beside it.
pub(crate) fn render_document(
    graph: &GinmlGraph,
    root_ignored: &[IgnoredElement],
    document_type: &DocumentType,
) -> String {
    let mut out = String::new();
    out.push_str(XML_DECLARATION);

    // The document type declaration, exactly as the model holds it.
    if let Some(system_id) = document_type.system_id() {
        out.push_str("<!DOCTYPE ");
        out.push_str(document_type.root_name());
        out.push_str(" SYSTEM \"");
        // The scanned identifier never contains a quote or a `>` (the scanner ends the declaration
        // at the first `>` and reads the identifier between quotes), so it goes between quotes
        // unchanged and scans back to the same string.
        out.push_str(system_id);
        out.push_str("\">\n");
    }

    // The namespace declarations the names below need, on the root element.
    let mut prefixes: BTreeSet<&str> = BTreeSet::new();
    collect_prefixes(graph, root_ignored, &mut prefixes);
    let mut root_attributes: Vec<(String, String)> = Vec::new();
    for prefix in prefixes {
        match prefix {
            // The `xml` prefix is predefined by the XML specification and needs no declaration;
            // `xmlns` cannot occur in a name at all.
            "xml" | "xmlns" => {}
            "xlink" => {
                root_attributes.push(("xmlns:xlink".to_string(), XLINK_NAMESPACE.to_string()))
            }
            other => root_attributes.push((
                format!("xmlns:{other}"),
                format!("{LOST_NAMESPACE_URI}{other}"),
            )),
        }
    }

    out.push_str("<gxl");
    for (name, value) in &root_attributes {
        out.push(' ');
        out.push_str(name);
        out.push_str("=\"");
        out.push_str(value);
        out.push('"');
    }
    out.push_str(">\n");

    render_graph(&mut out, graph);
    for ignored in root_ignored {
        out.push('\n');
        render_ignored(&mut out, ignored);
    }
    out.push_str("\n</gxl>\n");
    out
}

/// Writes the `initialState` entry of a model: the `<initialStates>` element with the states
/// and then the inputs, each one the `name` and `value` attributes the format holds. The entry
/// reads back as the conditions it was rendered from (see [`InitialConditions`]).
pub(crate) fn render_initial_states(conditions: &InitialConditions) -> String {
    let mut out = String::new();
    out.push_str(XML_DECLARATION);
    out.push_str("<initialStates>\n");
    for (state, element) in conditions
        .states
        .iter()
        .map(|state| (state, "initialState"))
        .chain(conditions.inputs.iter().map(|state| (state, "input")))
    {
        out.push_str("  <");
        out.push_str(element);
        if let Some(name) = &state.name {
            out.push_str(" name=\"");
            escape_attribute(&mut out, name);
            out.push('"');
        }
        out.push_str(" value=\"");
        escape_attribute(&mut out, &state.value);
        out.push_str("\"/>\n");
    }
    out.push_str("</initialStates>\n");
    out
}

/// Writes the zip archive: one entry per part, in order, with fixed metadata.
pub(crate) fn write_zip(entries: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut cursor = std::io::Cursor::new(Vec::new());
    {
        let mut writer = ZipWriter::new(&mut cursor);
        // Fixed metadata, so the same parts always give the same bytes.
        let options = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .last_modified_time(DateTime::default())
            .unix_permissions(0o644)
            .system(System::Unix);
        for (name, bytes) in entries {
            // The writer only ever sees an in-memory sink and the deflate method this crate
            // already reads archives with, so starting an entry cannot fail.
            writer
                .start_file(name.as_str(), options)
                .expect("an in-memory zip entry always starts");
            std::io::Write::write_all(&mut writer, bytes)
                .expect("writing to an in-memory zip cannot fail");
        }
        writer.finish().expect("an in-memory zip always finishes");
    }
    cursor.into_inner()
}

/// Collects every namespace prefix the names of the document need a declaration for.
fn collect_prefixes<'a>(
    graph: &'a GinmlGraph,
    root_ignored: &'a [IgnoredElement],
    prefixes: &mut BTreeSet<&'a str>,
) {
    for (name, _) in &graph.attributes {
        collect_prefix_of(name, prefixes);
    }
    for variable in &graph.variables {
        collect_element_names(&variable.attributes, &variable.ignored, prefixes);
        collect_annotations(&variable.annotations, prefixes);
    }
    for edge in &graph.edges {
        collect_element_names(&edge.attributes, &edge.ignored, prefixes);
        collect_annotations(&edge.annotations, prefixes);
    }
    for style in graph.node_styles.iter().chain(&graph.edge_styles) {
        for (name, _) in &style.attributes {
            collect_prefix_of(name, prefixes);
        }
    }
    collect_annotations(&graph.annotations, prefixes);
    for ignored in root_ignored {
        collect_ignored_names(ignored, prefixes);
    }
}

fn collect_annotations<'a>(annotations: &'a Annotations, prefixes: &mut BTreeSet<&'a str>) {
    for (name, _) in &annotations.attributes {
        collect_prefix_of(name, prefixes);
    }
    // The writer spells a link `xlink:href`.
    if !annotations.links.is_empty() {
        prefixes.insert("xlink");
    }
    for ignored in &annotations.ignored {
        collect_ignored_names(ignored, prefixes);
    }
}

fn collect_element_names<'a>(
    attributes: &'a [(String, String)],
    ignored: &'a [IgnoredElement],
    prefixes: &mut BTreeSet<&'a str>,
) {
    for (name, _) in attributes {
        collect_prefix_of(name, prefixes);
    }
    for element in ignored {
        collect_ignored_names(element, prefixes);
    }
}

fn collect_ignored_names<'a>(element: &'a IgnoredElement, prefixes: &mut BTreeSet<&'a str>) {
    collect_prefix_of(&element.name, prefixes);
    for (name, _) in &element.attributes {
        collect_prefix_of(name, prefixes);
    }
    for child in &element.children {
        if let IgnoredChild::Element(child) = child {
            collect_ignored_names(child, prefixes);
        }
    }
}

/// Adds the prefix of a possibly qualified name (`prefix:local` or `local`).
fn collect_prefix_of<'a>(name: &'a str, prefixes: &mut BTreeSet<&'a str>) {
    if let Some((prefix, _)) = name.split_once(':') {
        prefixes.insert(prefix);
    }
}

/// Writes one `<graph>` element. The children keep one fixed order — the styles, the variables,
/// the edges, the annotations, the ignored content — which is the order GINsim writes them in;
/// the reader keeps the kinds apart, so the document order between them is not model content.
fn render_graph(out: &mut String, graph: &GinmlGraph) {
    out.push_str("  <graph");
    write_attributes(out, &graph.attributes);
    out.push('>');
    out.push('\n');
    for style in &graph.node_styles {
        render_style(out, "nodestyle", style);
    }
    for style in &graph.edge_styles {
        render_style(out, "edgestyle", style);
    }
    for variable in &graph.variables {
        render_variable(out, variable);
    }
    for edge in &graph.edges {
        render_edge(out, edge);
    }
    if !graph.annotations.is_empty() {
        render_annotation(out, &graph.annotations);
    }
    for ignored in &graph.ignored {
        out.push('\n');
        render_ignored(out, ignored);
    }
    out.push_str("\n  </graph>");
}

/// Writes one `<node>` element: the parameter entries, the expression rules, the annotations,
/// the layout and the ignored content, in that order.
fn render_variable(out: &mut String, variable: &Variable) {
    out.push_str("\n    <node");
    write_attributes(out, &variable.attributes);
    out.push('>');
    for parameter in &variable.parameters {
        out.push_str("\n      <parameter");
        let level = parameter.value.to_string();
        out.push_str(&format!(" val=\"{level}\""));
        if let Some(interactions) = &parameter.active_interactions {
            out.push_str(" idActiveInteractions=\"");
            escape_attribute(out, interactions);
            out.push('"');
        }
        out.push_str("/>");
    }
    for term in &variable.terms {
        let level = term.level.to_string();
        out.push_str(&format!("\n      <value val=\"{level}\">"));
        for condition in &term.conditions {
            out.push_str("\n        <exp str=\"");
            escape_attribute(out, condition);
            out.push_str("\"/>");
        }
        out.push_str("\n      </value>");
    }
    if !variable.annotations.is_empty() {
        out.push_str("\n      ");
        render_annotation_body(out, &variable.annotations);
    }
    render_node_layout(out, &variable.layout);
    for ignored in &variable.ignored {
        out.push_str("\n      ");
        render_ignored(out, ignored);
    }
    out.push_str("\n    </node>");
}

/// Writes one `<edge>` element: the annotations, the layout and the ignored content.
fn render_edge(out: &mut String, edge: &Edge) {
    out.push_str("\n    <edge");
    write_attributes(out, &edge.attributes);
    out.push('>');
    if !edge.annotations.is_empty() {
        out.push_str("\n      ");
        render_annotation_body(out, &edge.annotations);
    }
    render_edge_layout(out, &edge.layout);
    for ignored in &edge.ignored {
        out.push_str("\n      ");
        render_ignored(out, ignored);
    }
    out.push_str("\n    </edge>");
}

/// Writes one `<annotation>` element: the link list, the comment and the ignored content.
fn render_annotation(out: &mut String, annotations: &Annotations) {
    out.push_str("\n    ");
    render_annotation_body(out, annotations);
}

fn render_annotation_body(out: &mut String, annotations: &Annotations) {
    out.push_str("<annotation");
    write_attributes(out, &annotations.attributes);
    out.push('>');
    if !annotations.links.is_empty() {
        out.push_str("\n        <linklist>");
        for link in &annotations.links {
            out.push_str("\n          <link xlink:href=\"");
            escape_attribute(out, link);
            out.push_str("\"/>");
        }
        out.push_str("\n        </linklist>");
    }
    if let Some(comment) = &annotations.comment {
        out.push_str("\n        <comment>");
        escape_text(out, comment);
        out.push_str("</comment>");
    }
    for ignored in &annotations.ignored {
        out.push_str("\n        ");
        render_ignored(out, ignored);
    }
    out.push_str("\n      </annotation>");
}

/// Writes one `<nodestyle>` or `<edgestyle>` element.
fn render_style(out: &mut String, name: &str, style: &Style) {
    out.push_str("\n    <");
    out.push_str(name);
    write_attributes(out, &style.attributes);
    out.push_str("/>");
}

/// Writes the `<nodevisualsetting>` of a node, in the shape of the layout. An empty layout has
/// nothing to write and no element (the reader cannot tell an empty element from an absent one).
fn render_node_layout(out: &mut String, layout: &NodeLayout) {
    match layout.kind() {
        NodeLayoutKind::Empty => {}
        NodeLayoutKind::Attributed => {
            out.push_str("\n      <nodevisualsetting");
            write_attributes(out, &layout.attributes);
            out.push_str("/>");
        }
        NodeLayoutKind::Rect => render_shaped_node_layout(out, "rect", &layout.attributes),
        NodeLayoutKind::Ellipse => render_shaped_node_layout(out, "ellipse", &layout.attributes),
        NodeLayoutKind::Point => render_shaped_node_layout(out, "point", &layout.attributes),
    }
}

fn render_shaped_node_layout(out: &mut String, shape: &str, attributes: &[(String, String)]) {
    out.push_str("\n      <nodevisualsetting>\n        <");
    out.push_str(shape);
    write_attributes(out, attributes);
    out.push_str("/>\n      </nodevisualsetting>");
}

/// Writes the `<edgevisualsetting>` of an edge, in the shape of the layout.
fn render_edge_layout(out: &mut String, layout: &EdgeLayout) {
    match layout.kind() {
        EdgeLayoutKind::Empty => {}
        EdgeLayoutKind::Attributed => {
            out.push_str("\n      <edgevisualsetting");
            write_attributes(out, &layout.attributes);
            out.push_str("/>");
        }
        EdgeLayoutKind::Polyline => {
            out.push_str("\n      <edgevisualsetting>\n        <polyline");
            write_attributes(out, &layout.attributes);
            out.push_str("/>\n      </edgevisualsetting>");
        }
    }
}

/// Writes an ignored element exactly as the model holds it: no whitespace is added inside it,
/// because its text children are model content and would not scan back the same.
fn render_ignored(out: &mut String, element: &IgnoredElement) {
    out.push('<');
    out.push_str(element.name());
    write_attributes(out, element.attributes());
    if element.children().is_empty() {
        out.push_str("/>");
        return;
    }
    out.push('>');
    for child in element.children() {
        match child {
            IgnoredChild::Element(child) => render_ignored(out, child),
            IgnoredChild::Text(text) => escape_text(out, text),
        }
    }
    out.push_str("</");
    out.push_str(element.name());
    out.push('>');
}

/// Writes attribute pairs as ` name="value"` with the value escaped.
fn write_attributes(out: &mut String, attributes: &[(String, String)]) {
    for (name, value) in attributes {
        out.push(' ');
        out.push_str(name);
        out.push_str("=\"");
        escape_attribute(out, value);
        out.push('"');
    }
}

/// Escapes a value for a double-quoted attribute: the markup characters, and the whitespace
/// characters XML would normalise to a space, as character references (which survive parsing
/// unchanged, so the value reads back exactly as the model holds it).
fn escape_attribute(out: &mut String, value: &str) {
    for c in value.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' => out.push_str("&#9;"),
            '\n' => out.push_str("&#10;"),
            '\r' => out.push_str("&#13;"),
            other => out.push(other),
        }
    }
}

/// Escapes a value for element text: the markup characters, and a carriage return (which XML
/// normalises to a line feed in text) as a character reference.
fn escape_text(out: &mut String, value: &str) {
    for c in value.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\r' => out.push_str("&#13;"),
            other => out.push(other),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attribute_escaping_survives_the_xml_normalisation() {
        let mut out = String::new();
        escape_attribute(&mut out, "a & b < c > d \" e \t f \n g \r h");
        assert_eq!(
            out,
            "a &amp; b &lt; c &gt; d &quot; e &#9; f &#10; g &#13; h"
        );
    }

    #[test]
    fn text_escaping_keeps_the_text_characters() {
        let mut out = String::new();
        escape_text(&mut out, "a & b < c > d\r\ne");
        assert_eq!(out, "a &amp; b &lt; c &gt; d&#13;\ne");
    }

    #[test]
    fn prefixes_of_names_are_collected_without_doubles() {
        let mut prefixes = BTreeSet::new();
        collect_prefix_of("xlink:href", &mut prefixes);
        collect_prefix_of("id", &mut prefixes);
        collect_prefix_of("xlink:type", &mut prefixes);
        collect_prefix_of("xml:space", &mut prefixes);
        let collected: Vec<&str> = prefixes.into_iter().collect();
        assert_eq!(collected, ["xlink", "xml"]);
    }
}
