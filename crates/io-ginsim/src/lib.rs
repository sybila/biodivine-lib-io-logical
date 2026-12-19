//! Reading the GINsim format: a zip archive (a `.zginml` file) that holds a GINML document — a
//! GXL graph extended by the GINsim project — together with the initial states, the perturbations
//! and the other files GINsim keeps beside the model.
//!
//! # What the format can express
//!
//! A GINsim archive holds, under `GINsim-data/`:
//!
//! - `regulatoryGraph.ginml` — the model: a `<graph>` of `<node>` elements (variables, with a
//!   maximum level, a display name and an input flag) and `<edge>` elements (regulations, with
//!   the levels of the source at which they act and a sign, or a per-level list of signs in the
//!   `effects` attribute);
//! - two encodings of the update function of a node, both allowed at once: `<parameter>` entries
//!   that name the incoming edges whose presence selects a level (the edges of the graph — a
//!   level written after a colon in an expression, `A:1`, refers to an *edge* from `A`, not to a
//!   threshold), and `<value>` elements that hold the Boolean or multi-valued *expression* of a
//!   level;
//! - annotations (links and comments) on the graph, the nodes and the edges;
//! - named node and edge styles, and the layout of every element, written in either of the two
//!   representations the format uses (the attributes of GINsim 3, or the shape children —
//!   `<rect>`, `<ellipse>`, `<point>`, `<polyline>` — of GINsim 2);
//! - `initialState` — the named initial states and the values of the inputs;
//! - and, beside the model, the files GINsim keeps for its own tools: `mutant` (the
//!   perturbations), `reg2dyn_parameters` and `avatar_parameters` (simulation parameters),
//!   `modelSimplifier`, `biblio`.
//!
//! The document declares its document type — `<!DOCTYPE gxl SYSTEM "...">` — naming one of the
//! DTDs of the GINML format. Reading resolves the declaration against a local table of the
//! identifiers GINsim writes; **no reading path ever fetches anything** (see [`DtdResolver`]).
//!
//! # What this crate supports
//!
//! - reading a `.zginml` archive — [`GinsimModel::read_bytes`], [`GinsimModel::read_path`] or,
//!   for an archive the caller already unpacked, [`GinsimModel::read_parts`] — with limits on the
//!   archive size and the document depth that [`ReadOptions`] raises;
//! - writing it back — [`GinsimModel::write_bytes`], [`GinsimModel::write_path`] or, in the
//!   multi-file form, [`GinsimModel::write_parts`]: the model document is regenerated from the
//!   structured model, every other archive entry (the initial states, the perturbations, the
//!   simulation parameters, the bibliography) passes through byte for byte, and the output is
//!   deterministic — the same model always gives the same bytes;
//! - editing a model in place — [`GinsimModel::new`] builds an empty model, [`Variable::builder`]
//!   builds a variable, [`GinsimModel::add_variable`] and [`GinsimModel::set_variable_name`]
//!   change the graph, and writing saves everything back, including the entries and the ignored
//!   content the model does not interpret;
//! - the whole model: variables, edges with their effects, both kinds of update function,
//!   annotations, styles, both layout representations, initial states and inputs;
//! - the semantics of the rules: [`GinsimModel::update_function`] reads the update behaviour of a
//!   variable into an [`UpdateFunction`] — ordered terms over conditions on levels — from the
//!   expression rules, from the parameter entries, or from both, by the rule the format's own
//!   behaviour establishes; `docs/ginsim-semantics.md` documents the semantics with its evidence;
//! - everything else the archive holds, kept as it was: every entry as bytes, and the elements
//!   inside the document that the model does not interpret as ignored content, so that writing a
//!   model back gives the archive it came from and a conversion can report what it did not carry
//!   over.
//!
//! # Writing, equality and the document type
//!
//! Two models are equal when everything they hold is equal — the structured graph, the ignored
//! elements, the initial conditions, the document type declaration, and every archive entry
//! except the bytes of the model document entry. The document is regenerated from the structured
//! model on writing (whitespace between elements, attribute order and the formatting of the
//! document are the writer's own; they are not model content), and reading what was written gives
//! an equal model: for every model `m`, `read(write(m))` equals `m`.
//!
//! A written document declares its document type exactly as the model holds it — the identifier
//! the file wrote — and a model built with [`GinsimModel::new`] declares the GINML 2.2
//! identifier of the local table. No writing path resolves a document type or fetches anything.
//!
//! # What this crate does not support
//!
//! - the conversion to and from other model formats: that is the business of
//!   `biodivine-lib-io-logical`, whose `ginsim` feature brings this crate in.
//!
//! # The vocabulary
//!
//! The model uses the words of the format and gives the translation: a **node** is a *variable*,
//! an **edge** is a *regulation*, a **parameter** entry and a **value** element are the two
//! *update function* encodings of the format, an **annotation** is an *annotation*, and every
//! problem of a reading is a **diagnostic** with a stable kebab-case code, listed below.
//!
//! # Diagnostic codes
//!
//! Errors (the reading fails; the [`biodivine_lib_io_core::ParseError`] holds every one of them):
//!
//! - `invalid-archive` — the bytes are not a readable zip, or an entry of it cannot be read;
//! - `encrypted-entry` — an entry of the archive is encrypted; the format does not use encryption;
//! - `archive-limit-exceeded` — the archive crosses a limit of [`ReadOptions`] (entry count, entry
//!   size or total size);
//! - `entry-not-utf8` — the model document is not valid UTF-8;
//! - `invalid-xml` — the model document is not well-formed XML;
//! - `invalid-document` — the document holds no `<gxl>` root, no `<graph>`, or a node, edge or
//!   graph without the attributes the format requires to key it;
//! - `missing-model-document` — the archive holds no model document;
//! - `invalid-document-type` — the document type declaration is not readable.
//!
//! Warnings (the reading succeeds; the [`biodivine_lib_io_core::Parsed`] value carries them):
//!
//! - `unresolvable-document-type` — the declaration names a document type the local table does
//!   not hold; the reading continues without it (nothing is ever fetched);
//! - `multiple-graph-documents` — the document holds more than one `<graph>` element; the model
//!   reads the first and keeps the rest as ignored content;
//! - `invalid-level` — a level attribute (`maxvalue`, `basevalue`, `val`, `minvalue`) holds
//!   something that is not a number; the format default is read and the attribute stays as
//!   written;
//! - `invalid-sign` — a `sign` attribute is not one of the four signs the format defines;
//! - `invalid-effects` — an `effects` attribute holds a pair that is not `level:sign`;
//! - `invalid-expression-term` — an `<exp>` element holds no `str` attribute;
//! - `invalid-annotation` — a `<link>` element holds no `xlink:href` attribute;
//! - `invalid-auxiliary-document` — the `initialState` entry does not read; the model reads
//!   without initial states and the entry stays as bytes;
//! - `unexpected-element` — an element holds a child the format does not give it (a style, an
//!   initial state); the document stays as bytes, so nothing is lost;
//! - `malformed-initial-assignment` — a token of an initial state is not a variable name and a
//!   level separated by `;`; the token stays in the condition as written.
//!
//! The functions that read the semantics of the rules
//! ([`GinsimModel::update_function`] and its two single-source companions) fail with a
//! [`biodivine_lib_io_core::ParseError`] holding every diagnostic they met:
//!
//! - `unknown-variable` — a reference names a variable the graph does not define;
//! - `ambiguous-edge-reference` — a reference matches more than one edge, or an interaction of a
//!   parameter entry matches more than one edge; the edge it names is not determined;
//! - `invalid-reference` — a reference is malformed: a colon with no level, or a level that does
//!   not fit in 32 bits;
//! - `unexpected-constant` — an expression holds a number; the expressions of the format have no
//!   constants;
//! - `invalid-expression-operator` — an expression applies a prefix or binary operator the
//!   expressions of the format do not define (only `!`, `&` and `|` are);
//! - `unresolvable-interaction` — an interaction of a parameter entry matches neither an edge id
//!   nor a pair of variables the graph holds;
//! - `no-update-rule` — the variable carries neither expression rules, parameter entries nor a
//!   base value, so it has no update function to read.
//!
//! # Example
//!
//! ```
//! use biodivine_lib_io_ginsim::{Edge, ExpressionTerm, GinsimModel, Sign, Variable};
//!
//! // Build a two-variable model, edit one update function, write it and read it back.
//! let mut model = GinsimModel::new();
//! model
//!     .add_variable(
//!         Variable::builder("A").with_expression_term(1, ["B"]).build(),
//!     )
//!     .expect("a fresh graph");
//! model.add_variable(Variable::builder("B").build()).expect("a fresh graph");
//! model
//!     .add_edge(Edge::builder("B", "A").with_sign(Sign::Positive).build())
//!     .expect("both variables exist");
//!
//! // The edit: `A` now updates to `!B`.
//! model
//!     .set_expression_terms("A", vec![ExpressionTerm::new(1, vec!["!B".to_string()])])
//!     .expect("A exists");
//!
//! let bytes = model.write_bytes();
//! let again = GinsimModel::read_bytes(&bytes)
//!     .expect("the written archive holds a model")
//!     .into_value();
//! assert_eq!(again, model);
//! ```
//!
//! [`DtdResolver`]: crate::DtdResolver

