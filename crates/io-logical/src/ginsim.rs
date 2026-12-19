//! Conversion between the GINsim format and the common [`LogicalModel`].
//!
//! A GINsim model is a `.zginml` archive: the graph document with its nodes and edges, the
//! `initialState` entry with the named initial states, and the entries beside them — the
//! perturbations, the simulation parameters, the bibliography — that the model crate keeps as
//! bytes. The crate that reads and writes the format is [`biodivine_lib_io_ginsim`]; this module
//! converts between its model and the common one.
//!
//! # What the conversion does
//!
//! [`to_logical`] reads a model into the common model. The nodes keep their document order and
//! become variables: their id is the identifier, their `name` attribute the display name, and
//! their `maxvalue` the maximum level. A node that carries the `input` flag becomes an input —
//! an unknown update function — and a rule the flag leaves behind is a report entry, never a
//! function. Every other variable gets the update function the format gives it: the terms of the
//! expression rules and of the parameter entries — including the implicit entry of a `basevalue`
//! — ordered by descending level, first match winning, which is the level-wise maximum of the two
//! encodings the rule the crate's evidence establishes gives (see the semantics document of the
//! format crate); a variable that carries both encodings is a report entry, because the merged
//! table is not either source. A variable that carries no rule at all keeps an unknown function
//! and is a report entry. The initial states become the initial levels of the variables when the
//! entry holds a single state (and a single input condition); several named states have no
//! counterpart in the common model and are report entries. The edges become regulations — their
//! endpoints, their `minvalue` as the threshold, their sign — and the annotations of a node
//! become the annotations of its variable: a link is a qualifier–resource pair with the
//! qualifier `link`, and a comment is a note. The graph's own annotations become the annotations
//! of the model as a whole the same way.
//!
//! Everything the common model has no place for is a report entry, never a silent loss: the
//! layout of a node or an edge, the named styles, the attributes and the ignored content of an
//! element, the annotations and the layout of an edge, the `maxvalue` of an edge (a regulation
//! has one threshold, not a range), the per-level `effects` of an edge that carries no sign, the
//! id and the class of the graph, the document type declaration when it is not the GINML 2.2
//! identifier the format crate declares by default, and — the entries the section on conversions
//! asks for — every archive entry that is not the model document or the initial states: the
//! perturbations, the simulation parameters, the bibliography.
//!
//! [`from_logical`] writes a common model back as a GINsim model. The variables keep their order,
//! their maximum level, their display name and their initial levels; an input stays an input
//! (`input="true"`, no rule), and a variable whose function is unknown and that something
//! regulates is written without a rule, which is what the format holds for such a variable. The
//! update functions are written in the **expression encoding**: every term becomes a `<value>`
//! element whose `<exp>` holds the term's condition as an expression of the format. The
//! expressions of the format are Boolean formulas over *references*, and a reference is resolved
//! against the *edges* of the graph — a level written after a colon names an edge of that shape,
//! not a threshold — so a condition is written as a reference into an edge the conversion
//! creates for it: `x >= k` becomes the reference `x:k` naming an edge from `x` to the target
//! whose explicit `minvalue` is `k`, `x <= k` becomes `!(x:(k+1))`, and `x == k` becomes
//! `x:k & !(x:(k+1))` (and `x:k` alone when `k` is the maximum level of `x`, which the level
//! cannot exceed). The edges these references need are part of the written model; the model the
//! conversion writes carries them beside the edges of the regulations, which are written without
//! a threshold (a report entry) and with the sign of the regulation.
//!
//! The format reads the terms of a function back by descending level, first match winning — the
//! order the common model's terms keep is the order the format restores — so a conversion that
//! would write the terms in a different order is the error `terms-not-ordered` unless the
//! dynamics options allow it, which sorts them and reports `terms-reordered`. The format's
//! default level is `0`; a model whose default level is another value is the error
//! `default-level-not-expressible` unless the dynamics options allow it, which appends a term
//! with the constant condition `TRUE` at the default level and reports
//! `default-level-expressed-as-term`. A condition the format has no expression for — the
//! constants, which the grammar of the format does not have — is written as a tautology or a
//! contradiction over the variable of the term and reported (`constant-condition`); a call of an
//! uninterpreted function is the error `function-not-expressible`.
//!
//! # Names
//!
//! A GINsim *node id* may hold any text, but a *reference* inside an expression is an
//! identifier: it starts with a letter or an underscore and continues with letters, digits,
//! underscores and hyphens — a colon would split the reference at the wrong place. A variable
//! whose name is not such an identifier cannot be referenced, so the conversion refuses it by
//! default (`name-not-expressible`) and rewrites it injectively under [`Renaming::Allow`],
//! recording the mapping.
//!
//! # What the format can express, and what it cannot
//!
//! GINsim is a multi-valued format: every level the common model holds fits in a `maxvalue`, an
//! initial state and a term of the update function. It has no place for the position of a
//! variable beyond the order of the nodes (which the order preserves), for a regulation
//! essentiality (report entry), for an annotation qualifier other than `link` (report entry), or
//! for a call of an uninterpreted function (error). The annotations of the model as a whole
//! travel the same way: the `link` qualifiers become the links of the graph annotation and the
//! notes its comment; creators, contributors, dates and further notes are report entries.
//!
//! The comparison of the converters with GINsim's own SBML exports — the 49 models with a
//! multivalued export, the 50 with a booleanised one, and the examinations behind every
//! difference — is written in `docs/ginsim-export-comparison.md` of this crate.
//!
//! # Codes
//!
//! Report entries and errors produced here, in kebab-case:
//!
//! - `invalid-name` — a node whose id is empty, which the common model cannot name (an error).
//! - `duplicate-variable` — two nodes with the same id (an error; `to_logical`), or a variable
//!   the written graph already holds (an error; `from_logical`).
//! - `level-out-of-range` — a term level above the `maxvalue` of its node, which the common
//!   model does not hold (an error; `to_logical`).
//! - `unknown-variable` — a condition, a regulation or an initial state names a variable the
//!   model does not define (an error; `from_logical`), or an initial state names a variable the
//!   graph does not define (a report entry; `to_logical`).
//! - a rule the format could not read is reported under the code of the diagnostic of the
//!   format crate that refused it: `unknown-variable`, `ambiguous-edge-reference`,
//!   `invalid-reference`, `unexpected-constant` or `unresolvable-interaction` (an error;
//!   `to_logical`).
//! - `function-not-expressible` — a call of an uninterpreted function, which the format has no
//!   syntax for (an error; `from_logical`).
//! - `name-not-expressible` — a variable name that is not a GINsim expression identifier and
//!   that the rewriting options refuse (an error; `from_logical`).
//! - `renaming-failed` — the name rewriting found no valid name (an error; `from_logical`).
//! - `terms-not-ordered` — the terms of an update function are not ordered by descending level,
//!   which the format restores when it reads them back (an error unless the dynamics options
//!   allow it; `from_logical`).
//! - `default-level-not-expressible` — an update function whose default level is not `0`, which
//!   the format does not have (an error unless the dynamics options allow it; `from_logical`).
//! - `both-encoding-merged` — a variable that carries the expression rules and the parameter
//!   entries at once: the written function is their level-wise maximum, the rule GINsim's own
//!   exports follow (a report entry; `to_logical`).
//! - `input-rule-dropped` — a variable with the `input` flag that carries a rule anyway: the
//!   conversion treats it as an input and the rule is not written (a report entry;
//!   `to_logical`).
//! - `missing-update-rule` — a variable that is not an input and carries no rule of any kind:
//!   its function stays unknown (a report entry; `to_logical`).
//! - `initial-states-not-representable`, `initial-inputs-not-representable` — an initial state
//!   entry that holds several states (or several input conditions): the common model holds one
//!   initial level per variable, so none is set (a report entry; `to_logical`).
//! - `initial-state-name-dropped` — the name of an initial state (or input condition), which the
//!   common model has no place for (a report entry; `to_logical`).
//! - `initial-level-out-of-range` — an initial level above the `maxvalue` of its node (a report
//!   entry; `to_logical`).
//! - `malformed-initial-assignment` — a token of an initial state that is not a variable name
//!   and a level, kept as the format crate writes it and not converted (a report entry;
//!   `to_logical`).
//! - `edge-range-dropped` — an edge whose `maxvalue` bounds the levels it acts at: a regulation
//!   has one threshold, the lower one (a report entry; `to_logical`).
//! - `edge-effects-dropped` — an edge whose per-level `effects` carry signs it has no `sign`
//!   attribute for (a report entry; `to_logical`).
//! - `edge-annotation-dropped` — the annotations of an edge, which a regulation has no place
//!   for (a report entry; `to_logical`).
//! - `edge-layout-dropped`, `node-layout-dropped` — the layout of an edge or a node (a report
//!   entry; `to_logical`).
//! - `node-style-dropped`, `edge-style-dropped` — a named style the graph declares (a report
//!   entry; `to_logical`).
//! - `graph-identity-dropped` — the id and the class of the graph (a report entry;
//!   `to_logical`).
//! - `document-type-dropped` — the document type declaration of the model document, when it is
//!   not the GINML 2.2 identifier the written model declares (a report entry; `to_logical`).
//! - `variable-attribute-dropped` — an attribute of a node the format does not name (a report
//!   entry; `to_logical`).
//! - `annotation-attribute-dropped` — an attribute of an `<annotation>` element (a report
//!   entry; `to_logical`).
//! - `ignored-content` — an element the format crate does not interpret, kept as written (a
//!   report entry; `to_logical`).
//! - `non-model-archive-entry` — an archive entry that is not the model document and not the
//!   initial states: a perturbation, a simulation parameter, a bibliography (a report entry;
//!   `to_logical`).
//! - `regulation-threshold-dropped` — the threshold of a regulation: the written edge carries no
//!   `minvalue`, because the conditions of the update functions resolve their references against
//!   the edges the conversion creates for them, and a threshold on a regulation edge could make
//!   those references ambiguous (a report entry; `from_logical`).
//! - `essentiality-dropped` — an essentiality, which the format has no attribute for (a report
//!   entry; `from_logical`).
//! - `constant-condition` — a term whose condition is the constant `TRUE` or `FALSE` after
//!   normalisation: the format's expressions have no constants, so it is written as a tautology
//!   or a contradiction over the variable of the term (a report entry; `from_logical`).
//! - `terms-reordered`, `default-level-expressed-as-term` — the two rewrites the dynamics
//!   options allow, as above (report entries; `from_logical`).
//! - `constant-function-expressed-as-contradiction` *(entry)* — an update function whose terms
//!   cannot hold (it selects its default level `0` in every state): a node without a rule is read
//!   back without a function, so one term whose condition never holds is written (a report
//!   entry; `from_logical`).
//! - `renamed` — a name the rewriting rewrote, with the mapping (report entries; `from_logical`,
//!   the same code the other converters use).
//! - `annotation-unexpressible` — a qualifier or a note of a variable that the annotation of a
//!   node cannot hold: its links are `link` pairs and its comment one note (a report entry;
//!   `from_logical`).
//! - `unknown-model-qualifier` — a qualifier of the model's annotations other than `link`, which
//!   the annotation of the graph has no place for (a report entry; `from_logical`).
//! - `model-annotation-unexpressible` — a creator, a contributor, a date or a further note of
//!   the model's annotations, which the graph annotation cannot hold (a report entry;
//!   `from_logical`).
//!
//! # Example
//!
//! A model converts to GINsim and back, and the functions survive:
//!
//! ```
//! use biodivine_lib_io_logical::{
//!     ComparisonOperator, Condition, ConversionOptions, Level, LogicalModel, Regulation, Sign,
//!     Term, UpdateFunction, Variable, VariableName, ginsim,
//! };
//!
//! let a = VariableName::new("a").unwrap();
//! let b = VariableName::new("b").unwrap();
//! let mut model = LogicalModel::new();
//! model.add_variable(Variable::new(a.clone())).unwrap();
//! let mut b_variable = Variable::new(b.clone());
//! b_variable.set_max_level(Level::new(2)).unwrap();
//! model.add_variable(b_variable.clone()).unwrap();
//! model
//!     .add_regulation(Regulation::new(a.clone(), b.clone()).with_sign(Sign::Positive))
//!     .unwrap();
//! model
//!     .set_update_function(
//!         &b,
//!         UpdateFunction::Specified {
//!             terms: vec![Term::new(
//!                 Level::new(2),
//!                 Condition::comparison(a.clone(), ComparisonOperator::GreaterOrEqual, Level::new(1)),
//!             )],
//!             default_level: Level::new(0),
//!         },
//!     )
//!     .unwrap();
//!
//! let ginsim_model = ginsim::from_logical(&model, &ConversionOptions::default())
//!     .expect("the model expresses in GINsim")
//!     .into_value();
//! // The written model reads back: the archive the writing produced is a model.
//! let reread = biodivine_lib_io_ginsim::GinsimModel::read_bytes(&ginsim_model.write_bytes())
//!     .expect("the written archive reads")
//!     .into_value();
//! assert_eq!(reread, ginsim_model);
//! let back = ginsim::to_logical(&reread)
//!     .expect("the written model converts")
//!     .into_value();
//! let expected = model.find_variable(&b).unwrap().update_function().clone();
//! assert_eq!(
//!     back.find_variable(&b).unwrap().update_function(),
//!     &expected,
//!     "the update function survived the round trip"
//! );
//! ```

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use biodivine_lib_io_ginsim::{
    ComparisonOperator as GinmlOperator, Condition as GinmlCondition, Edge, EdgeLayoutKind,
    GinsimModel, InitialCondition, InitialConditions, NodeLayoutKind, Sign as GinmlSign,
    Variable as GinsimVariable,
};

