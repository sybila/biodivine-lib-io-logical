//! Reading the `.ginml` document of the archive: the walk from the XML tree to the structured
//! model, the document type declaration of the document, and the diagnostics of the walk.
//!
//! The walk is hand-written and total: every element of the document is either read into the
//! model or kept as ignored content, every attribute of every element is kept as written, and
//! every problem it meets becomes a diagnostic — an error for the problems that make the model
//! unkeyable (a node without an id, an edge without endpoints, a document without a graph), a
//! warning for the problems that leave the model intact (a level that is not a number, a sign the
//! format does not define, an expression without its text). The walk descends through ignored
//! content at most [`ReadOptions::with_max_document_depth`] levels, and the elements it reads
//! into the model have the fixed depth of the format, so a hostile document cannot drive it into
//! unbounded recursion.

use biodivine_lib_io_core::{Diagnostic, ParseError, Position, Severity, Span};
use biodivine_lib_xml_dom::{Document, Element};

use crate::dtd::{self, DocumentType};
use crate::ignored::{IgnoredChild, IgnoredElement};
use crate::options::ReadOptions;
use crate::types::*;

/// The name of the root element the format requires.
const GXL_ROOT: &str = "gxl";

/// The result of walking a `.ginml` document.
pub(crate) struct DocumentWalk {
    /// The graph the document holds.
    pub graph: GinmlGraph,
    /// The elements of the root that are not the graph, kept as ignored content.
    pub root_ignored: Vec<IgnoredElement>,
    /// The document type declaration the document carried, and how it resolved.
    pub document_type: DocumentType,
    /// The warnings of the walk, in the order they were found.
    pub warnings: Vec<Diagnostic>,
}

/// Reads the `.ginml` document `text` (one archive entry, decoded).
///
/// Fails with a [`ParseError`] holding every problem of the document that makes a model
/// impossible; the warnings of the problems that do not are carried by the result.
pub(crate) fn read_document(
    text: &str,
    entry_name: &str,
    options: &ReadOptions,
) -> Result<DocumentWalk, ParseError> {
    let mut warnings = Vec::new();
    let mut errors = Vec::new();

    let document_type = read_document_type(text, entry_name, options, &mut warnings, &mut errors);

    let document = match Document::parse_string(text) {
        Ok(document) => document,
        Err(e) => {
            errors.push(error(
                "invalid-xml",
                &format!("the model document `{entry_name}` is not well-formed XML: {e}"),
            ));
            return Err(fail(errors));
        }
    };
    let Some(root) = document.root() else {
        errors.push(error(
            "invalid-document",
            &format!(
                "the model document `{entry_name}` holds no root element; the format requires one \
                 `<gxl>` element"
            ),
        ));
        return Err(fail(errors));
    };
    if root.local_name() != GXL_ROOT {
        errors.push(error(
            "invalid-document",
            &format!(
                "the root element of the model document `{entry_name}` is `<{}>`; the format \
                 requires `<gxl>`",
                root.local_name()
            ),
        ));
        return Err(fail(errors));
    }

    // The children of `<gxl>`: the graph, and anything else beside it.
    let mut root_ignored = Vec::new();
    let mut graph_element: Option<Element> = None;
    for child in root.children() {
        let Some(child) = child.as_element() else {
            continue;
        };
        if child.local_name() == "graph" {
            if graph_element.is_some() {
                warnings.push(Diagnostic::new(
                    "multiple-graph-documents",
                    Severity::Warning,
                    Span::new(0, 0),
                    Position::new(1, 1),
                    format!(
                        "the model document `{entry_name}` holds more than one `<graph>` element; \
                         the model reads the first and keeps the rest as ignored content"
                    ),
                ));
                root_ignored.push(ignored_element(&child, options));
            } else {
                graph_element = Some(child);
            }
        } else {
            root_ignored.push(ignored_element(&child, options));
        }
    }
    let Some(graph_element) = graph_element else {
        errors.push(error(
            "missing-model-document",
            &format!(
                "the model document `{entry_name}` holds no `<graph>` element; a GINsim model \
                 requires one"
            ),
        ));
        return Err(fail(errors));
    };

    let mut walk = Walk {
        entry_name,
        options,
        warnings,
        errors,
    };
    let graph = walk_graph(&graph_element, &mut walk);
    let Walk {
        warnings, errors, ..
    } = walk;

    if !errors.is_empty() {
        return Err(fail(errors));
    }

    Ok(DocumentWalk {
        graph,
        root_ignored,
        document_type,
        warnings,
    })
}

