use crate::annotation::Annotation;
use crate::archive::{ArchiveEntry, ReadOptions, write_archive};
use crate::edge::Edge;
use crate::error::{ModelError, ReadError};
use crate::initial_state::InitialState;
use crate::parser;
use crate::update_function::{UpdateFunction, incoming_edges, update_function};
use crate::variable::{Variable, check_word};
use crate::xml::{XmlElement, XmlNode};
use biodivine_lib_io_core::{Diagnostic, ParseError, Parsed, Position, Severity, Span};
use std::collections::BTreeMap;
use std::fmt::{self, Display};
use std::path::Path;
use std::str::FromStr;

/// The name of the entry with the model in an archive.
pub(crate) const MODEL_ENTRY: &str = "GINsim-data/regulatoryGraph.ginml";
/// The name of the entry with the initial states in an archive.
pub(crate) const INITIAL_STATE_ENTRY: &str = "GINsim-data/initialState";

/// A GINsim model: the content of a `.zginml` or `.ginml` file.
///
/// Content that this crate does not interpret is kept, and is written again. The methods
/// [`GinsimModel::unknown_elements`] and [`GinsimModel::other_entries`] list it.
///
/// # Example
///
/// This example builds a model, writes it as an archive, reads it, and changes one variable.
///
/// ```
/// use biodivine_lib_io_ginsim::{Edge, ExpressionTerm, GinsimModel, Sign, Variable};
///
/// let mut model = GinsimModel::new();
/// model.add_variable(Variable::new("A").expect("valid")).expect("a new variable");
/// model.add_variable(Variable::new("B").expect("valid")).expect("a new variable");
/// let mut edge = Edge::new("A", "B").expect("valid");
/// edge.set_sign(Some(Sign::Positive));
/// model.add_edge(edge).expect("both variables exist");
///
/// let archive = model.write_bytes();
/// let mut model = GinsimModel::read_bytes(&archive).expect("valid").into_value();
///
/// let mut variable = model.find_variable("B").expect("it exists").clone();
/// variable.set_expression_terms([ExpressionTerm::new(1, ["A"]).expect("valid")]);
/// model.set_variable(variable).expect("it exists");
///
/// let function = model.update_function("B").expect("valid").expect("there is a function");
/// assert_eq!(function.terms()[0].to_string(), "1: A >= 1");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct GinsimModel {
    pub(crate) document_type: Option<String>,
    /// The root element of the document, without the graph.
    pub(crate) root: XmlElement,
    /// The graph, without the variables, the edges and their order.
    pub(crate) graph: XmlElement,
    pub(crate) variables: Vec<Variable>,
    /// The position of each variable in `variables`.
    pub(crate) index: BTreeMap<String, usize>,
    pub(crate) edges: Vec<Edge>,
    pub(crate) initial_states: XmlElement,
    pub(crate) entries: Vec<ArchiveEntry>,
}

impl Default for GinsimModel {
    fn default() -> Self {
        Self::new()
    }
}

impl GinsimModel {
    /// Creates a model without variables.
    pub fn new() -> Self {
        let mut root = XmlElement::new("gxl");
        declare_xlink(&mut root);
        let graph = XmlElement::new("graph");
        let graph = graph.with_attribute("class", "regulatory");
        Self {
            document_type: Some("http://ginsim.org/GINML_2_2.dtd".to_owned()),
            root,
            graph: graph.with_attribute("id", "default_name"),
            variables: Vec::new(),
            index: BTreeMap::new(),
            edges: Vec::new(),
            initial_states: XmlElement::new("initialStates"),
            entries: Vec::new(),
        }
    }

    /// Reads the text of a `.ginml` file.
    ///
    /// The result contains the warnings; use [`FromStr`] when they are not needed.
    ///
    /// # Errors
    ///
    /// Returns a [`ParseError`] with all problems. When the text is not valid XML, only the first
    /// one is reported.
    pub fn parse(input: &str) -> Result<Parsed<Self>, ParseError> {
        parser::parse(input.as_bytes(), Vec::new())
    }

    /// Reads the content of a `.zginml` or `.ginml` file, with the default [`ReadOptions`].
    ///
    /// # Errors
    ///
    /// The same as for [`GinsimModel::parse`]. The error can also say that the archive is not valid
    /// or too large.
    pub fn read_bytes(bytes: &[u8]) -> Result<Parsed<Self>, ParseError> {
        Self::read_bytes_with(bytes, &ReadOptions::default())
    }

    /// Reads the content of a `.zginml` or `.ginml` file.
    ///
    /// # Errors
    ///
    /// The same as for [`GinsimModel::read_bytes`].
    pub fn read_bytes_with(
        bytes: &[u8],
        options: &ReadOptions,
    ) -> Result<Parsed<Self>, ParseError> {
        parser::read_bytes(bytes, options)
    }