use crate::annotations::{Annotation, Annotations};
use crate::condition::{ComparisonOperator, Condition};
use crate::conversion::{
    Conversion, ConversionOptions, ConversionReport, Dynamics, Renaming, ReportEntry,
};
use crate::error::ConversionError;
use crate::logical_model::LogicalModel;
use crate::name::{Level, VariableName};
use crate::regulation::{Essentiality, Regulation, Sign};
use crate::update::{Term, UpdateFunction};
use crate::variable::Variable;

/// The qualifier the conversion gives the links of a GINsim annotation.
const LINK_QUALIFIER: &str = "link";

/// The document type declaration the model the conversion writes declares.
const DEFAULT_DOCUMENT_TYPE: &str = "http://ginsim.org/GINML_2_2.dtd";

fn entry(code: &str, variable: Option<VariableName>, message: impl Into<String>) -> ReportEntry {
    ReportEntry::new(code, variable, message)
}

// -------------------------------------------------------------------------------------------------
// to_logical
// -------------------------------------------------------------------------------------------------

/// Reads a GINsim model into the common model.
///
/// The rules the conversion follows, and everything it reports, are in the [module
/// documentation](self).
pub fn to_logical(model: &GinsimModel) -> Result<Conversion<LogicalModel>, ConversionError> {
    let mut report: Vec<ReportEntry> = Vec::new();
    let mut errors: Vec<ReportEntry> = Vec::new();
    let mut logical = LogicalModel::new();
    let graph = model.graph();

    // The identity of the graph, which the common model has no place for.
    if graph.id() != "default_name" || graph.class() != Some("regulatory") {
        report.push(entry(
            "graph-identity-dropped",
            None,
            format!(
                "the graph carries the id `{}` and the class `{}`; the common model has no place \
                 for them",
                graph.id(),
                graph.class().unwrap_or("(none)")
            ),
        ));
    }

    // The document type declaration, when it is not the one the written model declares.
    if model
        .document_type()
        .system_id()
        .is_some_and(|system_id| system_id != DEFAULT_DOCUMENT_TYPE)
    {
        report.push(entry(
            "document-type-dropped",
            None,
            format!(
                "the model document declares `{}`; the written model declares the GINML 2.2 \
                 identifier",
                model.document_type().system_id().unwrap_or_default()
            ),
        ));
    }

    // The named styles.
    for style in graph.node_styles() {
        report.push(entry(
            "node-style-dropped",
            None,
            format!(
                "the node style `{}` has no counterpart in the common model",
                style.name().unwrap_or("(unnamed)")
            ),
        ));
    }
    for style in graph.edge_styles() {
        report.push(entry(
            "edge-style-dropped",
            None,
            format!(
                "the edge style `{}` has no counterpart in the common model",
                style.name().unwrap_or("(unnamed)")
            ),
        ));
    }

    // The initial states: one state and one input condition can become initial levels; more
    // cannot, and the names and the malformed tokens are reported.
    let mut initial_levels: BTreeMap<String, u32> = BTreeMap::new();
    if let Some(conditions) = model.initial_conditions() {
        // The malformed tokens are reported whatever the shape of the entry: they are content
        // the conversion cannot read.
        for condition in conditions.states().iter().chain(conditions.inputs()) {
            for token in condition.malformed_tokens() {
                report.push(entry(
                    "malformed-initial-assignment",
                    None,
                    format!(
                        "an initial state holds the token `{token}`, which is not a variable name \
                         and a level; it is not converted"
                    ),
                ));
            }
        }
        if conditions.states().len() > 1 {
            report.push(entry(
                "initial-states-not-representable",
                None,
                format!(
                    "the initial state entry holds {} named states; the common model holds one \
                     initial level per variable, so no initial level is set",
                    conditions.states().len()
                ),
            ));
        } else if let Some(state) = conditions.states().first() {
            if state.name().is_some() {
                report.push(entry(
                    "initial-state-name-dropped",
                    None,
                    format!(
                        "the initial state `{}` carries a name, which the common model has no \
                         place for",
                        state.name().unwrap_or_default()
                    ),
                ));
            }
            read_initial_assignments(state, graph, &mut initial_levels, &mut report);
        }
        if conditions.inputs().len() > 1 {
            report.push(entry(
                "initial-inputs-not-representable",
                None,
                format!(
                    "the initial state entry holds {} input conditions; the common model holds \
                     one initial level per variable, so no input level is set",
                    conditions.inputs().len()
                ),
            ));
        } else if let Some(input) = conditions.inputs().first() {
            if input.name().is_some() {
                report.push(entry(
                    "initial-state-name-dropped",
                    None,
                    format!(
                        "the input condition `{}` carries a name, which the common model has no \
                         place for",
                        input.name().unwrap_or_default()
                    ),
                ));
            }
            read_initial_assignments(input, graph, &mut initial_levels, &mut report);
        }
    }

    // The variables, in document order.
    for node in graph.variables() {
        let name = match VariableName::new(node.id()) {
            Ok(name) => name,
            Err(_) => {
                errors.push(entry(
                    "invalid-name",
                    None,
                    "a node of the graph carries an empty id; the common model cannot name it",
                ));
                continue;
            }
        };
        let mut variable = Variable::new(name.clone());
        if let Some(display) = node.name()
            && display != node.id()
        {
            variable.set_display_name(display);
        }
        if let Err(error) = variable.set_max_level(Level::new(node.max_level())) {
            errors.push(entry(
                "invalid-name",
                Some(name.clone()),
                format!("the maximum level of the node `{}`: {error}", node.id()),
            ));
            continue;
        }
        if let Some(level) = initial_levels.remove(node.id()) {
            if level <= node.max_level() {
                if let Err(error) = variable.set_initial_level(Level::new(level)) {
                    errors.push(entry(
                        "initial-level-out-of-range",
                        Some(name.clone()),
                        format!("the initial state of `{}`: {error}", node.id()),
                    ));
                }
            } else {
                report.push(entry(
                    "initial-level-out-of-range",
                    Some(name.clone()),
                    format!(
                        "the initial state assigns level {level} to `{}`, whose maximum level is {};",
                        node.id(),
                        node.max_level()
                    ),
                ));
            }
        }

        // The annotations of the node.
        let mut annotations = Annotations::new();
        for link in node.annotations().links() {
            annotations.add_qualifier(Annotation::new(LINK_QUALIFIER, link.clone()));
        }
        if let Some(comment) = node.annotations().comment() {
            annotations.add_note(comment);
        }
        if !node.annotations().attributes().is_empty() {
            report.push(entry(
                "annotation-attribute-dropped",
                Some(name.clone()),
                "an annotation of the node carries attributes the common model has no place \
                 for",
            ));
        }
        if !node.annotations().ignored().is_empty() {
            report.push(entry(
                "ignored-content",
                Some(name.clone()),
                "the annotation of the node holds elements the format does not interpret; they \
                 are kept in the source model",
            ));
        }
        variable.set_annotations(annotations);

        // The content the common model has no place for.
        if !matches!(node.layout().kind(), NodeLayoutKind::Empty) {
            report.push(entry(
                "node-layout-dropped",
                Some(name.clone()),
                "the layout of the node has no counterpart in the common model",
            ));
        }
        for (attribute, _) in node.attributes() {
            if !matches!(
                attribute.as_str(),
                "id" | "maxvalue" | "name" | "basevalue" | "input"
            ) {
                report.push(entry(
                    "variable-attribute-dropped",
                    Some(name.clone()),
                    format!(
                        "the node `{}` carries the attribute `{}`, which the common model has no \
                         place for",
                        node.id(),
                        attribute
                    ),
                ));
            }
        }
        if !node.ignored().is_empty() {
            report.push(entry(
                "ignored-content",
                Some(name.clone()),
                "the node holds elements the format does not interpret; they are kept in the \
                 source model",
            ));
        }

        // The update function.
        let has_expression = !node.terms().is_empty();
        let has_parameters = !node.parameters().is_empty() || node.base_value().is_some();
        if node.is_input() {
            if has_expression || has_parameters {
                report.push(entry(
                    "input-rule-dropped",
                    Some(name.clone()),
                    format!(
                        "the variable `{}` carries the input flag and a rule; the conversion \
                         treats it as an input and the rule is not converted",
                        node.id()
                    ),
                ));
            }
        } else if !has_expression && !has_parameters {
            report.push(entry(
                "missing-update-rule",
                Some(name.clone()),
                format!(
                    "the variable `{}` carries no rule of any kind; its update function stays \
                     unknown",
                    node.id()
                ),
            ));
        } else {
            if has_expression && has_parameters {
                report.push(entry(
                    "both-encoding-merged",
                    Some(name.clone()),
                    format!(
                        "the variable `{}` carries the expression rules and the parameter \
                         entries at once; the converted function is their level-wise maximum, \
                         the rule GINsim's own exports follow",
                        node.id()
                    ),
                ));
            }
            match model.update_function(node.id()) {
                Ok(function) => {
                    let terms = match convert_terms(function.terms()) {
                        Ok(terms) => terms,
                        Err(diagnostic) => {
                            errors.push(rule_diagnostic(node.id(), &diagnostic));
                            continue;
                        }
                    };
                    let update = UpdateFunction::Specified {
                        terms,
                        default_level: Level::new(function.default_level()),
                    };
                    if let Err(error) = variable.set_update_function(update) {
                        errors.push(entry(
                            "level-out-of-range",
                            Some(name.clone()),
                            format!("the rules of `{}`: {error}", node.id()),
                        ));
                    }
                }
                Err(parse_error) => {
                    for diagnostic in parse_error.diagnostics() {
                        errors.push(rule_diagnostic(node.id(), diagnostic));
                    }
                }
            }
        }

        if let Err(error) = logical.add_variable(variable) {
            errors.push(entry(
                "duplicate-variable",
                Some(name.clone()),
                format!("the node `{}`: {error}", node.id()),
            ));
        }
    }

    // The edges become regulations.
    for edge in graph.edges() {
        let (Ok(source), Ok(target)) = (
            VariableName::new(edge.source()),
            VariableName::new(edge.target()),
        ) else {
            errors.push(entry(
                "invalid-name",
                None,
                format!(
                    "an edge {} carries an empty endpoint",
                    edge.id().unwrap_or("(without id)")
                ),
            ));
            continue;
        };
        if logical.find_variable(&source).is_none() || logical.find_variable(&target).is_none() {
            report.push(entry(
                "unknown-variable",
                Some(target.clone()),
                format!(
                    "the edge {} goes between variables the graph does not define; the regulation \
                     is not converted",
                    edge.id().unwrap_or("(without id)")
                ),
            ));
            continue;
        }
        let mut regulation = Regulation::new(source.clone(), target.clone());
        if let Some(minimum) = edge.min_value() {
            regulation = regulation.with_threshold(Level::new(minimum));
        }
        if let Some(sign) = edge.sign() {
            regulation = regulation.with_sign(convert_sign(sign));
        }
        if edge.max_value().is_some() {
            report.push(entry(
                "edge-range-dropped",
                Some(target.clone()),
                format!(
                    "the edge {} acts up to level {}; a regulation has one threshold, the lower \
                     one",
                    edge.id().unwrap_or("(without id)"),
                    edge.max_value().unwrap_or_default()
                ),
            ));
        }
        if !edge.effects().is_empty() && edge.sign().is_none() {
            report.push(entry(
                "edge-effects-dropped",
                Some(target.clone()),
                format!(
                    "the edge {} carries per-level effects and no sign; the common model has no \
                     place for the effects",
                    edge.id().unwrap_or("(without id)")
                ),
            ));
        }
        if !edge.annotations().is_empty() {
            report.push(entry(
                "edge-annotation-dropped",
                Some(target.clone()),
                format!(
                    "the edge {} carries annotations, which a regulation has no place for",
                    edge.id().unwrap_or("(without id)")
                ),
            ));
        }
        if !matches!(edge.layout().kind(), EdgeLayoutKind::Empty) {
            report.push(entry(
                "edge-layout-dropped",
                Some(target.clone()),
                "the layout of the edge has no counterpart in the common model",
            ));
        }
        if !edge.ignored().is_empty() {
            report.push(entry(
                "ignored-content",
                Some(target.clone()),
                "the edge holds elements the format does not interpret; they are kept in the \
                 source model",
            ));
        }
        if let Err(error) = logical.add_regulation(regulation) {
            errors.push(entry(
                "unknown-variable",
                Some(target.clone()),
                format!("the edge {}: {error}", edge.id().unwrap_or("(without id)")),
            ));
        }
    }

    // The annotations of the graph become the annotations of the model as a whole.
    let mut model_annotations = Annotations::new();
    for link in graph.annotations().links() {
        model_annotations.add_qualifier(Annotation::new(LINK_QUALIFIER, link.clone()));
    }
    if let Some(comment) = graph.annotations().comment() {
        model_annotations.add_note(comment);
    }
    if !graph.annotations().attributes().is_empty() {
        report.push(entry(
            "annotation-attribute-dropped",
            None,
            "the annotation of the graph carries attributes the common model has no place for",
        ));
    }
    if !graph.annotations().ignored().is_empty() {
        report.push(entry(
            "ignored-content",
            None,
            "the annotation of the graph holds elements the format does not interpret; they are \
             kept in the source model",
        ));
    }
    logical.set_annotations(model_annotations);

    // The content of the document beside the graph.
    for ignored in graph.ignored() {
        report.push(entry(
            "ignored-content",
            None,
            format!(
                "the graph holds a `<{}>` element the format does not interpret; it is kept in \
                 the source model",
                ignored.name()
            ),
        ));
    }
    for ignored in model.ignored_elements() {
        report.push(entry(
            "ignored-content",
            None,
            format!(
                "the model document holds a `<{}>` element the format does not interpret; it is \
                 kept in the source model",
                ignored.name()
            ),
        ));
    }

    // The archive entries the model does not read: the perturbations, the simulation parameters,
    // the bibliography. The conversion reports them; editing and saving the source model keeps
    // them byte for byte.
    for archive_entry in model.ignored_entries() {
        report.push(entry(
            "non-model-archive-entry",
            None,
            format!(
                "the archive holds the entry `{}`, which is not part of the model; the converted \
                 model does not carry it",
                archive_entry.name()
            ),
        ));
    }

    if !errors.is_empty() {
        let error = ConversionError::new(errors).expect("the errors are not empty");
        return Err(error);
    }
    Ok(Conversion::new(logical, ConversionReport::new(report)))
}

