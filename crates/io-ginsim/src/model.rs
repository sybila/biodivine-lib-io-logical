//! The model: the whole archive — every entry, the graph document, the initial states and the
//! document type declaration.

use std::hash::{Hash, Hasher};
use std::path::Path;

use biodivine_lib_io_core::{Diagnostic, ParseError, Parsed, Position, Severity, Span};

use crate::archive::{ArchiveEntry, read_archive};
use crate::document::{self, DocumentWalk};
use crate::dtd::{BundledGinmlDtds, DocumentType, DtdResolver};
use crate::error::{EditError, ReadError};
use crate::initial::{InitialCondition, InitialConditions, LevelAssignment};
use crate::options::ReadOptions;
use crate::semantics::UpdateFunction;
use crate::types::{Edge, ExpressionTerm, GinmlGraph, ParameterEntry, Variable};

/// The entry that holds the model document in the archives GINsim writes.
const GINML_ENTRY: &str = "GINsim-data/regulatoryGraph.ginml";

/// The entry that holds the initial states in the archives GINsim writes.
const INITIAL_STATE_ENTRY: &str = "GINsim-data/initialState";

/// A GINsim model: one `.zginml` archive.
///
/// The model holds **every entry of the archive** — the `.ginml` document it reads, the initial
/// states, and every other file beside them (the perturbations, the simulation parameters, the
/// bibliography), each as the bytes the archive carries — so that nothing in the archive is lost
/// between reading and writing it back. On top of the bytes it holds the structured reading:
///
/// - [`graph`](Self::graph): the `<graph>` element — variables (GINsim's *nodes*), edges
///   (GINsim's *regulations*, with their per-level `effects`), both kinds of update function
///   (the parameter entries and the expression rules), the annotations, the named styles and the
///   layout of every element, in either of the two representations the format uses;
/// - [`initial_conditions`](Self::initial_conditions): the named initial states and inputs of the
///   `initialState` entry, when the archive holds one;
/// - [`document_type`](Self::document_type): the document type declaration the document carried
///   and how reading resolved it locally (never fetched).
///
/// Content the model does not interpret — the other entries, and the elements inside the document
/// that the format does not give meaning to — is kept as ignored content
/// ([`find_entry`](Self::find_entry), [`ignored_elements`](Self::ignored_elements)), so that
/// editing and writing a model back gives the archive it came from, and a conversion can report
/// what it did not carry over.
///
/// # Example
///
/// ```
/// use biodivine_lib_io_ginsim::GinsimModel;
///
/// // A minimal archive, held in memory: one GINML document with one Boolean variable.
/// let ginml = r#"<?xml version="1.0" encoding="UTF-8"?>
/// <!DOCTYPE gxl SYSTEM "http://ginsim.org/GINML_2_2.dtd">
/// <gxl xmlns:xlink="http://www.w3.org/1999/xlink">
///   <graph id="m" class="regulatory" nodeorder="A">
///     <node id="A" maxvalue="1">
///       <value val="1"><exp str="B &amp; !C"/></value>
///       <nodevisualsetting x="10" y="20" style=""/>
///     </node>
///     <node id="B" maxvalue="1"><nodevisualsetting x="0" y="0" style=""/></node>
///     <node id="C" maxvalue="1"><nodevisualsetting x="0" y="0" style=""/></node>
///     <edge id="B:C" from="B" to="C" minvalue="1" sign="positive">
///       <edgevisualsetting points="0,0" style=""/>
///     </edge>
///   </graph>
/// </gxl>"#;
/// let mut archive = std::io::Cursor::new(Vec::new());
/// {
///     use zip::ZipWriter;
///     use zip::write::SimpleFileOptions;
///     let mut writer = ZipWriter::new(&mut archive);
///     writer
///         .start_file("GINsim-data/regulatoryGraph.ginml", SimpleFileOptions::default())
///         .unwrap();
///     std::io::Write::write_all(&mut writer, ginml.as_bytes()).unwrap();
///     writer.finish().unwrap();
/// }
/// let model = GinsimModel::read_bytes(archive.into_inner().as_slice())
///     .expect("the archive holds a model")
///     .into_value();
///
/// assert_eq!(model.graph().variables().len(), 3);
/// let a = model.graph().find_variable("A").unwrap();
/// assert_eq!(a.terms()[0].conditions(), ["B & !C"]);
/// assert_eq!(model.graph().edges()[0].sign(), Some(biodivine_lib_io_ginsim::Sign::Positive));
///
/// // Writing gives an archive that reads back to an equal model, byte for byte deterministic.
/// let written = model.write_bytes();
/// assert_eq!(written, model.write_bytes());
/// let reread = GinsimModel::read_bytes(&written)
///     .expect("what we wrote reads back")
///     .into_value();
/// assert_eq!(reread, model);
/// ```
#[derive(Debug, Clone, Eq)]
pub struct GinsimModel {
    pub(crate) entries: Vec<ArchiveEntry>,
    pub(crate) graph: GinmlGraph,
    pub(crate) root_ignored: Vec<crate::ignored::IgnoredElement>,
    pub(crate) initial_conditions: Option<InitialConditions>,
    pub(crate) document_type: DocumentType,
    /// The name of the archive entry that holds the model document.
    pub(crate) model_document: String,
}

