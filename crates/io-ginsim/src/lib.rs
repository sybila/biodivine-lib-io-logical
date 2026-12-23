//! Reading and writing models of [GINsim](https://ginsim.github.io), a tool for logical models of
//! regulatory networks.
//!
//! GINsim saves a model as a `.zginml` file. This is a ZIP archive with the document
//! `GINsim-data/regulatoryGraph.ginml`, which contains the model, and with files for other data,
//! such as initial states. The document can also be a file of its own, with the extension `.ginml`.
//! It is written in GINML, a format based on XML:
//!
//! ```xml
//! <gxl xmlns:xlink="http://www.w3.org/1999/xlink">
//!   <graph class="regulatory" id="example" nodeorder="A B">
//!     <node id="A" maxvalue="2" input="true"/>
//!     <node id="B" maxvalue="1">
//!       <value val="1"><exp str="A &amp; !B"/></value>
//!     </node>
//!     <edge id="A:B" from="A" to="B" minvalue="2" sign="positive"/>
//!     <edge id="B:B" from="B" to="B" minvalue="1" sign="negative"/>
//!   </graph>
//! </gxl>
//! ```
//!
//! # Example
//!
//! This example reads a model and computes an update function. The edge from `A` to `B` needs level
//! 2 of `A`, so `A` in the expression means `A >= 2`.
//!
//! ```
//! use biodivine_lib_io_ginsim::GinsimModel;
//!
//! let file = r#"<gxl><graph class="regulatory" id="example" nodeorder="A B">
//!     <node id="A" maxvalue="2" input="true"/>
//!     <node id="B" maxvalue="1"><value val="1"><exp str="A &amp; !B"/></value></node>
//!     <edge id="A:B" from="A" to="B" minvalue="2" sign="positive"/>
//!     <edge id="B:B" from="B" to="B" minvalue="1" sign="negative"/>
//! </graph></gxl>"#;
//! // This also accepts the content of a `.zginml` file.
//! let model = GinsimModel::read_bytes(file.as_bytes()).expect("valid").into_value();
//!
//! assert!(model.find_variable("A").expect("it exists").is_input());
//! let function = model.update_function("B").expect("valid").expect("there is a function");
//! assert_eq!(function.terms()[0].to_string(), "1: A >= 2 & !(B >= 1)");
//!
//! // The value of the function when both variables have level 2 or 0.
//! assert_eq!(function.evaluate(|variable| if variable == "A" { 2 } else { 0 }), 1);
//! ```
//!
//! # What to read next
//!
//! - [`GinsimModel`] is the content of a file. It has methods to read, change and write models.
//! - [`Variable`] and [`Edge`] are the parts of the network, and [`Sign`] is the effect of an edge.
//! - [`ExpressionTerm`] and [`Parameter`] are the two ways to describe an update function, and
//!   [`dialect`] gives the rules for expressions.
//! - [`UpdateFunction`] and [`UpdateTerm`] are the meaning of both, without references to edges.
//! - [`InitialState`] is a named set of initial states, and [`Annotation`] has links and a comment.
//! - [`XmlElement`] and [`XmlNode`] give access to content without methods of its own, such as
//!   colors. [`ArchiveEntry`] is a file in the archive that this crate does not interpret.
//! - [`ReadOptions`] has the limits for the size of an archive.
//! - [`ModelError`] says why a change of a model was rejected, [`ReadError`] why a file could not
//!   be read, and [`ParseError`] contains the problems in the content of a file.
//!
//! The types for expressions and diagnostics come from the crate `biodivine-lib-io-core`, which is
//! shared by the libraries for all formats. This crate exports the ones that appear in its API.
//!
//! # Update functions
//!
//! A variable has levels from 0 to a highest level. Its update function selects the level to which
//! the variable moves. The format has two ways to describe it, and a variable can use both:
//!
//! - *Expression terms* (the elements `value` and `exp`) have a level and one or more expressions.
//!   The term applies when at least one of its expressions holds.
//! - *Logical parameters* (the elements `parameter`) have a level and a list of active
//!   interactions. The attribute `basevalue` is a parameter without interactions.
//!
//! The value of the function is the highest level of all terms and parameters that apply, and 0 when
//! none does. A variable without any of them has no update function. Inputs keep their level; if a
//! file gives an input an update function, [`GinsimModel::update_function`] still returns it, but it
//! has no effect.
//!
//! ## Edges
//!
//! An edge is *active* when the level of its source is at least `minvalue` (1 when it is missing)
//! and at most `maxvalue` (no limit when it is missing). There can be several edges between the same
//! variables. For example, this source has a different effect at level 1 than at the levels above:
//!
//! ```xml
//! <edge id="A:B:1" from="A" to="B" minvalue="1" maxvalue="1" sign="positive"/>
//! <edge id="A:B:2" from="A" to="B" minvalue="2" sign="negative"/>
//! ```
//!
//! ## References
//!
//! An expression has the operators `!`, `&` and `|`, parentheses, and references to variables.
//! There are no constants. A reference is about the edges from that variable to the one with the
//! expression:
//!
//! | reference | condition | meaning with the edges above |
//! | --- | --- | --- |
//! | `A:2`, and there is an edge from `A` with `minvalue="2"` | this edge is active | `A >= 2` |
//! | `A:3`, and there is no such edge | `A` has exactly this level | `A == 3` |
//! | `A` | `A` has at least the lowest level with an effect | `A >= 1` |
//!
//! A level after a colon therefore selects an **edge**, and is not a threshold: with the edges
//! above, `A:1` means `A >= 1 & A <= 1`. The edge must have the attribute `minvalue`; an edge
//! without it is not selected by `A:1`. The number is also not the one at the end of the identifier
//! of the edge.
//!
//! For a reference without a level, the lowest level with an effect is the lowest `minvalue` of the
//! edges. When an edge has no `minvalue`, it is the lowest level in its attribute `effects`, or 1.
//! It is also 1 when there is no edge.
//!
//! ## Parameters
//!
//! A parameter applies when all its interactions are active, and **all other edges to the variable
//! are not active**. [`Parameter`] lists the forms of an interaction. An interaction that is a level
//! of a variable decides about all edges from this variable.
//!
//! For example, let `B` have the two edges above and an edge from `C`. The parameter with the
//! interaction `A:B:2` applies when `A >= 2 & C <= 0`. The base level applies when
//! `A <= 0 & C <= 0`.
//!
//! These rules agree with the SBML files that GINsim exports.
//!
//! # What is kept in a file
//!
//! A model that is written and read again is equal to the original one. When a model is read,
//! changed and written, all content that was not changed is kept. This includes the layout, the
//! styles, unknown elements and attributes, and the other files in the archive.
//! [`GinsimModel::unknown_elements`] and [`GinsimModel::other_entries`] list the content that this
//! crate does not interpret, for example to report what a conversion loses.
//!
//! Only these details are not kept: whitespace between elements, the order of attributes, comments
//! of XML (`<!-- -->`), the position of variables and edges relative to other elements, and document
//! type declarations with other parts than a `SYSTEM` identifier. The identifier is never used to
//! load a file.
//!
//! A file can also contain a graph of another class, for example the result of a simulation. Such
//! graphs are not models, and are reported as errors.
//!
//! # Diagnostic codes
//!
//! The problems of a file have no useful position, because the XML parser does not provide it.
//! Their position is always line 1 and column 1, and the message names the variable or the edge.
//!
//! | code | severity | meaning |
//! | --- | --- | --- |
//! | `invalid-archive` | error | the file is not a valid ZIP archive, or uses an unsupported feature |
//! | `archive-limit-exceeded` | error | the archive is larger than [`ReadOptions`] allow |
//! | `missing-model-document` | error | the archive has no `.ginml` document, or several with other names |
//! | `invalid-xml` | error | the document is not valid XML |
//! | `document-too-deep` | error | more than 100 elements contain each other |
//! | `invalid-document` | error | a required element or attribute is missing, or the graph is not a model |
//! | `duplicate-variable` | error | two variables have the same identifier |
//! | `unknown-variable` | error | the source or the target of an edge does not exist |
//! | `invalid-document-type` | warning | the document type declaration is ignored |
//! | `multiple-graphs` | warning | only the first graph is used |
//! | `invalid-id` | warning | expressions cannot refer to the variable |
//! | `invalid-level` | warning | a level is not a number; it is ignored |
//! | `invalid-sign` | warning | the sign of an edge is not known; it is ignored |
//! | `invalid-effect` | warning | an item of `effects` is not a level with a sign; it is ignored |
//! | `invalid-expression` | warning | an element `exp` has no expression; it is ignored |
//! | `invalid-link` | warning | a link has no target; it is ignored |
//! | `invalid-initial-state` | warning | an initial state, or the whole file with them, is ignored |
//!
//! Update functions are checked when they are computed. Then all problems are errors. The position
//! is the one in the expression, if there is one:
//!
//! | code | meaning |
//! | --- | --- |
//! | `unknown-variable` | the variable does not exist |
//! | `invalid-reference` | there is something else than a level after a colon |
//! | `ambiguous-reference` | a reference or an interaction fits more than one edge |
//! | `unknown-edge` | an interaction does not fit any edge to the variable |
//! | `too-many-parameters` | the number of parameters times the total length of the names of the sources of all edges is above 10,000,000 |
//! | `expression-too-deep` | a condition is nested too deeply |
//!
//! Problems in the syntax of an expression have the codes that are listed in the documentation of
//! `biodivine-lib-io-core`.

mod annotation;
mod archive;
mod edge;
mod error;
mod expression;
mod initial_state;
mod model;
mod parser;
#[cfg(test)]
mod tests;
mod update_function;
mod variable;
mod xml;

pub use crate::annotation::Annotation;
pub use crate::archive::{ArchiveEntry, ReadOptions};
pub use crate::edge::{Edge, Sign};
pub use crate::error::{ModelError, ReadError};
pub use crate::expression::dialect;
pub use crate::initial_state::InitialState;
pub use crate::model::GinsimModel;
pub use crate::update_function::{UpdateFunction, UpdateTerm};
pub use crate::variable::{ExpressionTerm, Parameter, Variable};
pub use crate::xml::{XmlElement, XmlNode};
pub use biodivine_lib_io_core::{
    Diagnostic, Dialect, Expression, ParseError, Parsed, Position, Severity, Span,
};