/// Reads the assignments of one initial state or input condition into `initial_levels`,
/// reporting the names the graph does not define. (The malformed tokens are reported by the
/// caller, whatever the shape of the entry.)
fn read_initial_assignments(
    condition: &InitialCondition,
    graph: &biodivine_lib_io_ginsim::GinmlGraph,
    initial_levels: &mut BTreeMap<String, u32>,
    report: &mut Vec<ReportEntry>,
) {
    for assignment in condition.assignments() {
        if graph.find_variable(assignment.variable()).is_none() {
            report.push(entry(
                "unknown-variable",
                VariableName::new(assignment.variable()).ok(),
                format!(
                    "an initial state assigns `{}`, which the graph does not define",
                    assignment.variable()
                ),
            ));
            continue;
        }
        initial_levels.insert(assignment.variable().to_string(), assignment.level());
    }
}

/// One diagnostic of the format crate's semantics, as an error entry of this conversion: it
/// keeps the code of the diagnostic, which says what the rule holds that the format cannot read.
fn rule_diagnostic(variable: &str, diagnostic: &biodivine_lib_io_core::Diagnostic) -> ReportEntry {
    entry(
        diagnostic.code(),
        VariableName::new(variable).ok(),
        format!("the rules of `{variable}`: {}", diagnostic.message()),
    )
}