/// Two models are equal when everything they hold is equal: the structured graph, the ignored
/// elements, the initial conditions, the document type declaration, and every archive entry —
/// except the bytes of the model document entry, which the writer regenerates from the
/// structured model and whose byte representation is therefore not model content. Every other
/// entry is compared as bytes: writing passes them through unchanged, so two models read from
/// archives with the same non-document entries agree on them.
impl PartialEq for GinsimModel {
    fn eq(&self, other: &Self) -> bool {
        self.model_document == other.model_document
            && self.graph == other.graph
            && self.root_ignored == other.root_ignored
            && self.initial_conditions == other.initial_conditions
            && self.document_type == other.document_type
            && self.entries_content_equal(other)
    }
}

impl GinsimModel {
    /// Whether every entry except the model document is equal: the same names in the same order,
    /// with the same bytes. The model document entry is regenerated by the writer, so its bytes
    /// are not part of the equality; a model that holds no document entry at all (one built with
    /// [`new`](Self::new)) still equals the model read back from what it writes.
    fn entries_content_equal(&self, other: &Self) -> bool {
        let mine: Vec<&ArchiveEntry> = self
            .entries
            .iter()
            .filter(|entry| entry.name != self.model_document)
            .collect();
        let theirs: Vec<&ArchiveEntry> = other
            .entries
            .iter()
            .filter(|entry| entry.name != other.model_document)
            .collect();
        mine.len() == theirs.len()
            && mine
                .iter()
                .zip(theirs.iter())
                .all(|(a, b)| a.name == b.name && a.bytes == b.bytes)
    }
}

impl Hash for GinsimModel {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.model_document.hash(state);
        self.graph.hash(state);
        self.root_ignored.hash(state);
        self.initial_conditions.hash(state);
        self.document_type.hash(state);
        for entry in &self.entries {
            entry.name.hash(state);
            if entry.name != self.model_document {
                entry.bytes.hash(state);
            }
        }
    }
}

impl Default for GinsimModel {
    fn default() -> Self {
        Self::new()
    }
}

impl GinsimModel {
    /// Reads a model from the bytes of a `.zginml` archive, with the default [`ReadOptions`].
    ///
    /// Fails with a [`ParseError`] holding every problem of the archive; the warnings of the
    /// problems that do not prevent reading are carried by the [`Parsed`] value.
    pub fn read_bytes(bytes: &[u8]) -> Result<Parsed<Self>, ParseError> {
        Self::read_bytes_with(bytes, &ReadOptions::default())
    }

    /// Reads a model from the bytes of a `.zginml` archive, with the given options.
    pub fn read_bytes_with(
        bytes: &[u8],
        options: &ReadOptions,
    ) -> Result<Parsed<Self>, ParseError> {
        let entries = read_archive(bytes, options)?;
        Self::from_entries(entries, options)
    }