/// Reads and resolves the document type declaration of the document text.
///
/// The declaration is resolved through the resolver of the options — a local table by default —
/// and never fetched: an identifier the resolver refuses becomes the warning
/// `unresolvable-document-type` and the reading continues without it.
fn read_document_type(
    text: &str,
    entry_name: &str,
    options: &ReadOptions,
    warnings: &mut Vec<Diagnostic>,
    errors: &mut Vec<Diagnostic>,
) -> DocumentType {
    match dtd::scan_doctype(text) {
        dtd::ScanResult::Absent => DocumentType::new(GXL_ROOT, None, None),
        dtd::ScanResult::Malformed(range) => {
            let start = range.start.min(text.len());
            let end = range.end.min(text.len());
            let detail = &text[start..end];
            errors.push(Diagnostic::new(
                "invalid-document-type",
                Severity::Error,
                Span::new(start, end),
                Position::new(1, 1),
                format!(
                    "the document type declaration of `{entry_name}` is not readable: {detail}"
                ),
            ));
            DocumentType::new(GXL_ROOT, None, None)
        }
        dtd::ScanResult::Found(scanned) => {
            let resolution = scanned.system_id.as_deref().and_then(|system_id| {
                let resolved = options.dtd_resolver().resolve(system_id);
                if resolved.is_none() {
                    warnings.push(Diagnostic::new(
                        "unresolvable-document-type",
                        Severity::Warning,
                        Span::new(scanned.span.start, scanned.span.end),
                        Position::new(1, 1),
                        format!(
                            "the document type declaration of `{entry_name}` names `{system_id}`, \
                             which the local table of document types does not hold; the reading \
                             continues without it (a document type is never fetched)"
                        ),
                    ));
                }
                resolved
            });
            DocumentType::new(scanned.root_name, scanned.system_id, resolution)
        }
    }
}

/// The shared state of one document walk: the diagnostics it collects.
struct Walk<'a> {
    entry_name: &'a str,
    options: &'a ReadOptions,
    warnings: Vec<Diagnostic>,
    errors: Vec<Diagnostic>,
}

impl Walk<'_> {
    fn error(&mut self, code: &str, message: impl Into<String>) {
        self.errors.push(Diagnostic::new(
            code,
            Severity::Error,
            Span::new(0, 0),
            Position::new(1, 1),
            message.into(),
        ));
    }

    fn warning(&mut self, code: &str, message: impl Into<String>) {
        self.warnings.push(Diagnostic::new(
            code,
            Severity::Warning,
            Span::new(0, 0),
            Position::new(1, 1),
            message.into(),
        ));
    }
}