/// The terms of a function of the format crate into the terms of the common model.
fn convert_terms(
    terms: &[biodivine_lib_io_ginsim::UpdateTerm],
) -> Result<Vec<Term>, biodivine_lib_io_core::Diagnostic> {
    terms
        .iter()
        .map(|term| {
            Ok(Term::new(
                Level::new(term.level()),
                convert_condition(term.condition())?,
            ))
        })
        .collect()
}

/// A condition of the format crate into the condition of the common model. The leaves are level
/// comparisons in both, and the Boolean structure maps directly (section 9 of the semantics
/// document of the format crate).
fn convert_condition(
    condition: &GinmlCondition,
) -> Result<Condition, biodivine_lib_io_core::Diagnostic> {
    Ok(match condition {
        GinmlCondition::True => Condition::True,
        GinmlCondition::False => Condition::False,
        GinmlCondition::Comparison {
            variable,
            operator,
            level,
        } => Condition::comparison(
            VariableName::new(variable.clone()).map_err(|_| {
                biodivine_lib_io_core::Diagnostic::new(
                    "invalid-reference",
                    biodivine_lib_io_core::Severity::Error,
                    biodivine_lib_io_core::Span::new(0, 0),
                    biodivine_lib_io_core::Position::new(1, 1),
                    format!("the reference `{variable}` is empty"),
                )
            })?,
            convert_operator(*operator),
            Level::new(*level),
        ),
        GinmlCondition::And(children) => Condition::and(convert_all(children)?),
        GinmlCondition::Or(children) => Condition::or(convert_all(children)?),
        GinmlCondition::Not(inner) => Condition::Not(Box::new(convert_condition(inner)?)),
    })
}