    /// Reads a model from the file at `path`.
    ///
    /// This function touches the file system; the rest of the reading does not.
    pub fn read_path(path: impl AsRef<Path>) -> Result<Parsed<Self>, ReadError> {
        Self::read_path_with(path, &ReadOptions::default())
    }

    /// Reads a model from the file at `path`, with the given options.
    pub fn read_path_with(
        path: impl AsRef<Path>,
        options: &ReadOptions,
    ) -> Result<Parsed<Self>, ReadError> {
        let bytes = std::fs::read(path)?;
        Ok(Self::read_bytes_with(&bytes, options)?)
    }

    /// Reads a model from the entries of an already-extracted archive: an iterator of
    /// `(name, bytes)` pairs, in archive order.
    ///
    /// This is the reading of the multi-file form: a caller that unpacked the archive (or holds
    /// its entries from elsewhere) feeds them here and gets the same model, the same diagnostics
    /// and the same preserved content.
    pub fn read_parts(
        parts: impl IntoIterator<Item = (String, Vec<u8>)>,
    ) -> Result<Parsed<Self>, ParseError> {
        Self::read_parts_with(parts, &ReadOptions::default())
    }

    /// Reads a model from the entries of an already-extracted archive, with the given options.
    pub fn read_parts_with(
        parts: impl IntoIterator<Item = (String, Vec<u8>)>,
        options: &ReadOptions,
    ) -> Result<Parsed<Self>, ParseError> {
        let entries = parts
            .into_iter()
            .map(|(name, bytes)| ArchiveEntry { name, bytes })
            .collect();
        Self::from_entries(entries, options)
    }

    /// Builds the model from the archive entries.
    fn from_entries(
        entries: Vec<ArchiveEntry>,
        options: &ReadOptions,
    ) -> Result<Parsed<Self>, ParseError> {
        let mut errors: Vec<Diagnostic> = Vec::new();
        let mut warnings: Vec<Diagnostic> = Vec::new();

        if entries.len() > options.max_entries() {
            errors.push(Diagnostic::new(
                "archive-limit-exceeded",
                Severity::Error,
                Span::new(0, 0),
                Position::new(1, 1),
                format!(
                    "the archive holds {} entries, more than the limit of {} (raise it with \
                     `ReadOptions::with_max_entries`)",
                    entries.len(),
                    options.max_entries()
                ),
            ));
            return Err(ParseError::new(errors).expect("at least one diagnostic"));
        }

        // The model document: the entry the format names, or — when an archive spells it
        // differently — the only `.ginml` entry it holds.
        let (ginml_name, ginml_text) = match find_ginml_entry(&entries) {
            Ok(found) => found,
            Err(diagnostics) => {
                errors.extend(diagnostics);
                return Err(biodivine_lib_io_core::ParseError::new(errors)
                    .expect("at least one diagnostic"));
            }
        };

        let walk: DocumentWalk = document::read_document(&ginml_text, &ginml_name, options)?;
        warnings.extend(walk.warnings);

        // The initial states: the entry the format names, read when it holds one.
        let initial_conditions = entries
            .iter()
            .find(|entry| entry.name == INITIAL_STATE_ENTRY)
            .and_then(|entry| read_initial_states(entry, &mut warnings));

        Ok(Parsed::new(
            Self {
                entries,
                graph: walk.graph,
                root_ignored: walk.root_ignored,
                initial_conditions,
                document_type: walk.document_type,
                model_document: ginml_name,
            },
            warnings,
        ))
    }

    /// Builds an empty model: one graph with no variables, no entries besides the model document,
    /// and the GINML 2.2 document type declaration the local table knows.
    ///
    /// The model document entry holds no bytes until the model is written; the writer regenerates
    /// it from the structured model.
    pub fn new() -> Self {
        const DEFAULT_DOCUMENT_TYPE: &str = "http://ginsim.org/GINML_2_2.dtd";
        Self {
            entries: Vec::new(),
            graph: GinmlGraph {
                id: "default_name".to_string(),
                class: None,
                node_order: Vec::new(),
                variables: Vec::new(),
                edges: Vec::new(),
                node_styles: Vec::new(),
                edge_styles: Vec::new(),
                annotations: crate::types::Annotations::default(),
                attributes: vec![("id".to_string(), "default_name".to_string())],
                ignored: Vec::new(),
            },
            root_ignored: Vec::new(),
            initial_conditions: None,
            document_type: DocumentType::new(
                "gxl",
                Some(DEFAULT_DOCUMENT_TYPE.to_string()),
                BundledGinmlDtds.resolve(DEFAULT_DOCUMENT_TYPE),
            ),
            model_document: GINML_ENTRY.to_string(),
        }
    }