    /// Reads a `.zginml` or `.ginml` file, with the default [`ReadOptions`].
    ///
    /// # Errors
    ///
    /// - [`ReadError::Io`] when the file cannot be read;
    /// - [`ReadError::Parse`] in the same cases as for [`GinsimModel::read_bytes`].
    pub fn read_path(path: impl AsRef<Path>) -> Result<Parsed<Self>, ReadError> {
        Self::read_path_with(path, &ReadOptions::default())
    }

    /// Reads a `.zginml` or `.ginml` file.
    ///
    /// # Errors
    ///
    /// The same as for [`GinsimModel::read_path`].
    pub fn read_path_with(
        path: impl AsRef<Path>,
        options: &ReadOptions,
    ) -> Result<Parsed<Self>, ReadError> {
        Ok(Self::read_bytes_with(&std::fs::read(path)?, options)?)
    }

    /// Writes the model as a `.zginml` archive. The same model always gives the same bytes.
    ///
    /// To write a `.ginml` file, use [`Display`]. It does not contain the initial states and
    /// the [other entries](GinsimModel::other_entries).
    pub fn write_bytes(&self) -> Vec<u8> {
        let model = self.to_string();
        let mut entries = vec![(MODEL_ENTRY, model.as_bytes())];
        let mut initial_states = XML_DECLARATION.to_owned();
        if !self.initial_states.is_empty() {
            self.initial_states.write(&mut initial_states, 0);
            entries.push((INITIAL_STATE_ENTRY, initial_states.as_bytes()));
        }
        let others = self.entries.iter();
        entries.extend(others.map(|entry| (entry.name(), entry.content())));
        write_archive(entries)
    }

    /// The variables. The order is the one that the file defines with the attribute `nodeorder`,
    /// which is also the order in GINsim.
    pub fn variables(&self) -> &[Variable] {
        &self.variables
    }

    /// The variable with the given identifier.
    pub fn find_variable(&self, id: &str) -> Option<&Variable> {
        self.index.get(id).map(|&index| &self.variables[index])
    }

    /// Adds a variable after all other ones.
    ///
    /// # Errors
    ///
    /// - [`ModelError::DuplicateVariable`] when the identifier is already used;
    /// - [`ModelError::UndeclaredPrefix`] when the variable comes from another file, and has
    ///   content that needs a namespace of that file.
    pub fn add_variable(&mut self, variable: Variable) -> Result<(), ModelError> {
        self.check_prefixes(&variable.element)?;
        let id = variable.id().to_owned();
        if self.index.contains_key(&id) {
            return Err(ModelError::DuplicateVariable { id });
        }
        self.index.insert(id, self.variables.len());
        self.variables.push(variable);
        Ok(())
    }

    /// Replaces the variable that has the same identifier as `variable`.
    ///
    /// # Errors
    ///
    /// - [`ModelError::UnknownVariable`] when there is no such variable;
    /// - [`ModelError::UndeclaredPrefix`] in the same case as for [`GinsimModel::add_variable`].
    pub fn set_variable(&mut self, variable: Variable) -> Result<(), ModelError> {
        self.check_prefixes(&variable.element)?;
        let index = self.require_variable(variable.id())?;
        self.variables[index] = variable;
        Ok(())
    }

    /// Removes a variable, together with its edges and its levels in the initial states. Returns
    /// `None` when there is no such variable.
    ///
    /// The update functions of other variables do not change, so they can still refer to it.
    pub fn remove_variable(&mut self, id: &str) -> Option<Variable> {
        let index = self.index.remove(id)?;
        for position in self.index.values_mut() {
            if *position > index {
                *position -= 1;
            }
        }
        self.edges
            .retain(|edge| edge.source() != id && edge.target() != id);
        let is_other = |item: &&str| item.split(';').next() != Some(id);
        for node in self.initial_states.take_children() {
            let XmlNode::Element(mut state) = node else {
                self.initial_states.push(node);
                continue;
            };
            if is_state(state.name())
                && let Some(value) = state.attribute("value")
            {
                let kept: Vec<_> = value.split_whitespace().filter(is_other).collect();
                let kept = kept.join(" ");
                state.set_attribute("value", Some(kept));
            }
            self.initial_states.push(state);
        }
        Some(self.variables.remove(index))
    }

    fn require_variable(&self, id: &str) -> Result<usize, ModelError> {
        let index = self.index.get(id).copied();
        index.ok_or_else(|| ModelError::UnknownVariable { id: id.to_owned() })
    }