fn convert_all(
    conditions: &[GinmlCondition],
) -> Result<Vec<Condition>, biodivine_lib_io_core::Diagnostic> {
    conditions.iter().map(convert_condition).collect()
}

fn convert_operator(operator: GinmlOperator) -> ComparisonOperator {
    match operator {
        GinmlOperator::GreaterOrEqual => ComparisonOperator::GreaterOrEqual,
        GinmlOperator::LessOrEqual => ComparisonOperator::LessOrEqual,
        GinmlOperator::Equal => ComparisonOperator::Equal,
    }
}

fn convert_sign(sign: GinmlSign) -> Sign {
    match sign {
        GinmlSign::Positive => Sign::Positive,
        GinmlSign::Negative => Sign::Negative,
        GinmlSign::Dual => Sign::Dual,
        GinmlSign::Unknown => Sign::Unknown,
    }
}
// -------------------------------------------------------------------------------------------------
// from_logical
// -------------------------------------------------------------------------------------------------

/// A piece of a translated condition: the text of an expression, or a constant the format has
/// no expression for (which the term's variable then carries as a tautology or a contradiction).
enum Piece {
    Text(String),
    True,
    False,
}

/// Writes a common model as a GINsim model.
///
/// The rules the conversion follows, and everything it reports, are in the [module
/// documentation](self). The written model reads back through the format crate, and its
/// update functions select the same levels as the ones they were written from — the corpus test
/// of this crate asserts both over the GINsim models of the corpus.
pub fn from_logical(
    model: &LogicalModel,
    options: &ConversionOptions,
) -> Result<Conversion<GinsimModel>, ConversionError> {
    let mut report: Vec<ReportEntry> = Vec::new();
    let mut errors: Vec<ReportEntry> = Vec::new();

    // The names: a reference inside an expression is an identifier of the format, so a variable
    // the reference grammar cannot hold cannot be referenced.
    let working;
    match options.renaming() {
        Renaming::Refuse => {
            for variable in model.variables() {
                if !is_valid_identifier(variable.identifier().as_str()) {
                    errors.push(entry(
                        "name-not-expressible",
                        Some(variable.identifier().clone()),
                        format!(
                            "the name `{}` is not a GINsim expression identifier: it must start \
                             with a letter or an underscore and continue with letters, digits, \
                             underscores and hyphens",
                            variable.identifier()
                        ),
                    ));
                }
            }
            if !errors.is_empty() {
                let error = ConversionError::new(errors).expect("the errors are not empty");
                return Err(error);
            }
            working = model.clone();
        }
        Renaming::Allow => {
            match model.rename_invalid_names(is_valid_identifier, propose_identifier) {
                Ok(rewriting) => {
                    report.extend(rewriting.report().entries().iter().cloned());
                    working = rewriting.model().clone();
                }
                Err(error) => {
                    let error = ConversionError::new(vec![entry(
                        "renaming-failed",
                        None,
                        format!("the name rewriting failed: {error}"),
                    )])
                    .expect("the error is not empty");
                    return Err(error);
                }
            }
        }
    }

    // The terms of every update function: the format reads them back by descending level, first
    // match winning, so a function whose terms are not ordered that way would be read with a
    // different winner.
    let mut ordered: HashMap<usize, Vec<Term>> = HashMap::new();
    for (index, variable) in working.variables().iter().enumerate() {
        let Some(terms) = variable.update_function().terms() else {
            continue;
        };
        let descending = terms
            .windows(2)
            .all(|pair| pair[0].level() >= pair[1].level());
        if descending {
            ordered.insert(index, terms.to_vec());
            continue;
        }
        match options.dynamics() {
            Dynamics::Forbid => errors.push(entry(
                "terms-not-ordered",
                Some(variable.identifier().clone()),
                format!(
                    "the terms of `{}` are not ordered by descending level; the format restores \
                     that order when it reads them back, which would change which term wins \
                     where two hold",
                    variable.identifier()
                ),
            )),
            Dynamics::Allow => {
                report.push(entry(
                    "terms-reordered",
                    Some(variable.identifier().clone()),
                    format!(
                        "the terms of `{}` are written by descending level; the original order \
                         is not kept",
                        variable.identifier()
                    ),
                ));
                let mut sorted = terms.to_vec();
                sorted.sort_by_key(|term| std::cmp::Reverse(term.level().value()));
                ordered.insert(index, sorted);
            }
        }
    }
    if !errors.is_empty() {
        let error = ConversionError::new(errors).expect("the errors are not empty");
        return Err(error);
    }

    // The default level: the format's default is 0. A term with the constant condition TRUE at
    // the default level selects it in exactly the states no term matches — the states the
    // format's default selects them in as well.
    let mut terms_by_variable: HashMap<usize, Vec<Term>> = HashMap::new();
    for (index, variable) in working.variables().iter().enumerate() {
        let Some(default) = variable.update_function().default_level() else {
            continue;
        };
        let mut terms = ordered.get(&index).cloned().unwrap_or_default();
        if default.value() != 0 {
            match options.dynamics() {
                Dynamics::Forbid => errors.push(entry(
                    "default-level-not-expressible",
                    Some(variable.identifier().clone()),
                    format!(
                        "the update function of `{}` selects level {} where no term matches; the \
                         format's default is level 0",
                        variable.identifier(),
                        default.value()
                    ),
                )),
                Dynamics::Allow => {
                    report.push(entry(
                        "default-level-expressed-as-term",
                        Some(variable.identifier().clone()),
                        format!(
                            "the default level {} of `{}` is written as a term with the constant \
                             condition TRUE at that level; the states no term matches select the \
                             same level as before",
                            default.value(),
                            variable.identifier()
                        ),
                    ));
                    terms.push(Term::new(default, Condition::True));
                }
            }
        }
        if terms.is_empty() && variable.max_level().value() >= 1 {
            // A function whose terms cannot hold selects its default level in every state. With
            // the default level 0 there is no term to write, and a node without a rule is read
            // back without a function — a different function — so the constant is written as one
            // term whose condition never holds; the writer turns a constant condition into a
            // contradiction over the variable and reports it.
            report.push(entry(
                "constant-function-expressed-as-contradiction",
                Some(variable.identifier().clone()),
                "the update function selects level 0 in every state (no term of it can hold); a \
                 node without a rule is read back without a function, so one term whose \
                 condition never holds is written",
            ));
            terms.push(Term::new(Level::new(1), Condition::False));
        }
        if !terms.is_empty() {
            terms_by_variable.insert(index, terms);
        }
    }
    if !errors.is_empty() {
        let error = ConversionError::new(errors).expect("the errors are not empty");
        return Err(error);
    }

    // The model itself: the variables, in model order, with their update functions as
    // expression rules. Every comparison of a condition becomes a reference into an edge the
    // conversion creates for it (the module documentation), registered in `boundaries` and
    // written after the variables.
    let mut ginsim = GinsimModel::new();
    let max_levels: HashMap<String, u32> = working
        .variables()
        .iter()
        .map(|variable| {
            (
                variable.identifier().as_str().to_owned(),
                variable.max_level().value(),
            )
        })
        .collect();
    let mut boundaries: BTreeMap<(String, String), BTreeSet<u32>> = BTreeMap::new();

    for (index, variable) in working.variables().iter().enumerate() {
        let identifier = variable.identifier();
        let name = identifier.as_str();
        let mut builder =
            GinsimVariable::builder(name).with_max_level(variable.max_level().value());
        if let Some(display) = variable.display_name()
            && display != name
        {
            builder = builder.with_name(display);
        }
        if working.is_input(identifier) {
            builder = builder.as_input();
        }
        for qualifier in variable.annotations().qualifiers() {
            if qualifier.qualifier() == LINK_QUALIFIER {
                builder = builder.with_annotation_link(qualifier.resource());
            } else {
                report.push(entry(
                    "annotation-unexpressible",
                    Some(identifier.clone()),
                    format!(
                        "the qualifier `{}` of the annotations of `{}`, which the annotation of \
                         a node cannot hold: its links are `link` pairs and its comment one note",
                        qualifier.qualifier(),
                        name
                    ),
                ));
            }
        }
        let notes = variable.annotations().notes();
        if let Some(note) = notes.first() {
            builder = builder.with_annotation_comment(note);
        }
        if notes.len() > 1 {
            report.push(entry(
                "annotation-unexpressible",
                Some(identifier.clone()),
                format!(
                    "the annotations of `{}` hold {} notes and the annotation of a node holds \
                     one comment; only the first is written",
                    name,
                    notes.len()
                ),
            ));
        }
        if let Some(terms) = terms_by_variable.get(&index) {
            for term in terms {
                let Some(piece) = condition_to_expression(
                    term.condition(),
                    identifier,
                    &max_levels,
                    &mut boundaries,
                    &mut errors,
                ) else {
                    continue;
                };
                // The expressions of the format have no constants: a term whose condition is
                // the constant TRUE or FALSE is written as a tautology or a contradiction over
                // the variable of the term, which always holds whatever the references mean.
                let text = match piece {
                    Piece::Text(text) => text,
                    Piece::True => {
                        report.push(entry(
                            "constant-condition",
                            Some(identifier.clone()),
                            format!(
                                "the condition of a term of `{name}` is the constant TRUE; the \
                                 format's expressions have no constants, so it is written as a \
                                 tautology over `{name}`"
                            ),
                        ));
                        format!("{name} | !{name}")
                    }
                    Piece::False => {
                        report.push(entry(
                            "constant-condition",
                            Some(identifier.clone()),
                            format!(
                                "the condition of a term of `{name}` is the constant FALSE; the \
                                 format's expressions have no constants, so it is written as a \
                                 contradiction over `{name}`"
                            ),
                        ));
                        format!("{name} & !{name}")
                    }
                };
                builder = builder.with_expression_term(term.level().value(), [text]);
            }
        }
        if let Err(error) = ginsim.add_variable(builder.build()) {
            errors.push(entry(
                "duplicate-variable",
                Some(identifier.clone()),
                format!("the variable `{name}`: {error}"),
            ));
        }
    }

    // The edges the written references need: one per (source, target, level) the conditions
    // register, with the explicit `minvalue` that makes a reference `source:level` name it.
    let mut used_ids: HashSet<String> = HashSet::new();
    for ((source, target), levels) in &boundaries {
        for level in levels {
            let id = format!("{source}:{target}:{level}");
            let edge = Edge::builder(source.as_str(), target.as_str())
                .with_id(&id)
                .with_min_value(*level)
                .build();
            match ginsim.add_edge(edge) {
                Ok(()) => {
                    used_ids.insert(id);
                }
                Err(error) => errors.push(entry(
                    "unknown-variable",
                    VariableName::new(target.clone()).ok(),
                    format!("the edge `{id}` that the conditions of `{target}` need: {error}"),
                )),
            };
        }
    }

    // The regulations become edges: with their sign, without a threshold (the conditions resolve
    // their references against the edges above, and a threshold on a regulation edge could make
    // those references ambiguous).
    for regulation in working.regulations() {
        let source = regulation.source();
        let target = regulation.target();
        if working.find_variable(source).is_none() || working.find_variable(target).is_none() {
            errors.push(entry(
                "unknown-variable",
                Some(target.clone()),
                format!(
                    "the regulation {source} regulates {target} and the model has no such variable"
                ),
            ));
            continue;
        }
        if regulation.threshold().is_some() {
            report.push(entry(
                "regulation-threshold-dropped",
                Some(target.clone()),
                format!(
                    "the regulation {source} regulates {target} above a threshold; the written \
                     edge carries no `minvalue`, because the conditions of the update functions \
                     resolve their references against the edges the conversion creates for them, \
                     and a threshold on a regulation edge could make those references ambiguous"
                ),
            ));
        }
        if regulation.essentiality() != Essentiality::Unknown {
            report.push(entry(
                "essentiality-dropped",
                Some(target.clone()),
                format!(
                    "the regulation {source} regulates {target} with an essentiality the format \
                     has no attribute for"
                ),
            ));
        }
        let base = format!("{}:{}", source.as_str(), target.as_str());
        let mut id = base.clone();
        for attempt in 2u32.. {
            if !used_ids.contains(&id) {
                break;
            }
            id = format!("{base}:{attempt}");
        }
        used_ids.insert(id.clone());
        let mut builder = Edge::builder(source.as_str(), target.as_str()).with_id(&id);
        if let Some(sign) = convert_sign_to_ginsim(regulation.sign()) {
            builder = builder.with_sign(sign);
        }
        if let Err(error) = ginsim.add_edge(builder.build()) {
            errors.push(entry(
                "unknown-variable",
                Some(target.clone()),
                format!("the edge `{id}` of the regulation: {error}"),
            ));
        }
    }

    // The initial levels become one initial state and one input condition: the levels of the
    // input variables go to the `<input>` element, the others to the `<initialState>` element.
    // (A name the reference grammar cannot hold was rewritten or refused above, so every name
    // that reaches an assignment is a token the shape of the format holds.)
    let mut state_assignments: Vec<(String, u32)> = Vec::new();
    let mut input_assignments: Vec<(String, u32)> = Vec::new();
    for variable in working.variables() {
        let Some(level) = variable.initial_level() else {
            continue;
        };
        let name = variable.identifier().as_str();
        if working.is_input(variable.identifier()) {
            input_assignments.push((name.to_owned(), level.value()));
        } else {
            state_assignments.push((name.to_owned(), level.value()));
        }
    }
    if !state_assignments.is_empty() || !input_assignments.is_empty() {
        let states = if state_assignments.is_empty() {
            Vec::new()
        } else {
            vec![InitialCondition::new(None, state_assignments)]
        };
        let inputs = if input_assignments.is_empty() {
            Vec::new()
        } else {
            vec![InitialCondition::new(None, input_assignments)]
        };
        ginsim.set_initial_conditions(Some(InitialConditions::new(states, inputs)));
    }

    // The annotations of the model as a whole become the annotation of the graph.
    let mut links: Vec<String> = Vec::new();
    for qualifier in working.annotations().qualifiers() {
        if qualifier.qualifier() == LINK_QUALIFIER {
            links.push(qualifier.resource().to_owned());
        } else {
            report.push(entry(
                "unknown-model-qualifier",
                None,
                format!(
                    "the qualifier `{}` of the annotations of the model has no field of the \
                     annotation of the graph",
                    qualifier.qualifier()
                ),
            ));
        }
    }
    let notes = working.annotations().notes();
    let comment = match notes.len() {
        0 => None,
        1 => Some(notes[0].as_str()),
        _ => {
            report.push(entry(
                "model-annotation-unexpressible",
                None,
                format!(
                    "the annotations of the model hold {} notes and the annotation of the graph \
                     holds one comment; none is written",
                    notes.len()
                ),
            ));
            None
        }
    };
    if !working.annotations().creators().is_empty()
        || !working.annotations().contributors().is_empty()
        || working.annotations().created().is_some()
        || working.annotations().modified().is_some()
    {
        report.push(entry(
            "model-annotation-unexpressible",
            None,
            "the creators, the contributors and the dates of the model have no field of the \
             annotation of the graph",
        ));
    }
    ginsim.set_graph_annotations(links, comment);

    if !errors.is_empty() {
        let error = ConversionError::new(errors).expect("the errors are not empty");
        return Err(error);
    }
    Ok(Conversion::new(ginsim, ConversionReport::new(report)))
}