    /// Adds a variable to the graph, built with [`Variable::builder`].
    ///
    /// Fails with [`EditError::DuplicateVariable`] when the graph already holds a variable with
    /// the same id. When the graph carries a `nodeorder` attribute, the new variable is appended
    /// to it, so the order the reader derives stays consistent with the variables.
    pub fn add_variable(&mut self, variable: Variable) -> Result<(), EditError> {
        if self
            .graph
            .variables
            .iter()
            .any(|existing| existing.id == variable.id)
        {
            return Err(EditError::DuplicateVariable {
                id: variable.id.clone(),
            });
        }
        if !self.graph.node_order.is_empty() {
            self.graph.node_order.push(variable.id.clone());
            if let Some((_, order)) = self
                .graph
                .attributes
                .iter_mut()
                .find(|(name, _)| name == "nodeorder")
            {
                order.push(' ');
                order.push_str(&variable.id);
            }
        }
        self.graph.variables.push(variable);
        Ok(())
    }

    /// Sets the display name of the variable with this **id** (`None` removes it). The
    /// parameter is the id of the variable, not its display name.
    ///
    /// Fails with [`EditError::UnknownVariable`] when the graph holds no variable with the id.
    /// The `name` attribute of the variable is kept in step with the typed field, and the
    /// attribute list stays in the order the reader produces it (the sorted order of the plain
    /// attribute names, which is the order every attribute of a GINsim document has; a name with
    /// a namespace prefix on an interpreted element — which the GINsim software never writes —
    /// may come back in a different order when the model is read again).
    pub fn set_variable_name(&mut self, id: &str, name: Option<&str>) -> Result<(), EditError> {
        let found = self
            .graph
            .variables
            .iter_mut()
            .find(|existing| existing.id == id)
            .ok_or_else(|| EditError::UnknownVariable { id: id.to_string() })?;
        found.name = name.map(str::to_string);
        match name {
            Some(name) => match found
                .attributes
                .iter_mut()
                .find(|(attribute, _)| attribute == "name")
            {
                Some((_, value)) => *value = name.to_string(),
                None => found
                    .attributes
                    .push(("name".to_string(), name.to_string())),
            },
            None => found
                .attributes
                .retain(|(attribute, _)| attribute != "name"),
        }
        found.attributes.sort_by(|(a, _), (b, _)| a.cmp(b));
        Ok(())
    }

    /// Adds an edge to the graph, built with [`Edge::builder`](crate::Edge::builder).
    ///
    /// Fails with [`EditError::UnknownVariable`] when the edge's source or target is not a
    /// variable of the graph: an edge between variables the graph does not hold is not a model
    /// the format can read back. The edges keep the order they were added in.
    pub fn add_edge(&mut self, edge: Edge) -> Result<(), EditError> {
        for endpoint in [&edge.source, &edge.target] {
            if !self
                .graph
                .variables
                .iter()
                .any(|variable| variable.id == *endpoint)
            {
                return Err(EditError::UnknownVariable {
                    id: endpoint.clone(),
                });
            }
        }
        self.graph.edges.push(edge);
        Ok(())
    }