    fn check_prefixes(&self, element: &XmlElement) -> Result<(), ModelError> {
        let undeclared = element.find_undeclared_prefix(&mut vec![&self.root, &self.graph]);
        undeclared.map_or(Ok(()), |prefix| {
            let prefix = prefix.to_owned();
            Err(ModelError::UndeclaredPrefix { prefix })
        })
    }

    /// The edges, in the order of the file.
    pub fn edges(&self) -> &[Edge] {
        &self.edges
    }

    /// Adds an edge after all other ones.
    ///
    /// # Errors
    ///
    /// - [`ModelError::UnknownVariable`] when the source or the target does not exist;
    /// - [`ModelError::UndeclaredPrefix`] in the same case as for [`GinsimModel::add_variable`].
    pub fn add_edge(&mut self, edge: Edge) -> Result<(), ModelError> {
        self.check_prefixes(&edge.element)?;
        self.require_variable(edge.source())?;
        self.require_variable(edge.target())?;
        self.edges.push(edge);
        Ok(())
    }

    /// Removes the edge at position `index` of [`GinsimModel::edges`]. Returns `None` when there is
    /// no such edge.
    pub fn remove_edge(&mut self, index: usize) -> Option<Edge> {
        (index < self.edges.len()).then(|| self.edges.remove(index))
    }

    /// Computes the update function of a variable from its parameters and expression terms.
    ///
    /// The result is `None` when the variable has no parameters, no expression terms and no base
    /// level. The [crate documentation](crate#update-functions) explains the rules.
    ///
    /// # Errors
    ///
    /// Returns a [`ParseError`] with all problems when the content of the variable is not valid, or
    /// when there is no variable `id`.
    pub fn update_function(&self, id: &str) -> Result<Option<UpdateFunction>, ParseError> {
        let Some(variable) = self.find_variable(id) else {
            let message = format!("the model has no variable `{id}`");
            let error = problem("unknown-variable", Severity::Error, message);
            return Err(ParseError::single(error));
        };
        let incoming: Vec<_> = self.edges.iter().filter(|e| e.target() == id).collect();
        update_function(self, variable, &incoming)
    }

    /// Computes the update functions of all variables, as [`GinsimModel::update_function`] does.
    /// This is faster than a separate call for each variable.
    pub fn update_functions(
        &self,
    ) -> impl Iterator<Item = (&Variable, Result<Option<UpdateFunction>, ParseError>)> {
        let incoming = incoming_edges(self);
        self.variables.iter().map(move |variable| {
            let edges = incoming.get(variable.id()).map_or(&[][..], Vec::as_slice);
            (variable, update_function(self, variable, edges))
        })
    }

    /// The initial states of the variables that are not inputs.
    pub fn initial_states(&self) -> impl Iterator<Item = InitialState> {
        self.read_states("initialState")
    }

    /// The initial states of the inputs.
    pub fn initial_input_states(&self) -> impl Iterator<Item = InitialState> {
        self.read_states("input")
    }