/// Translates one condition into the expression of the format, registering in `boundaries` the
/// edges the written references need (keyed by their source and target). Returns [`None`] after
/// pushing an error — a call of an uninterpreted function, or a comparison over a variable the
/// model does not define.
fn condition_to_expression(
    condition: &Condition,
    target: &VariableName,
    max_levels: &HashMap<String, u32>,
    boundaries: &mut BTreeMap<(String, String), BTreeSet<u32>>,
    errors: &mut Vec<ReportEntry>,
) -> Option<Piece> {
    match condition {
        Condition::True => Some(Piece::True),
        Condition::False => Some(Piece::False),
        Condition::Comparison {
            variable,
            operator,
            level,
        } => comparison_to_expression(
            variable, *operator, *level, target, max_levels, boundaries, errors,
        ),
        Condition::And(children) => {
            let mut parts: Vec<String> = Vec::new();
            for child in children {
                match condition_to_expression(child, target, max_levels, boundaries, errors)? {
                    Piece::True => {}
                    Piece::False => return Some(Piece::False),
                    Piece::Text(text) => parts.push(text),
                }
            }
            match parts.len() {
                0 => Some(Piece::True),
                1 => Some(Piece::Text(parts.pop().expect("one part"))),
                _ => Some(Piece::Text(format!("({})", parts.join(" & ")))),
            }
        }
        Condition::Or(children) => {
            let mut parts: Vec<String> = Vec::new();
            for child in children {
                match condition_to_expression(child, target, max_levels, boundaries, errors)? {
                    Piece::False => {}
                    Piece::True => return Some(Piece::True),
                    Piece::Text(text) => parts.push(text),
                }
            }
            match parts.len() {
                0 => Some(Piece::False),
                1 => Some(Piece::Text(parts.pop().expect("one part"))),
                _ => Some(Piece::Text(format!("({})", parts.join(" | ")))),
            }
        }
        Condition::Not(inner) => {
            match condition_to_expression(inner, target, max_levels, boundaries, errors)? {
                Piece::True => Some(Piece::False),
                Piece::False => Some(Piece::True),
                Piece::Text(text) => Some(Piece::Text(format!("!({text})"))),
            }
        }
        Condition::Call { function, .. } => {
            errors.push(entry(
                "function-not-expressible",
                Some(target.clone()),
                format!(
                    "the condition of `{target}` calls the uninterpreted function `{function}`, \
                     which the format has no syntax for"
                ),
            ));
            None
        }
    }
}

