use crate::annotation::count_invalid_links;
use crate::archive::{ArchiveEntry, ReadOptions, read_archive};
use crate::edge::{Edge, Sign, parse_effect};
use crate::expression::is_valid_id;
use crate::initial_state::parse_levels;
use crate::model::{
    GinsimModel, INITIAL_STATE_ENTRY, MODEL_ENTRY, declare_xlink, is_state, problem, quote,
};
use crate::variable::{Variable, expression_text};
use crate::xml::{XmlElement, XmlNode, find_document_type, parse_document};
use biodivine_lib_io_core::{Diagnostic, ParseError, Parsed, Severity};
use std::collections::HashMap;

/// Reads an archive or a document. See [`GinsimModel::read_bytes_with`].
pub(crate) fn read_bytes(
    bytes: &[u8],
    options: &ReadOptions,
) -> Result<Parsed<GinsimModel>, ParseError> {
    // All ZIP archives start with these bytes.
    if !bytes.starts_with(b"PK") {
        return parse(bytes, Vec::new());
    }
    let mut entries =
        read_archive(bytes, options).map_err(|(code, message)| error(code, message))?;
    let is_model = |entry: &ArchiveEntry| entry.name == MODEL_ENTRY;
    let is_document = |entry: &ArchiveEntry| entry.name.ends_with(".ginml");
    let index = entries.iter().position(is_model).or_else(|| {
        let mut documents = (0..entries.len()).filter(|&i| is_document(&entries[i]));
        documents.next().filter(|_| documents.next().is_none())
    });
    let Some(index) = index else {
        let message = format!("expected the file `{MODEL_ENTRY}` in the archive");
        return Err(error("missing-model-document", message));
    };
    let document = entries.remove(index);
    parse(&document.content, entries)
}

/// Reads a document. The entries are the rest of the archive.
pub(crate) fn parse(
    document: &[u8],
    entries: Vec<ArchiveEntry>,
) -> Result<Parsed<GinsimModel>, ParseError> {
    let mut root = parse_document(document).map_err(|(code, message)| error(code, message))?;
    let mut parser = Parser {
        diagnostics: Vec::new(),
    };

    let mut graph = None;
    if root.name() == "gxl" {
        for node in root.take_children() {
            match node {
                XmlNode::Element(element) if element.name() == "graph" && graph.is_none() => {
                    graph = Some(element);
                }
                node => root.push(node),
            }
        }
    }
    let Some(graph) = graph else {
        let message = "expected the element `gxl` with the element `graph` in it";
        return Err(error("invalid-document", message.to_owned()));
    };
    if root.find_child("graph").is_some() {
        let message = "there is more than one graph; only the first one is used";
        parser.warning("multiple-graphs", message.to_owned());
    }
    declare_xlink(&mut root);

    let mut model = GinsimModel::new();
    model.root = root;
    model.document_type = parser.read_document_type(document);
    model.entries = entries;
    parser.read_graph(graph, &mut model);
    parser.read_initial_states(&mut model);
    Parsed::from_diagnostics(model, parser.diagnostics)
}

fn error(code: &str, message: String) -> ParseError {
    ParseError::single(problem(code, Severity::Error, message))
}

struct Parser {
    diagnostics: Vec<Diagnostic>,
}

impl Parser {
    fn error(&mut self, code: &str, message: String) {
        self.diagnostics
            .push(problem(code, Severity::Error, message));
    }

    fn warning(&mut self, code: &str, message: String) {
        self.diagnostics
            .push(problem(code, Severity::Warning, message));
    }

    fn read_document_type(&mut self, document: &[u8]) -> Option<String> {
        let text = std::str::from_utf8(document).expect("the XML parser checks the encoding");
        let document_type = find_document_type(text)?.ok();
        if document_type.is_none() {
            let message = "expected `<!DOCTYPE gxl SYSTEM \"...\">`; the declaration is ignored \
                           and will not be written";
            self.warning("invalid-document-type", message.to_owned());
        }
        document_type
    }

    fn read_graph(&mut self, mut graph: XmlElement, model: &mut GinsimModel) {
        if let Some(class) = graph.attribute("class")
            && class != "regulatory"
        {
            let message = format!(
                "expected a graph of the class `regulatory`, found `{class}`; other graphs, such \
                 as the ones with the results of a simulation, are not models"
            );
            return self.error("invalid-document", message);
        }
        self.check_links(&graph, "the model");

        let mut nodes = Vec::new();
        let mut edges = Vec::new();
        let (mut annotations, mut others) = (Vec::new(), Vec::new());
        for node in graph.take_children() {
            match node {
                XmlNode::Element(element) if element.name() == "node" => nodes.push(element),
                XmlNode::Element(element) if element.name() == "edge" => edges.push(element),
                XmlNode::Element(element) if element.name() == "annotation" => {
                    annotations.push(XmlNode::Element(element));
                }
                node => others.push(node),
            }
        }

        // The order of the file can be different from the order of the variables.
        let order = graph.attribute("nodeorder").unwrap_or_default().to_owned();
        let mut ranks = HashMap::new();
        for (rank, id) in order.split_whitespace().enumerate() {
            ranks.entry(id).or_insert(rank);
        }
        let mut variables: Vec<_> = nodes
            .into_iter()
            .filter_map(|n| self.read_node(n))
            .collect();
        let rank = |variable: &Variable| ranks.get(variable.id()).copied().unwrap_or(usize::MAX);
        variables.sort_by_key(rank);
        graph.set_attribute("nodeorder", None::<&str>);
        for node in others.into_iter().chain(annotations) {
            graph.push(node);
        }
        model.graph = graph;

        for variable in variables {
            if let Err(error) = model.add_variable(variable) {
                self.error("duplicate-variable", error.to_string());
            }
        }
        for element in edges {
            self.read_edge(element, model);
        }
    }