mod archive;
mod document;
mod dtd;
mod error;
mod ignored;
mod initial;
mod model;
mod options;
mod semantics;
mod types;
mod write;

pub use crate::archive::ArchiveEntry;
pub use crate::dtd::{
    BundledGinmlDtds, DocumentType, DtdResolver, GinmlVersion, ResolvedDocumentType,
};
pub use crate::error::{EditError, ReadError};
pub use crate::ignored::{IgnoredChild, IgnoredElement};
pub use crate::initial::{InitialCondition, InitialConditions, LevelAssignment};
pub use crate::model::GinsimModel;
pub use crate::options::{
    DEFAULT_MAX_DOCUMENT_DEPTH, DEFAULT_MAX_ENTRIES, DEFAULT_MAX_ENTRY_BYTES,
    DEFAULT_MAX_TOTAL_BYTES, ReadOptions,
};
pub use crate::semantics::{ComparisonOperator, Condition, UpdateFunction, UpdateTerm};
pub use crate::types::{
    Annotations, Edge, EdgeBuilder, EdgeEffect, EdgeLayout, EdgeLayoutKind, ExpressionTerm,
    GinmlGraph, NodeLayout, NodeLayoutKind, NodeShapeGeometry, ParameterEntry, Sign, Style,
    Variable, VariableBuilder,
};