    /// Replaces the expression rules of the variable with this **id** (the parameter is the id,
    /// not the display name).
    ///
    /// This is the way to change the expression-based update function of an existing variable.
    /// An empty `terms` removes the expression rules; the variable keeps its parameter entries,
    /// and a variable left with neither has no update function to read (the semantics report
    /// `no-update-rule` for it). Each [`ExpressionTerm`] validates its own conditions when it is
    /// built ([`ExpressionTerm::new`]), so no list of well-built terms can produce an invalid
    /// value.
    ///
    /// Fails with [`EditError::UnknownVariable`] when the graph holds no variable with the id.
    pub fn set_expression_terms(
        &mut self,
        id: &str,
        terms: Vec<ExpressionTerm>,
    ) -> Result<(), EditError> {
        self.graph
            .variables
            .iter_mut()
            .find(|existing| existing.id == id)
            .ok_or_else(|| EditError::UnknownVariable { id: id.to_string() })?
            .terms = terms;
        Ok(())
    }

    /// Replaces the parameter entries of the variable with this **id** (the parameter is the id,
    /// not the display name).
    ///
    /// This is the way to change the parameter-based update function of an existing variable;
    /// see [`GinsimModel::set_expression_terms`] for the expression-based one. An empty list
    /// removes the parameter entries.
    ///
    /// Fails with [`EditError::UnknownVariable`] when the graph holds no variable with the id.
    pub fn set_parameters(
        &mut self,
        id: &str,
        parameters: Vec<ParameterEntry>,
    ) -> Result<(), EditError> {
        self.graph
            .variables
            .iter_mut()
            .find(|existing| existing.id == id)
            .ok_or_else(|| EditError::UnknownVariable { id: id.to_string() })?
            .parameters = parameters;
        Ok(())
    }

    /// Removes the variable with this **id** and returns it.
    ///
    /// The edges that touch the variable go with it (an edge between variables the graph does
    /// not hold is not a model the format can read back), and the `nodeorder` attribute and the
    /// order the reader derives lose the id, keeping the order of everything else.
    ///
    /// Fails with [`EditError::UnknownVariable`] when the graph holds no variable with the id.
    pub fn remove_variable(&mut self, id: &str) -> Result<Variable, EditError> {
        let position = self
            .graph
            .variables
            .iter()
            .position(|existing| existing.id == id)
            .ok_or_else(|| EditError::UnknownVariable { id: id.to_string() })?;
        let variable = self.graph.variables.remove(position);
        self.graph
            .edges
            .retain(|edge| edge.source != id && edge.target != id);
        self.graph.node_order.retain(|ordered| ordered != id);
        if let Some((_, order)) = self
            .graph
            .attributes
            .iter_mut()
            .find(|(name, _)| name == "nodeorder")
        {
            let kept: Vec<&str> = order
                .split_whitespace()
                .filter(|ordered| ordered != &id)
                .collect();
            *order = kept.join(" ");
        }
        Ok(variable)
    }

    /// Removes and returns the edge at position `index` of [`GinmlGraph::edges`], in the order
    /// the graph keeps them.
    ///
    /// Fails with [`EditError::IndexOutOfRange`] when there is no such edge.
    pub fn remove_edge(&mut self, index: usize) -> Result<Edge, EditError> {
        if index >= self.graph.edges.len() {
            return Err(EditError::IndexOutOfRange {
                index,
                len: self.graph.edges.len(),
            });
        }
        Ok(self.graph.edges.remove(index))
    }

    /// Sets the initial conditions of the model: the named states and the inputs of the
    /// `initialState` entry. [`None`] removes the entry and the conditions.
    ///
    /// The entry is regenerated from the conditions, so writing the model writes the conditions
    /// and reading the result back gives equal conditions. An entry the model already holds
    /// keeps its place in the archive; otherwise the entry is appended at the end.
    pub fn set_initial_conditions(&mut self, conditions: Option<InitialConditions>) {
        match &conditions {
            Some(conditions) => {
                let bytes = crate::write::render_initial_states(conditions).into_bytes();
                match self
                    .entries
                    .iter_mut()
                    .find(|entry| entry.name == INITIAL_STATE_ENTRY)
                {
                    Some(entry) => entry.bytes = bytes,
                    None => self.entries.push(ArchiveEntry {
                        name: INITIAL_STATE_ENTRY.to_string(),
                        bytes,
                    }),
                }
            }
            None => self
                .entries
                .retain(|entry| entry.name != INITIAL_STATE_ENTRY),
        }
        self.initial_conditions = conditions;
    }