    fn read_node(&mut self, element: XmlElement) -> Option<Variable> {
        let variable = Variable { element };
        let id = variable.id();
        if id.is_empty() || id.contains(char::is_whitespace) {
            let message =
                format!("expected a node with an identifier without spaces, found `{id}`");
            self.error("invalid-document", message);
            return None;
        }
        let place = format!("the variable {}", quote(id));
        if !is_valid_id(id) {
            let message = format!("expressions cannot refer to {place} because of its identifier");
            self.warning("invalid-id", message);
        }
        let element = &variable.element;
        self.check_level(element, "maxvalue", &place);
        self.check_level(element, "basevalue", &place);
        for child in element.child_elements() {
            if !matches!(child.name(), "parameter" | "value") {
                continue;
            }
            self.check_level(child, "val", &place);
            let mut expressions = child.child_elements().filter(|exp| exp.name() == "exp");
            if expressions.any(|exp| expression_text(exp).is_none()) {
                let message = format!("{place} has an element `exp` without an expression");
                self.warning("invalid-expression", message);
            }
        }
        self.check_links(element, &place);
        Some(variable)
    }

    fn read_edge(&mut self, element: XmlElement, model: &mut GinsimModel) {
        let edge = Edge { element };
        let (source, target) = (edge.source(), edge.target());
        if source.is_empty() || target.is_empty() {
            let id = edge.id().unwrap_or_default();
            let message = format!("the edge `{id}` needs the attributes `from` and `to`");
            return self.error("invalid-document", message);
        }
        let place = format!("the edge from {} to {}", quote(source), quote(target));
        let element = &edge.element;
        self.check_level(element, "minvalue", &place);
        self.check_level(element, "maxvalue", &place);
        if let Some(sign) = element.attribute("sign")
            && Sign::parse(sign).is_none()
        {
            let message = format!(
                "expected `positive`, `negative`, `dual` or `unknown` as the sign of {place}, \
                 found `{sign}`"
            );
            self.warning("invalid-sign", message);
        }
        let effects = element.attribute("effects").unwrap_or_default();
        for effect in effects.split_whitespace() {
            if parse_effect(effect).is_none() {
                let message = format!(
                    "expected a level and a sign, such as `1:positive`, as an effect of {place}, \
                     found `{effect}`"
                );
                self.warning("invalid-effect", message);
            }
        }
        self.check_links(element, &place);
        if let Err(error) = model.add_edge(edge) {
            self.error("unknown-variable", format!("{place} is not valid: {error}"));
        }
    }

    fn read_initial_states(&mut self, model: &mut GinsimModel) {
        let is_initial = |entry: &ArchiveEntry| entry.name == INITIAL_STATE_ENTRY;
        let Some(index) = model.entries.iter().position(is_initial) else {
            return;
        };
        let reason = match parse_document(&model.entries[index].content) {
            Ok(states) if states.name() == "initialStates" => {
                model.entries.remove(index);
                model.initial_states = states;
                return self.check_initial_states(model);
            }
            Ok(other) => format!("expected `initialStates`, found `{}`", other.name()),
            Err((_, message)) => message,
        };
        let message = format!("the file with the initial states is ignored: {reason}");
        self.warning("invalid-initial-state", message);
    }

    fn check_initial_states(&mut self, model: &GinsimModel) {
        let states = model.initial_states.child_elements();
        for state in states.filter(|state| is_state(state.name())) {
            let name = quote(state.attribute("name").unwrap_or_default());
            let value = state.attribute("value").unwrap_or_default();
            for item in value.split_whitespace() {
                let reason = match parse_levels(item) {
                    None => "expected a variable and its levels, separated by `;`",
                    Some((id, _)) if model.find_variable(&id).is_none() => {
                        "the variable does not exist"
                    }
                    Some(_) => continue,
                };
                let message = format!("`{item}` in the initial state {name}: {reason}");
                self.warning("invalid-initial-state", message);
            }
        }
    }

    fn check_level(&mut self, element: &XmlElement, attribute: &str, place: &str) {
        if let Some(text) = element.attribute(attribute)
            && crate::variable::level(element, attribute).is_none()
        {
            let message = format!(
                "expected a level as the attribute `{attribute}` in {place}, found `{text}`; it \
                 is ignored"
            );
            self.warning("invalid-level", message);
        }
    }

    fn check_links(&mut self, element: &XmlElement, place: &str) {
        for _ in 0..count_invalid_links(element) {
            let message = format!("a link of {place} has no target (`xlink:href`)");
            self.warning("invalid-link", message);
        }
    }
}