/// Walks one `<graph>` element.
fn walk_graph(element: &Element, walk: &mut Walk) -> GinmlGraph {
    let attributes = attributes_of(element);
    let Some(id) = find_attr(&attributes, "id") else {
        walk.error(
            "invalid-document",
            format!(
                "the `<graph>` element of `{}` holds no `id` attribute; the format requires one",
                walk.entry_name
            ),
        );
        return GinmlGraph {
            id: String::new(),
            class: None,
            node_order: Vec::new(),
            variables: Vec::new(),
            edges: Vec::new(),
            node_styles: Vec::new(),
            edge_styles: Vec::new(),
            annotations: Annotations::default(),
            attributes: Vec::new(),
            ignored: Vec::new(),
        };
    };
    let id = id.to_string();
    let class = find_attr(&attributes, "class").map(str::to_string);
    let node_order = find_attr(&attributes, "nodeorder")
        .map(|order| order.split_whitespace().map(str::to_string).collect())
        .unwrap_or_default();

    let mut variables = Vec::new();
    let mut edges = Vec::new();
    let mut node_styles = Vec::new();
    let mut edge_styles = Vec::new();
    let mut annotations = Annotations::default();
    let mut ignored = Vec::new();

    for child in element.children() {
        let Some(child) = child.as_element() else {
            continue;
        };
        match child.local_name().as_ref() {
            "node" => variables.push(walk_variable(&child, walk)),
            "edge" => edges.push(walk_edge(&child, walk)),
            "nodestyle" => node_styles.push(walk_style(&child, walk)),
            "edgestyle" => edge_styles.push(walk_style(&child, walk)),
            "annotation" => annotations = walk_annotations(&child, walk),
            _ => ignored.push(ignored_element(&child, walk.options)),
        }
    }

    GinmlGraph {
        id,
        class,
        node_order,
        variables,
        edges,
        node_styles,
        edge_styles,
        annotations,
        attributes,
        ignored,
    }
}

/// Walks one `<node>` element. A node without an id is reported and kept with an empty one, so
/// that the rest of the document is still read.
fn walk_variable(element: &Element, walk: &mut Walk) -> Variable {
    let attributes = attributes_of(element);
    let id = match find_attr(&attributes, "id") {
        Some(id) => id.to_string(),
        None => {
            walk.error(
                "invalid-document",
                format!(
                    "a `<node>` element of `{}` holds no `id` attribute; the format requires one",
                    walk.entry_name
                ),
            );
            String::new()
        }
    };
    let name = find_attr(&attributes, "name").map(str::to_string);
    let (max_level, level_warning) = read_level(&attributes, "maxvalue", 1);
    if let Some(message) = level_warning {
        walk.warning("invalid-level", message);
    }
    let (base_value, base_warning) = read_optional_level(&attributes, "basevalue");
    if let Some(message) = base_warning {
        walk.warning("invalid-level", message);
    }
    let is_input = find_attr(&attributes, "input") == Some("true");

    let mut parameters = Vec::new();
    let mut terms = Vec::new();
    let mut annotations = Annotations::default();
    let mut layout = NodeLayout {
        kind: NodeLayoutKind::Empty,
        attributes: Vec::new(),
    };
    let mut ignored = Vec::new();

    for child in element.children() {
        let Some(child) = child.as_element() else {
            continue;
        };
        match child.local_name().as_ref() {
            "parameter" => parameters.push(walk_parameter(&child, walk, &mut ignored)),
            "value" => terms.extend(walk_value(&child, walk, &mut ignored)),
            "annotation" => annotations = walk_annotations(&child, walk),
            "nodevisualsetting" => layout = walk_node_layout(&child),
            _ => ignored.push(ignored_element(&child, walk.options)),
        }
    }

    Variable {
        id,
        name,
        max_level,
        base_value,
        is_input,
        parameters,
        terms,
        annotations,
        layout,
        attributes,
        ignored,
    }
}

/// Walks one `<parameter>` element. The format gives it no children; anything it holds is kept
/// as ignored content of the node.
fn walk_parameter(
    element: &Element,
    walk: &mut Walk,
    ignored: &mut Vec<IgnoredElement>,
) -> ParameterEntry {
    let attributes = attributes_of(element);
    let (value, warning) = read_level(&attributes, "val", 0);
    if let Some(message) = warning {
        walk.warning("invalid-level", message);
    }
    for child in element.children() {
        if let Some(child) = child.as_element() {
            ignored.push(ignored_element(&child, walk.options));
        }
    }
    ParameterEntry {
        active_interactions: find_attr(&attributes, "idActiveInteractions").map(str::to_string),
        value,
    }
}