    /// Sets the annotation of the graph itself: its links (the `xlink:href` values of the
    /// `<link>` elements of its link list) and its comment (the text of its `<comment>`
    /// element). The other content of the annotation — its attributes and its ignored children —
    /// is kept as it was.
    pub fn set_graph_annotations(&mut self, links: Vec<String>, comment: Option<&str>) {
        self.graph.annotations.links = links;
        self.graph.annotations.comment = comment.map(str::to_string);
    }

    /// Writes the model as the bytes of a `.zginml` archive.
    ///
    /// The model document is regenerated from the structured model; every other entry passes
    /// through byte for byte, in the order the model keeps them. The output is deterministic: the
    /// same model always gives the same bytes (see the `write` module documentation for the fixed
    /// zip metadata). Reading the result gives an equal model.
    pub fn write_bytes(&self) -> Vec<u8> {
        crate::write::write_zip(&self.write_parts())
    }

    /// Writes the model to the file at `path`.
    ///
    /// This function touches the file system; [`write_bytes`](Self::write_bytes) does not.
    pub fn write_path(&self, path: impl AsRef<Path>) -> std::io::Result<()> {
        std::fs::write(path, self.write_bytes())
    }

    /// The entries of the archive the model writes: `(name, bytes)` pairs in archive order.
    ///
    /// This is the writing of the multi-file form, the counterpart of [`read_parts`](Self::read_parts):
    /// the model document under the name it holds, and every other entry as the model keeps it.
    pub fn write_parts(&self) -> Vec<(String, Vec<u8>)> {
        let document =
            crate::write::render_document(&self.graph, &self.root_ignored, &self.document_type)
                .into_bytes();
        let mut parts: Vec<(String, Vec<u8>)> = Vec::with_capacity(self.entries.len() + 1);
        let mut document_written = false;
        for entry in &self.entries {
            if entry.name == self.model_document {
                parts.push((entry.name.clone(), document.clone()));
                document_written = true;
            } else {
                parts.push((entry.name.clone(), entry.bytes.clone()));
            }
        }
        if !document_written {
            parts.insert(0, (self.model_document.clone(), document));
        }
        parts
    }

    /// Every entry of the archive, in archive order.
    pub fn entries(&self) -> &[ArchiveEntry] {
        &self.entries
    }

    /// The entry with this name, when the archive holds one.
    pub fn find_entry(&self, name: &str) -> Option<&ArchiveEntry> {
        self.entries.iter().find(|entry| entry.name == name)
    }

    /// The entries that are not the model document and not the initial states: the content the
    /// model does not read — the perturbations, the simulation parameters, the bibliography — in
    /// archive order. They are kept exactly as the archive holds them.
    pub fn ignored_entries(&self) -> impl Iterator<Item = &ArchiveEntry> {
        self.entries
            .iter()
            .filter(|entry| entry.name != GINML_ENTRY && entry.name != INITIAL_STATE_ENTRY)
    }

    /// The elements of the document that sit beside the `<graph>` element, kept as written.
    pub fn ignored_elements(&self) -> &[crate::ignored::IgnoredElement] {
        &self.root_ignored
    }

    /// The graph the model holds: its variables, edges, rules, annotations, styles and layout.
    pub fn graph(&self) -> &GinmlGraph {
        &self.graph
    }

    /// The initial states and inputs of the model, when the archive holds an `initialState`
    /// entry that reads.
    pub fn initial_conditions(&self) -> Option<&InitialConditions> {
        self.initial_conditions.as_ref()
    }

    /// The document type declaration the model document carried, and how reading resolved it.
    pub fn document_type(&self) -> &DocumentType {
        &self.document_type
    }

    /// The name of the archive entry that holds the model document — the entry the writer
    /// regenerates; every other entry passes through byte for byte.
    pub fn model_document(&self) -> &str {
        &self.model_document
    }

