//! The model: the whole archive — every entry, the graph document, the initial states and the
//! document type declaration.

use std::path::Path;

use biodivine_lib_io_core::{Diagnostic, ParseError, Parsed, Position, Severity, Span};

use crate::archive::{ArchiveEntry, read_archive};
use crate::document::{self, DocumentWalk};
use crate::error::ReadError;
use crate::initial::{InitialCondition, InitialConditions, LevelAssignment};
use crate::options::ReadOptions;
use crate::semantics::UpdateFunction;
use crate::types::GinmlGraph;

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
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct GinsimModel {
    pub(crate) entries: Vec<ArchiveEntry>,
    pub(crate) graph: GinmlGraph,
    pub(crate) root_ignored: Vec<crate::ignored::IgnoredElement>,
    pub(crate) initial_conditions: Option<InitialConditions>,
    pub(crate) document_type: crate::dtd::DocumentType,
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
            },
            warnings,
        ))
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
    pub fn document_type(&self) -> &crate::dtd::DocumentType {
        &self.document_type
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

    /// The update function of the variable with this id from its parameter entries alone, or
    /// [`None`] when it carries no parameter entry.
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