/// One comparison, as a piece: `x >= k` and `x <= k` normalise to a reference into an edge the
/// conversion creates (and its negation), `x == k` to the two of them, and the strict operators
/// to the comparisons they mean. A comparison the levels of the variable decide without any
/// state is the constant it means.
fn comparison_to_expression(
    variable: &VariableName,
    operator: ComparisonOperator,
    level: Level,
    target: &VariableName,
    max_levels: &HashMap<String, u32>,
    boundaries: &mut BTreeMap<(String, String), BTreeSet<u32>>,
    errors: &mut Vec<ReportEntry>,
) -> Option<Piece> {
    let maximum = match max_levels.get(variable.as_str()) {
        Some(maximum) => *maximum,
        None => {
            errors.push(entry(
                "unknown-variable",
                Some(variable.clone()),
                format!(
                    "the condition of `{target}` compares the level of `{variable}`, which the \
                     model does not define"
                ),
            ));
            return None;
        }
    };
    let level = level.value();
    match operator {
        ComparisonOperator::GreaterOrEqual => {
            at_least(variable, level, target, maximum, boundaries)
        }
        ComparisonOperator::Greater => at_least(variable, level + 1, target, maximum, boundaries),
        ComparisonOperator::LessOrEqual => {
            if level >= maximum {
                Some(Piece::True)
            } else {
                not_at_least(variable, level + 1, target, maximum, boundaries)
            }
        }
        ComparisonOperator::Less => {
            if level == 0 {
                Some(Piece::False)
            } else {
                at_most(variable, level - 1, target, maximum, boundaries)
            }
        }
        ComparisonOperator::Equal => match level.cmp(&maximum) {
            std::cmp::Ordering::Greater => Some(Piece::False),
            std::cmp::Ordering::Equal => at_least(variable, level, target, maximum, boundaries),
            std::cmp::Ordering::Less if level == 0 => {
                not_at_least(variable, 1, target, maximum, boundaries)
            }
            std::cmp::Ordering::Less => {
                let below = at_least(variable, level, target, maximum, boundaries);
                let under = not_at_least(variable, level + 1, target, maximum, boundaries);
                match (below, under) {
                    (Some(Piece::Text(left)), Some(Piece::Text(right))) => {
                        Some(Piece::Text(format!("({left} & {right})")))
                    }
                    _ => None,
                }
            }
        },
    }
}