    /// The update function of the variable with this id, from the rules the file gives it.
    ///
    /// A variable that carries both encodings of the update function — expression rules and
    /// parameter entries — gets the level-wise maximum of the two functions, the rule the
    /// format's own behaviour establishes (see `docs/ginsim-semantics.md`);
    /// [`expression_update_function`](Self::expression_update_function) and
    /// [`parameter_update_function`](Self::parameter_update_function) read the two encodings
    /// apart.
    ///
    /// Fails with a [`ParseError`] holding every problem of the rules: a reference the graph does
    /// not determine, an interaction that matches no edge, a variable with no update rule at all.
    pub fn update_function(&self, variable: &str) -> Result<UpdateFunction, ParseError> {
        crate::semantics::update_function(&self.graph, variable)
    }

    /// The update function of the variable with this id from its expression rules alone, or
    /// [`None`] when it carries no expression rule.
    ///
    /// Fails as [`update_function`](Self::update_function) does, for the expressions alone.
    pub fn expression_update_function(
        &self,
        variable: &str,
    ) -> Result<Option<UpdateFunction>, ParseError> {
        crate::semantics::expression_update_function(&self.graph, variable)
    }

    /// The update function of the variable with this id from its parameter entries alone — the
    /// entries and the implicit entry of its base value — or [`None`] when it carries no
    /// parameter entry and no base value.
    ///
    /// Fails as [`update_function`](Self::update_function) does, for the entries alone.
    pub fn parameter_update_function(
        &self,
        variable: &str,
    ) -> Result<Option<UpdateFunction>, ParseError> {
        crate::semantics::parameter_update_function(&self.graph, variable)
    }
}

/// Finds the model document among the archive entries.
fn find_ginml_entry(entries: &[ArchiveEntry]) -> Result<(String, String), Vec<Diagnostic>> {
    if let Some(entry) = entries.iter().find(|entry| entry.name == GINML_ENTRY) {
        return decode(entry);
    }
    let ginml: Vec<&ArchiveEntry> = entries
        .iter()
        .filter(|entry| entry.name.ends_with(".ginml"))
        .collect();
    match ginml.len() {
        0 => Err(vec![Diagnostic::new(
            "missing-model-document",
            Severity::Error,
            Span::new(0, 0),
            Position::new(1, 1),
            format!(
                "the archive holds no model document: no `{GINML_ENTRY}` entry and no `*.ginml` \
                 entry"
            ),
        )]),
        1 => decode(ginml[0]),
        _ => Err(vec![Diagnostic::new(
            "missing-model-document",
            Severity::Error,
            Span::new(0, 0),
            Position::new(1, 1),
            format!(
                "the archive holds {} `*.ginml` entries and none named `{GINML_ENTRY}`; the model \
                 document is ambiguous",
                ginml.len()
            ),
        )]),
    }
}

/// Decodes one archive entry as UTF-8 text.
fn decode(entry: &ArchiveEntry) -> Result<(String, String), Vec<Diagnostic>> {
    match std::str::from_utf8(&entry.bytes) {
        Ok(text) => Ok((entry.name.clone(), text.to_string())),
        Err(_) => Err(vec![Diagnostic::new(
            "entry-not-utf8",
            Severity::Error,
            Span::new(0, 0),
            Position::new(1, 1),
            format!(
                "the model document `{}` is not valid UTF-8; the format holds its documents as \
                 UTF-8",
                entry.name
            ),
        )]),
    }
}