    /// Replaces the initial states of the variables that are not inputs.
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::UnknownVariable`] when a variable does not exist.
    pub fn set_initial_states(
        &mut self,
        states: impl IntoIterator<Item = InitialState>,
    ) -> Result<(), ModelError> {
        self.write_states("initialState", states)
    }

    /// Replaces the initial states of the inputs.
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::UnknownVariable`] when a variable does not exist.
    pub fn set_initial_input_states(
        &mut self,
        states: impl IntoIterator<Item = InitialState>,
    ) -> Result<(), ModelError> {
        self.write_states("input", states)
    }

    fn read_states(&self, name: &str) -> impl Iterator<Item = InitialState> {
        let elements = self.initial_states.child_elements();
        elements
            .filter(move |element| element.name() == name)
            .map(InitialState::read)
    }

    fn write_states(
        &mut self,
        name: &str,
        states: impl IntoIterator<Item = InitialState>,
    ) -> Result<(), ModelError> {
        let mut elements = Vec::new();
        for state in states {
            for (variable, _) in state.levels() {
                self.require_variable(variable)?;
            }
            elements.push(state.write(name));
        }
        self.initial_states
            .replace_children(name, &["input"], elements);
        // This is an entry that could not be read. An archive can only have one, so it is replaced.
        self.entries
            .retain(|entry| entry.name != INITIAL_STATE_ENTRY);
        Ok(())
    }

    /// The links and the comment of the whole model.
    pub fn annotation(&self) -> Annotation {
        Annotation::read(&self.graph)
    }

    /// Replaces the links and the comment of the whole model.
    pub fn set_annotation(&mut self, annotation: Annotation) {
        annotation.write(&mut self.graph, &[]);
    }

    /// The identifier of the graph.
    pub fn id(&self) -> Option<&str> {
        self.graph.attribute("id")
    }

    /// Sets the identifier of the graph.
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::InvalidText`] when the text is empty or contains whitespace.
    pub fn set_id(&mut self, id: impl Into<String>) -> Result<(), ModelError> {
        self.graph.set_attribute("id", Some(check_word(id)?));
        Ok(())
    }

    /// The identifier in the document type declaration, which says the version of the format. For
    /// example, `http://ginsim.org/GINML_2_2.dtd`.
    pub fn document_type(&self) -> Option<&str> {
        self.document_type.as_deref()
    }

    /// The elements in the document that this crate does not interpret, except for the ones in
    /// [variables](Variable::unknown_elements) and [edges](Edge::unknown_elements). These are the
    /// styles (`nodestyle` and `edgestyle`), and elements that the format does not define.
    pub fn unknown_elements(&self) -> impl Iterator<Item = &XmlElement> {
        // The root is stored without the graph. Any graph in it is another one.
        let root = self.root.child_elements();
        let graph = self.graph.unknown_elements().into_iter();
        let states = self.initial_states.unknown_elements().into_iter();
        root.chain(graph).chain(states)
    }

    /// The names and values of the attributes of the graph that this crate does not interpret.
    pub fn unknown_attributes(&self) -> impl Iterator<Item = (&str, &str)> {
        let is_known = |name: &str| ["class", "id", "nodeorder"].contains(&name);
        let attributes = self.graph.attributes();
        attributes.filter(move |(name, _)| !is_known(name))
    }

    /// The entries of the archive that this crate does not interpret, such as perturbations
    /// (`GINsim-data/mutant`) and simulation settings (`GINsim-data/reg2dyn_parameters`).
    pub fn other_entries(&self) -> &[ArchiveEntry] {
        &self.entries
    }
}

const XML_DECLARATION: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n";

/// Whether this is the name of an element with an initial state.
pub(crate) fn is_state(name: &str) -> bool {
    matches!(name, "initialState" | "input")
}

/// Declares the prefix of links, so that annotations can be added anywhere.
pub(crate) fn declare_xlink(root: &mut XmlElement) {
    if root.attribute("xmlns:xlink").is_none() {
        root.set_attribute("xmlns:xlink", Some("http://www.w3.org/1999/xlink"));
    }
}

/// Quotes a text in a message about something else in the text. Long texts are cut, because there
/// can be many such messages.
pub(crate) fn quote(text: &str) -> String {
    match text.char_indices().nth(60) {
        Some((end, _)) => format!("`{}...`", &text[..end]),
        None => format!("`{text}`"),
    }
}

/// Creates a diagnostic without a position.
pub(crate) fn problem(code: &str, severity: Severity, message: String) -> Diagnostic {
    Diagnostic::new(
        code,
        severity,
        Span::new(0, 0),
        Position::new(1, 1),
        message,
    )
}

impl Display for GinsimModel {
    /// Writes the model as a `.ginml` file, without the content of the other files in an archive.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut graph = self.graph.clone();
        let order: Vec<_> = self.variables.iter().map(Variable::id).collect();
        graph.set_attribute("nodeorder", Some(order.join(" ")));
        // Styles must be before the variables that use them. Annotations are usually at the end.
        let is_annotation = |node: &XmlNode| matches!(node, XmlNode::Element(element) if element.name() == "annotation");
        let children = graph.take_children().into_iter();
        let (annotations, others): (Vec<_>, Vec<_>) = children.partition(is_annotation);
        let variables = self.variables.iter().map(|variable| &variable.element);
        let elements = variables.chain(self.edges.iter().map(|edge| &edge.element));
        let elements = elements.cloned().map(XmlNode::from);
        for node in others.into_iter().chain(elements).chain(annotations) {
            graph.push(node);
        }

        let mut root = self.root.clone();
        let others = root.take_children();
        root.push(graph);
        others.into_iter().for_each(|node| root.push(node));

        f.write_str(XML_DECLARATION)?;
        if let Some(identifier) = &self.document_type {
            let quote = if identifier.contains('"') { '\'' } else { '"' };
            writeln!(f, "<!DOCTYPE gxl SYSTEM {quote}{identifier}{quote}>")?;
        }
        let mut text = String::new();
        root.write(&mut text, 0);
        writeln!(f, "{text}")
    }
}

impl FromStr for GinsimModel {
    type Err = ParseError;

    /// Reads the text of a `.ginml` file and ignores the warnings. See [`GinsimModel::parse`].
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Ok(Self::parse(s)?.into_value())
    }
}