/// `x >= level`, as a reference into an edge from `x` to `target` whose explicit `minvalue` is
/// `level` — or the constant the maximum level of `x` decides.
fn at_least(
    variable: &VariableName,
    level: u32,
    target: &VariableName,
    maximum: u32,
    boundaries: &mut BTreeMap<(String, String), BTreeSet<u32>>,
) -> Option<Piece> {
    if level == 0 {
        return Some(Piece::True);
    }
    if level > maximum {
        return Some(Piece::False);
    }
    boundaries
        .entry((variable.as_str().to_owned(), target.as_str().to_owned()))
        .or_default()
        .insert(level);
    Some(Piece::Text(format!("{}:{level}", variable.as_str())))
}

/// The negation of `at_least`: `!(x:level)` over the same edge.
fn not_at_least(
    variable: &VariableName,
    level: u32,
    target: &VariableName,
    maximum: u32,
    boundaries: &mut BTreeMap<(String, String), BTreeSet<u32>>,
) -> Option<Piece> {
    if level == 0 {
        return Some(Piece::False);
    }
    if level > maximum {
        return Some(Piece::True);
    }
    boundaries
        .entry((variable.as_str().to_owned(), target.as_str().to_owned()))
        .or_default()
        .insert(level);
    Some(Piece::Text(format!("!({}:{level})", variable.as_str())))
}

/// `x <= level`, the negation of `x >= level + 1`.
fn at_most(
    variable: &VariableName,
    level: u32,
    target: &VariableName,
    maximum: u32,
    boundaries: &mut BTreeMap<(String, String), BTreeSet<u32>>,
) -> Option<Piece> {
    if level >= maximum {
        return Some(Piece::True);
    }
    not_at_least(variable, level + 1, target, maximum, boundaries)
}

/// The sign of a regulation as the sign of the format, or [`None`] when the sign is unknown and
/// the edge is written without one.
fn convert_sign_to_ginsim(sign: Sign) -> Option<GinmlSign> {
    match sign {
        Sign::Positive => Some(GinmlSign::Positive),
        Sign::Negative => Some(GinmlSign::Negative),
        Sign::Dual => Some(GinmlSign::Dual),
        Sign::Unknown => None,
    }
}

/// Whether `name` is an identifier the reference grammar of the format holds: it starts with a
/// letter or an underscore and continues with letters, digits, underscores and hyphens. A colon
/// is not among the follow characters: a reference splits at its last colon, and a name that
/// holds one could never be read back as a whole.
fn is_valid_identifier(name: &str) -> bool {
    let mut characters = name.chars();
    match characters.next() {
        Some(first) if first.is_ascii_alphabetic() || first == '_' => {}
        _ => return false,
    }
    characters
        .all(|character| character.is_ascii_alphanumeric() || character == '_' || character == '-')
}

/// The name a rewriting proposes for an identifier the grammar cannot hold: every character it
/// cannot write becomes an underscore.
fn propose_identifier(name: &str) -> String {
    let mut proposed: String = name
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || character == '_' || character == '-' {
                character
            } else {
                '_'
            }
        })
        .collect();
    if let Some(first) = proposed.chars().next()
        && !(first.is_ascii_alphabetic() || first == '_')
    {
        // The first character decides whether the name is an identifier at all.
        let rest: String = proposed.chars().skip(1).collect();
        proposed = format!("_{rest}");
    }
    proposed
}