/// Walks one `<value>` element: one level of the expression-based update function. The format
/// allows more than one expression per level; the model keeps them all, as the conditions of the
/// one term the element defines.
fn walk_value(
    element: &Element,
    walk: &mut Walk,
    ignored: &mut Vec<IgnoredElement>,
) -> Vec<ExpressionTerm> {
    let attributes = attributes_of(element);
    let (level, warning) = read_level(&attributes, "val", 0);
    if let Some(message) = warning {
        walk.warning("invalid-level", message);
    }
    let mut conditions = Vec::new();
    for child in element.children() {
        let Some(child) = child.as_element() else {
            continue;
        };
        if child.local_name() != "exp" {
            // The format gives `<value>` only `<exp>` children; anything else is kept as
            // ignored content of the node.
            ignored.push(ignored_element(&child, walk.options));
            continue;
        }
        let child_attributes = attributes_of(&child);
        match find_attr(&child_attributes, "str") {
            Some(condition) => conditions.push(condition.to_string()),
            None => walk.warning(
                "invalid-expression-term",
                format!(
                    "an `<exp>` element of a `<value>` of `{}` holds no `str` attribute; the term \
                     is kept without that expression",
                    walk.entry_name
                ),
            ),
        }
    }
    if conditions.is_empty() {
        return Vec::new();
    }
    vec![ExpressionTerm { level, conditions }]
}

/// Walks one `<edge>` element. An edge without endpoints is reported and kept with empty ones,
/// so that the rest of the document is still read.
fn walk_edge(element: &Element, walk: &mut Walk) -> Edge {
    let attributes = attributes_of(element);
    let source = find_attr(&attributes, "from").map(str::to_string);
    let target = find_attr(&attributes, "to").map(str::to_string);
    if source.is_none() || target.is_none() {
        walk.error(
            "invalid-document",
            format!(
                "an `<edge>` element of `{}` holds no `from` or no `to` attribute; the format \
                 requires both",
                walk.entry_name
            ),
        );
    }
    let id = find_attr(&attributes, "id").map(str::to_string);
    let (min_value, min_warning) = read_optional_level(&attributes, "minvalue");
    if let Some(message) = min_warning {
        walk.warning("invalid-level", message);
    }
    let (max_value, max_warning) = read_optional_level(&attributes, "maxvalue");
    if let Some(message) = max_warning {
        walk.warning("invalid-level", message);
    }
    let sign = match find_attr(&attributes, "sign") {
        Some(sign_text) => match Sign::parse(sign_text) {
            Some(sign) => Some(sign),
            None => {
                walk.warning(
                    "invalid-sign",
                    format!(
                        "the `sign` attribute `{sign_text}` of an `<edge>` of `{}` is not one of \
                         positive, negative, dual, unknown; the edge is kept without a sign",
                        walk.entry_name
                    ),
                );
                None
            }
        },
        None => None,
    };
    let effects = match find_attr(&attributes, "effects") {
        Some(effects) => read_effects(effects, walk),
        None => Vec::new(),
    };

    let mut annotations = Annotations::default();
    let mut layout = EdgeLayout {
        kind: EdgeLayoutKind::Empty,
        attributes: Vec::new(),
    };
    let mut ignored = Vec::new();
    for child in element.children() {
        let Some(child) = child.as_element() else {
            continue;
        };
        match child.local_name().as_ref() {
            "annotation" => annotations = walk_annotations(&child, walk),
            "edgevisualsetting" => layout = walk_edge_layout(&child),
            _ => ignored.push(ignored_element(&child, walk.options)),
        }
    }

    Edge {
        id,
        source: source.unwrap_or_default(),
        target: target.unwrap_or_default(),
        min_value,
        max_value,
        sign,
        effects,
        annotations,
        layout,
        attributes,
        ignored,
    }
}