/// Reads the `initialState` entry: the named initial states and inputs it holds.
///
/// A entry that does not parse is reported (`invalid-auxiliary-document`) and kept as bytes —
/// the model reads without initial states, and nothing is lost. Tokens of a state's value that
/// are not a variable name and a level are reported (`malformed-initial-assignment`) and kept in
/// the condition's malformed list.
fn read_initial_states(
    entry: &ArchiveEntry,
    warnings: &mut Vec<Diagnostic>,
) -> Option<InitialConditions> {
    let text = match std::str::from_utf8(&entry.bytes) {
        Ok(text) => text,
        Err(_) => {
            warnings.push(Diagnostic::new(
                "invalid-auxiliary-document",
                Severity::Warning,
                Span::new(0, 0),
                Position::new(1, 1),
                format!(
                    "the `{}` entry is not valid UTF-8; the model reads without initial states, \
                     and the entry stays as bytes",
                    entry.name
                ),
            ));
            return None;
        }
    };
    let document = match biodivine_lib_xml_dom::Document::parse_string(text) {
        Ok(document) => document,
        Err(e) => {
            warnings.push(Diagnostic::new(
                "invalid-auxiliary-document",
                Severity::Warning,
                Span::new(0, 0),
                Position::new(1, 1),
                format!(
                    "the `{}` entry is not well-formed XML ({e}); the model reads without initial \
                     states, and the entry stays as bytes",
                    entry.name
                ),
            ));
            return None;
        }
    };
    let Some(root) = document.root() else {
        warnings.push(Diagnostic::new(
            "invalid-auxiliary-document",
            Severity::Warning,
            Span::new(0, 0),
            Position::new(1, 1),
            format!(
                "the `{}` entry holds no root element; the model reads without initial states",
                entry.name
            ),
        ));
        return None;
    };
    if root.local_name() != "initialStates" {
        warnings.push(Diagnostic::new(
            "invalid-auxiliary-document",
            Severity::Warning,
            Span::new(0, 0),
            Position::new(1, 1),
            format!(
                "the `{}` entry holds a `<{}>` element; the format holds its initial states in an \
                 `<initialStates>` element",
                entry.name,
                root.local_name()
            ),
        ));
        return None;
    }

    let mut states = Vec::new();
    let mut inputs = Vec::new();
    for child in root.child_elements() {
        match child.local_name().as_ref() {
            "initialState" => states.push(read_initial_condition(&child, warnings)),
            "input" => inputs.push(read_initial_condition(&child, warnings)),
            _ => warnings.push(Diagnostic::new(
                "unexpected-element",
                Severity::Warning,
                Span::new(0, 0),
                Position::new(1, 1),
                format!(
                    "the `{}` entry holds an unexpected `<{}>` element; the entry stays as bytes \
                     and nothing is lost",
                    entry.name,
                    child.local_name()
                ),
            )),
        }
    }
    Some(InitialConditions { states, inputs })
}

/// Reads one `<initialState>` or `<input>` element.
fn read_initial_condition(
    element: &biodivine_lib_xml_dom::Element,
    warnings: &mut Vec<Diagnostic>,
) -> InitialCondition {
    let attributes: Vec<(String, String)> = element
        .attributes()
        .iter()
        .map(|(name, value)| (name.to_string(), value.as_str().to_string()))
        .collect();
    let find = |name: &str| {
        attributes.iter().find_map(|(key, value)| {
            let local = key
                .rsplit_once(':')
                .map_or(key.as_str(), |(_, local)| local);
            (local == name).then_some(value.as_str())
        })
    };
    for child in element.child_elements() {
        warnings.push(Diagnostic::new(
            "unexpected-element",
            Severity::Warning,
            Span::new(0, 0),
            Position::new(1, 1),
            format!(
                "an initial state element holds an unexpected `<{}>` element; the entry stays as \
                 bytes and nothing is lost",
                child.local_name()
            ),
        ));
    }
    let name = find("name").map(str::to_string);
    let value = find("value").unwrap_or_default().to_string();
    let mut assignments = Vec::new();
    let mut malformed = Vec::new();
    for token in value.split_whitespace() {
        match token.split_once(';') {
            Some((variable, level)) if !variable.is_empty() => match level.parse::<u32>() {
                Ok(level) => assignments.push(LevelAssignment {
                    variable: variable.to_string(),
                    level,
                }),
                Err(_) => malformed.push(token.to_string()),
            },
            _ => malformed.push(token.to_string()),
        }
    }
    for token in &malformed {
        warnings.push(Diagnostic::new(
            "malformed-initial-assignment",
            Severity::Warning,
            Span::new(0, 0),
            Position::new(1, 1),
            format!(
                "an initial state holds the token `{token}`, which is not a variable name and a \
                 level separated by `;`; the token stays in the condition as written"
            ),
        ));
    }
    InitialCondition {
        name,
        value,
        assignments,
        malformed,
    }
}