/// Reads the `effects` attribute: space-separated `level:sign` pairs.
fn read_effects(effects: &str, walk: &mut Walk) -> Vec<EdgeEffect> {
    let mut result = Vec::new();
    for token in effects.split_whitespace() {
        let Some((level_text, sign_text)) = token.split_once(':') else {
            walk.warning(
                "invalid-effects",
                format!(
                    "the `effects` attribute of an `<edge>` of `{}` holds `{token}`, which is not \
                     a `level:sign` pair; the pair stays in the attributes and is not read as an \
                     effect",
                    walk.entry_name
                ),
            );
            continue;
        };
        match (level_text.parse::<u32>(), Sign::parse(sign_text)) {
            (Ok(level), Some(sign)) => result.push(EdgeEffect { level, sign }),
            _ => walk.warning(
                "invalid-effects",
                format!(
                    "the `effects` attribute of an `<edge>` of `{}` holds `{token}`, whose level \
                     or sign the format does not define; the pair stays in the attributes and is \
                     not read as an effect",
                    walk.entry_name
                ),
            ),
        }
    }
    result
}

/// Walks one `<nodestyle>` or `<edgestyle>` element. The format gives them no children; anything
/// else they hold is reported (the document itself is kept as bytes, so nothing is lost).
fn walk_style(element: &Element, walk: &mut Walk) -> Style {
    let attributes = attributes_of(element);
    let style = Style {
        name: find_attr(&attributes, "name").map(str::to_string),
        attributes,
    };
    for child in element.children() {
        if let Some(child) = child.as_element() {
            walk.warning(
                "unexpected-element",
                format!(
                    "a `<{}>` element of `{}` holds an unexpected `<{}>` element; the style keeps \
                     its attributes and the document keeps the element as bytes",
                    element.local_name(),
                    walk.entry_name,
                    child.local_name()
                ),
            );
        }
    }
    style
}

/// Walks one `<annotation>` element: its links and its comment.
fn walk_annotations(element: &Element, walk: &mut Walk) -> Annotations {
    let attributes = attributes_of(element);
    let mut links = Vec::new();
    let mut comment = None;
    let mut ignored = Vec::new();
    for child in element.children() {
        let Some(child) = child.as_element() else {
            continue;
        };
        match child.local_name().as_ref() {
            "linklist" => {
                for link in child.child_elements() {
                    if link.local_name() != "link" {
                        ignored.push(ignored_element(&link, walk.options));
                        continue;
                    }
                    let link_attributes = attributes_of(&link);
                    match find_attr(&link_attributes, "href") {
                        Some(href) => links.push(href.to_string()),
                        None => walk.warning(
                            "invalid-annotation",
                            format!(
                                "a `<link>` element of `{}` holds no `xlink:href` attribute; the \
                                 link is kept without a target",
                                walk.entry_name
                            ),
                        ),
                    }
                }
            }
            "comment" => comment = Some(text_of(&child)),
            _ => ignored.push(ignored_element(&child, walk.options)),
        }
    }
    Annotations {
        links,
        comment,
        attributes,
        ignored,
    }
}

/// Walks one `<nodevisualsetting>` element: the layout of a node, in either of the two shapes.
///
/// The shape of the layout is decided by the document, not by the declared document type: a
/// document may use the attributed shape (GINsim 3), the shaped shape (GINsim 2), or both, and
/// the model keeps whichever the element holds. A shape child replaces the attributes of the
/// element (the format writes the geometry on one or the other, never on both).
fn walk_node_layout(element: &Element) -> NodeLayout {
    let own_attributes = attributes_of(element);
    let mut kind = if own_attributes.is_empty() {
        NodeLayoutKind::Empty
    } else {
        NodeLayoutKind::Attributed
    };
    let mut attributes = own_attributes;
    for child in element.children() {
        let Some(child) = child.as_element() else {
            continue;
        };
        match child.local_name().as_ref() {
            "rect" => {
                kind = NodeLayoutKind::Rect;
                attributes = attributes_of(&child);
            }
            "ellipse" => {
                kind = NodeLayoutKind::Ellipse;
                attributes = attributes_of(&child);
            }
            "point" => {
                kind = NodeLayoutKind::Point;
                attributes = attributes_of(&child);
            }
            _ => {}
        }
    }
    NodeLayout { kind, attributes }
}

/// Walks one `<edgevisualsetting>` element: the layout of an edge, in either of the two shapes.
fn walk_edge_layout(element: &Element) -> EdgeLayout {
    let own_attributes = attributes_of(element);
    let mut kind = if own_attributes.is_empty() {
        EdgeLayoutKind::Empty
    } else {
        EdgeLayoutKind::Attributed
    };
    let mut attributes = own_attributes;
    for child in element.children() {
        let Some(child) = child.as_element() else {
            continue;
        };
        if child.local_name() == "polyline" {
            kind = EdgeLayoutKind::Polyline;
            attributes = attributes_of(&child);
        }
    }
    EdgeLayout { kind, attributes }
}

/// The attributes of an element, as written, in the order the XML reader keeps them (sorted by
/// expanded name, which is deterministic).
fn attributes_of(element: &Element) -> Vec<(String, String)> {
    element
        .attributes()
        .iter()
        .map(|(name, value)| (name.to_string(), value.as_str().to_string()))
        .collect()
}

/// Finds one attribute by local name (an unqualified attribute, or the local part of a qualified
/// one).
fn find_attr<'a>(attributes: &'a [(String, String)], name: &str) -> Option<&'a str> {
    attributes.iter().find_map(|(key, value)| {
        let local = key
            .rsplit_once(':')
            .map_or(key.as_str(), |(_, local)| local);
        (local == name).then_some(value.as_str())
    })
}

/// Reads a numeric attribute with the format's default; returns the warning message when the
/// attribute holds something that is not a level.
fn read_level(attributes: &[(String, String)], name: &str, default: u32) -> (u32, Option<String>) {
    match find_attr(attributes, name) {
        None => (default, None),
        Some(value) => match value.parse::<u32>() {
            Ok(level) => (level, None),
            Err(_) => (
                default,
                Some(format!(
                    "the `{name}` attribute `{value}` is not a level; the format default {default} \
                     is read"
                )),
            ),
        },
    }
}

/// Reads an optional numeric attribute; returns the warning message when the attribute holds
/// something that is not a level.
fn read_optional_level(
    attributes: &[(String, String)],
    name: &str,
) -> (Option<u32>, Option<String>) {
    match find_attr(attributes, name) {
        None => (None, None),
        Some(value) => match value.parse::<u32>() {
            Ok(level) => (Some(level), None),
            Err(_) => (
                None,
                Some(format!(
                    "the `{name}` attribute `{value}` is not a level; the attribute stays as \
                     written and is not read as a level"
                )),
            ),
        },
    }
}

/// The text content of an element: its text nodes joined, exactly as the document wrote them.
fn text_of(element: &Element) -> String {
    let mut text = String::new();
    for child in element.children() {
        if let Some(node_text) = child.text() {
            text.push_str(node_text.as_str());
        }
    }
    text
}

/// An element the model does not interpret, kept as a tree: name, attributes, children.
fn ignored_element(element: &Element, options: &ReadOptions) -> IgnoredElement {
    ignored_element_at_depth(element, options, 0)
}

fn ignored_element_at_depth(
    element: &Element,
    options: &ReadOptions,
    depth: usize,
) -> IgnoredElement {
    let children = if depth >= options.max_document_depth() {
        Vec::new()
    } else {
        element
            .children()
            .iter()
            .filter_map(|child| match child.as_element() {
                Some(child) => Some(IgnoredChild::Element(ignored_element_at_depth(
                    &child,
                    options,
                    depth + 1,
                ))),
                None => child
                    .text()
                    .map(|text| IgnoredChild::Text(text.as_str().to_string())),
            })
            .collect()
    };
    IgnoredElement {
        name: element.qualified_name().to_string(),
        attributes: attributes_of(element),
        children,
    }
}

/// Collects the errors of a walk into the failure of the reading.
fn fail(errors: Vec<Diagnostic>) -> ParseError {
    ParseError::new(errors).expect("a failed walk always holds at least one error")
}

/// An error diagnostic.
fn error(code: &str, message: &str) -> Diagnostic {
    Diagnostic::new(
        code,
        Severity::Error,
        Span::new(0, 0),
        Position::new(1, 1),
        message,
    )
}
