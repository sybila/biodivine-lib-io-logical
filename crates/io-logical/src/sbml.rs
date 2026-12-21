//! Conversion between the SBML-qual format and the common [`LogicalModel`].
//!
//! An SBML-qual document states a list of qualitative species — each with an identifier, a
//! display name, a maximum level, an optional initial level and an optional `constant` mark — and
//! a list of transitions. A transition reads the levels of its inputs and assigns a level to each
//! of its outputs: one default term with a `resultLevel`, and any number of function terms whose
//! MathML formula selects when the term applies. The reading follows the SBML Level 3 Version 1
//! package specification for Qualitative Models, version 1 release 1.
//!
//! # What the conversion does
//!
//! [`to_logical`] reads a document into the common model. Species keep their document order and
//! become variables. A transition with a list of function terms becomes the update function of
//! its output species: the terms keep **document order** — the specification intends descending
//! level, but the document says what it says, and the first matching term wins — and the default
//! term becomes the default level. Whenever two terms can hold together while selecting different
//! levels, the conversion reports a `conflicting-terms` entry (section 3.6.6 of the
//! specification requires such terms to give equal levels; the model stays deterministic either
//! way). A species that no transition outputs becomes a variable with an **unknown** update
//! function — an input when nothing regulates it, which is how the format writes inputs. A
//! transition whose list of function terms holds no function term selects its default level in
//! every state, and the variable keeps that constant function.
//!
//! A `<ci>` of a formula resolves as the specification's identifier rules state: the identifier
//! of a qualitative species represents its level; the identifier of a [`QualInput`] represents
//! its `thresholdLevel` (section 3.6.1: "it is interpreted as the thresholdLevel of this Input"),
//! and the identifier of a [`QualOutput`] its `outputLevel` — both constants of the transition
//! the formula belongs to. A comparison of two such constants evaluates at once.
//!
//! The input effect `consumption` and the output effect `production` change levels outside the
//! term structure the common model holds, so a document with either is the error
//! `consumption-effect` or `production-effect`.
//!
//! [`from_logical`] writes a common model back as a document. The terms of every update function
//! are made **disjoint** first — each condition conjoined with the negation of every earlier one
//! that can hold together with it, which is what the specification's section 3.6.6 requires of
//! overlapping terms — and already-disjoint terms are written unchanged; the rewrite preserves
//! the level every state selects, so it never changes the dynamics. Multi-valued variables stay
//! multi-valued (`maxLevel`), initial levels are written, and the notes of a species, its
//! transition, its inputs and its outputs are collected into the notes of the variable — and
//! written back as the notes of the species, so they survive the round trip. Names that are not valid SBML identifiers are refused by default and
//! rewritten injectively under [`Renaming::Allow`]. The dynamics options play no role here: the
//! format expresses every level the common model holds, so no conversion changes the dynamics.
//!
//! # What is kept and what is reported
//!
//! The common model has no place for compartments, for the `constant` mark of a species, for a
//! regulation threshold or essentiality, or for the core SBML content outside the qual package;
//! each of these is a report entry, never a silent loss. The annotations of an element are raw
//! XML as far as `biodivine-lib-sbml` exposes them: this converter reads and writes the
//! free-text `notes` of an element, and reads and writes the RDF `annotation` content through
//! the mapping of [`crate`]'s RDF module — a qualifier in the `bqbiol` or `bqmodel` namespace
//! becomes a qualifier–resource pair of the annotations (a compact identifier on one side, an
//! `identifiers.org` URL on the other), and the annotations of the model as a whole carry the
//! creators, contributors and dates of the model's history. An annotation that holds neither RDF
//! nor nothing is reported (`annotation-ignored`) and left alone.
//!
//! # Codes
//!
//! Report entries and errors produced here, in kebab-case:
//!
//! - `no-model` — a document without a `<model>` element (an error).
//! - `missing-species-id` — a qualitative species without an identifier (an error).
//! - `duplicate-species` — two species with the same identifier (an error).
//! - `unknown-species` — a transition references a species the document does not declare
//!   (an error).
//! - `consumption-effect`, `production-effect` — an input effect or an output effect that
//!   changes levels outside the term structure (an error).
//! - `invalid-formula` — a formula outside the subset the common condition holds: an operator it
//!   does not define, a comparison of two variables, a negative or unrepresentable level, an
//!   identifier used where a Boolean is required, a missing `math` element (an error).
//! - `input-threshold-missing` — a `<ci>` names an input or output that carries no
//!   `thresholdLevel` or `outputLevel`, so it has no value to represent (an error).
//! - `invalid-attribute` — an attribute value the format cannot parse: a level, a `constant`
//!   mark, a `sign`, a `transitionEffect` (an error).
//! - `document-error` — the SBML library refuses the document the conversion builds (an error).
//! - `invalid-text` — a note whose text cannot appear in an XML document (an error).
//! - `unknown-variable` — a condition references a variable the model does not define, which the
//!   written document could not resolve (an error).
//! - `conflicting-terms` — two terms that can hold together with different levels (a report
//!   entry; the same code as the validation report).
//! - `constant-species` — a species marked `constant`, whose level never changes (a report
//!   entry).
//! - `compartment-dropped` — compartments, which the common model has no place for (a report
//!   entry).
//! - `core-content-ignored` — core SBML content outside the qual package (a report entry).
//! - `multiple-transitions` — a species is the output of more than one transition with terms;
//!   the first one wins (a report entry).
//! - `outputless-transition` — a transition without outputs (a report entry).
//! - `operator-expanded` — `implies` or `xor` expanded into the Boolean structure they mean (a
//!   report entry).
//! - `threshold-dropped` — a regulation threshold, which the written transition carries in its
//!   formula instead (a report entry).
//! - `essentiality-dropped` — an essentiality, which the format has no attribute for (a report
//!   entry).
//! - `regulation-dropped` — a regulation whose target has no update function to attach it to
//!   (a report entry).
//! - `update-function-dropped` — the update function of a variable whose maximum level is `0`,
//!   whose level cannot change (a report entry).
//! - `position-dropped` — a variable position, which the format has no place for (a report
//!   entry).
//! - `renamed` — a name rewritten injectively (a report entry).
//! - `invalid-name` — a name that is not a valid SBML identifier, refused because renaming is
//!   off (an error).
//! - `annotation-ignored` — the annotations of an element are not RDF; their content is not read
//!   and is left in the document (a report entry).
//! - `annotation-namespace-normalized` — the annotations of a variable sit in the `bqmodel`
//!   namespace; the common model holds the name of the qualifier, and a written document carries
//!   them as biological (`bqbiol`) qualifiers (a report entry).

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use biodivine_lib_sbml::core::{Compartment, MetaId, SBase, SId};
use biodivine_lib_sbml::math::{Math, MathConstant, MathNode, MathOperator};
use biodivine_lib_sbml::qual::{
    AbstractTerm, DefaultTerm, FunctionTerm, QualInput, QualOutput, QualitativeSpecies,
    Sign as SbmlSign, Transition, TransitionInputEffect, TransitionOutputEffect,
};
use biodivine_lib_sbml::xml::{
    Document, OptionalXmlChild, OptionalXmlProperty, RequiredXmlProperty, XmlChildDefault,
    XmlElement, XmlList, XmlSubtype, XmlWrapper,
};
use biodivine_lib_sbml::{NS_HTML, NS_QUAL, NS_SBML_CORE, Sbml, URL_MATHML, URL_PACKAGE_QUAL};

use crate::annotations::{Annotation, Annotations};
use crate::condition::{ComparisonOperator, Condition};
use crate::conversion::{Conversion, ConversionOptions, ConversionReport, Renaming, ReportEntry};
use crate::error::ConversionError;
use crate::logical_model::LogicalModel;
use crate::name::{Level, VariableName};
use crate::rdf::{
    NS_BQBIOL, NS_BQMODEL, QualifiedResource, build_annotation, compact_to_resource,
    model_qualifier_namespace, read_model, read_qualifiers, resources_to_compact,
};
use crate::regulation::{Essentiality, Regulation, Sign};
use crate::update::{Term, UpdateFunction};
use crate::validation::ValidationIssue;
use crate::variable::Variable;

/// The document a conversion starts from: a level-3 SBML shell with the qual package required and
/// an empty model. Everything in it is created during the conversion.
const SKELETON: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8"?>"#,
    r#"<sbml xmlns="http://www.sbml.org/sbml/level3/version1/core" level="3" version="1" "#,
    r#"xmlns:qual="http://www.sbml.org/sbml/level3/version1/qual/version1" qual:required="true">"#,
    r#"<model/></sbml>"#,
);

/// The core content whose presence is outside the qual package and is reported, by the name of
/// the list that holds it.
const CORE_CONTENT_LISTS: [&str; 6] = [
    "species",
    "parameters",
    "reactions",
    "rules",
    "events",
    "initialAssignments",
];

/// A report entry.
fn entry(code: &str, variable: Option<VariableName>, message: impl Into<String>) -> ReportEntry {
    ReportEntry::new(code, variable, message)
}

/// Reads an attribute of an element and parses it as a non-negative integer.
fn read_level_attribute(
    element: &XmlElement,
    attribute: &str,
    what: &str,
) -> Result<Option<u32>, ReportEntry> {
    match element.get_attribute(attribute) {
        None => Ok(None),
        Some(text) => match text.trim().parse::<u32>() {
            Ok(value) => Ok(Some(value)),
            Err(_) => Err(entry(
                "invalid-attribute",
                None,
                format!(
                    "the attribute `{attribute}` of {what} is `{}`, which is not a \
                     non-negative integer",
                    text.trim()
                ),
            )),
        },
    }
}

/// Whether `text` is a valid SBML identifier: the grammar `biodivine-lib-sbml` checks an `id`
/// against, so that a name this converter writes is one the library reads back.
fn is_valid_sid(text: &str) -> bool {
    SId::try_from(text).is_ok()
}

/// The first replacement candidate for a name that is not a valid SBML identifier: every
/// character outside the grammar becomes `_`, and the result is made to start with a letter or an
/// underscore and to be non-empty.
fn propose_sid(text: &str) -> String {
    let mut cleaned: String = text
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() || cleaned.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        cleaned.insert(0, '_');
    }
    cleaned
}

/// Whether a character may appear in the text of an XML document (the XML 1.0 character set).
fn is_valid_xml_char(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\r') || !c.is_control()
}

// ---------------------------------------------------------------------------------------------
// Import: a formula into a condition
// ---------------------------------------------------------------------------------------------

/// What a `<ci>` of a formula resolved to: the level of a variable, or a constant — the
/// `thresholdLevel` of an input, the `outputLevel` of an output, or a numeric literal.
#[derive(Clone)]
enum Operand {
    /// The level of a variable of the model (or of a name nothing defines).
    Variable(VariableName),
    /// A constant level of the transition the formula belongs to.
    Constant(i64),
}

/// The resolution context of one transition's formulas: the inputs and outputs of this
/// transition, whose identifiers a `<ci>` may name (specification section 3.6.1: the identifier
/// of an Input "is interpreted as the thresholdLevel of this Input").
struct FormulaContext<'a> {
    /// Input identifier to (species identifier, `thresholdLevel`).
    inputs: &'a HashMap<String, (String, Option<u32>)>,
    /// Output identifier to `outputLevel`.
    outputs: &'a HashMap<String, Option<u32>>,
    report: &'a mut Vec<ReportEntry>,
}

/// Resolves one `<ci>` of a formula: a species identifier is a variable, an identifier of an
/// input or an output of this transition is the constant the specification gives it, and any
/// other name stays an unknown name for validation to report.
fn resolve_ci(symbol: &str, context: &FormulaContext) -> Result<Operand, ReportEntry> {
    if let Some((_, threshold)) = context.inputs.get(symbol) {
        let threshold = threshold.ok_or_else(|| {
            entry(
                "input-threshold-missing",
                None,
                format!(
                    "the identifier `{symbol}` names an input of the transition that carries no \
                     thresholdLevel, so it has no value to represent; write the threshold as a \
                     number compared with the species level"
                ),
            )
        })?;
        return Ok(Operand::Constant(i64::from(threshold)));
    }
    if let Some(output_level) = context.outputs.get(symbol) {
        let output_level = output_level.ok_or_else(|| {
            entry(
                "input-threshold-missing",
                None,
                format!(
                    "the identifier `{symbol}` names an output of the transition that carries no \
                     outputLevel, so it has no value to represent"
                ),
            )
        })?;
        return Ok(Operand::Constant(i64::from(output_level)));
    }
    // A species identifier, or a name nothing defines: the name stays as it is, and validation
    // reports it as unknown.
    VariableName::new(symbol)
        .map(Operand::Variable)
        .map_err(|_| {
            entry(
                "invalid-formula",
                None,
                format!("the identifier `{symbol}` is empty"),
            )
        })
}

/// The comparison the common model expresses for a MathML operator, `swap` answering whether the
/// operands of the formula stand the other way round.
fn comparison_operator(operator: MathOperator, swap: bool) -> Option<ComparisonOperator> {
    Some(match (operator, swap) {
        (MathOperator::Eq, _) => ComparisonOperator::Equal,
        (MathOperator::Gt, false) | (MathOperator::Lt, true) => ComparisonOperator::Greater,
        (MathOperator::Lt, false) | (MathOperator::Gt, true) => ComparisonOperator::Less,
        (MathOperator::Geq, false) | (MathOperator::Leq, true) => {
            ComparisonOperator::GreaterOrEqual
        }
        (MathOperator::Leq, false) | (MathOperator::Geq, true) => ComparisonOperator::LessOrEqual,
        _ => return None,
    })
}

/// Evaluates `left operator right` on two constant levels.
fn evaluate(level_left: i64, operator: ComparisonOperator, level_right: i64) -> bool {
    match operator {
        ComparisonOperator::Less => level_left < level_right,
        ComparisonOperator::LessOrEqual => level_left <= level_right,
        ComparisonOperator::Equal => level_left == level_right,
        ComparisonOperator::GreaterOrEqual => level_left >= level_right,
        ComparisonOperator::Greater => level_left > level_right,
    }
}

/// The error for an operator the common condition does not define.
fn unsupported(operator: MathOperator, context: &str) -> ReportEntry {
    entry(
        "invalid-formula",
        None,
        format!(
            "the formula uses the operator `<{}/>` in {context}, which the common condition does \
             not define",
            operator.name()
        ),
    )
}

/// Builds a comparison condition from two operands.
fn build_comparison(
    operator: MathOperator,
    left: Operand,
    right: Operand,
) -> Result<Condition, ReportEntry> {
    let (variable, constant, swap) = match (left, right) {
        (Operand::Variable(variable), Operand::Constant(constant)) => (variable, constant, false),
        (Operand::Constant(constant), Operand::Variable(variable)) => (variable, constant, true),
        (Operand::Constant(left), Operand::Constant(right)) => {
            // Two constants of the transition: the comparison is decided at once. This is the
            // specification's reading of an input or output identifier — it represents the
            // threshold — evaluated against the number the formula compares it with.
            let comparison = comparison_operator(operator, false)
                .ok_or_else(|| unsupported(operator, "a comparison of two constants"))?;
            return Ok(if evaluate(left, comparison, right) {
                Condition::True
            } else {
                Condition::False
            });
        }
        (Operand::Variable(left), Operand::Variable(right)) => {
            return Err(entry(
                "invalid-formula",
                None,
                format!(
                    "the formula compares the levels of two variables (`{left}` and `{right}`); \
                     a comparison of the common model compares one variable with a constant"
                ),
            ));
        }
    };
    if constant < 0 {
        return Err(entry(
            "invalid-formula",
            None,
            format!(
                "the formula compares the level of `{variable}` with the negative constant \
                 `{constant}`; a level is never negative"
            ),
        ));
    }
    let level = u32::try_from(constant).map_err(|_| {
        entry(
            "invalid-formula",
            None,
            format!(
                "the formula compares the level of `{variable}` with the constant `{constant}`, \
                 which is above the largest level"
            ),
        )
    })?;
    let level = Level::new(level);
    let operator =
        comparison_operator(operator, swap).ok_or_else(|| unsupported(operator, "a comparison"))?;
    Ok(Condition::comparison(variable, operator, level))
}

/// One step of the iterative walk of a formula.
enum FormulaFrame {
    /// A node to classify; its arguments are walked before it is combined.
    Enter(MathNode),
    /// Combine the `count` conditions built above with an operator.
    Combine {
        operator: MathOperator,
        count: usize,
    },
}

/// Reads a MathML formula into a [`Condition`], iteratively: a formula can nest as deeply as the
/// document writes it, and no input may overflow the stack.
///
/// The walk is post-order over the `apply` tree. A comparison is built directly from its two
/// operands (they are leaves: an identifier or a number), and the Boolean operators combine the
/// conditions of their arguments. An identifier in a Boolean position — a species level used as
/// if it were Boolean — is an error: the specification requires a formula to return a Boolean
/// unambiguously, so a level must be written as a comparison.
fn build_condition(
    formula: &MathNode,
    context: &mut FormulaContext,
) -> Result<Condition, ReportEntry> {
    let mut stack: Vec<FormulaFrame> = vec![FormulaFrame::Enter(formula.clone())];
    let mut built: Vec<Condition> = Vec::new();
    while let Some(frame) = stack.pop() {
        match frame {
            FormulaFrame::Combine { operator, count } => {
                let arguments: Vec<Condition> = built.drain(built.len() - count..).rev().collect();
                let condition = match operator {
                    MathOperator::And => Condition::and(arguments),
                    MathOperator::Or => Condition::or(arguments),
                    MathOperator::Not => {
                        let mut arguments = arguments;
                        if arguments.len() != 1 {
                            return Err(entry(
                                "invalid-formula",
                                None,
                                format!(
                                    "the operator `<not/>` takes exactly one argument, the \
                                     formula gives it {}",
                                    arguments.len()
                                ),
                            ));
                        }
                        Condition::Not(Box::new(arguments.pop().expect("exactly one")))
                    }
                    MathOperator::Implies => {
                        let (left, right) = two_arguments(operator, arguments)?;
                        // The expansion keeps the meaning exactly and is reported.
                        context.report.push(entry(
                            "operator-expanded",
                            None,
                            "the operator `implies` is expanded into `!left | right`",
                        ));
                        Condition::Or(vec![!left, right])
                    }
                    MathOperator::Xor => {
                        let (left, right) = two_arguments(operator, arguments)?;
                        context.report.push(entry(
                            "operator-expanded",
                            None,
                            "the operator `xor` is expanded into `(left & !right) | (!left & right)`",
                        ));
                        Condition::Or(vec![
                            Condition::And(vec![left.clone(), !right.clone()]),
                            Condition::And(vec![!left, right]),
                        ])
                    }
                    _ => return Err(unsupported(operator, "a Boolean position")),
                };
                built.push(condition);
            }
            FormulaFrame::Enter(node) => {
                if !matches!(node, MathNode::Apply(_)) {
                    // A leaf in a Boolean position.
                    let condition = match node {
                        MathNode::Constant {
                            constant: MathConstant::True,
                            ..
                        } => Condition::True,
                        MathNode::Constant {
                            constant: MathConstant::False,
                            ..
                        } => Condition::False,
                        MathNode::Ci(element) => {
                            return Err(entry(
                                "invalid-formula",
                                None,
                                format!(
                                    "the formula uses the identifier `{}` where a Boolean is \
                                     required; the specification requires a formula to return a \
                                     Boolean unambiguously, so a level must be compared, as in \
                                     `eq({}, 1)`",
                                    element.symbol(),
                                    element.symbol()
                                ),
                            ));
                        }
                        MathNode::Cn(element) => {
                            return Err(entry(
                                "invalid-formula",
                                None,
                                format!(
                                    "the formula uses the number `{}` where a Boolean is required",
                                    element.payload()
                                ),
                            ));
                        }
                        _ => {
                            return Err(entry(
                                "invalid-formula",
                                None,
                                format!(
                                    "the formula contains `<{}/>` where a Boolean is required",
                                    node.element_name()
                                ),
                            ));
                        }
                    };
                    built.push(condition);
                    continue;
                }
                let children = node.children();
                let Some(operator_node) = children.first() else {
                    return Err(entry(
                        "invalid-formula",
                        None,
                        "the formula contains an `<apply>` without an operator",
                    ));
                };
                let operator = match operator_node {
                    MathNode::Operator { operator, .. } => *operator,
                    _ => {
                        return Err(entry(
                            "invalid-formula",
                            None,
                            format!(
                                "the `<apply>` of the formula has `<{}/>` as its operator, \
                                 outside the operator subset",
                                operator_node.element_name()
                            ),
                        ));
                    }
                };
                let arguments: Vec<MathNode> = children[1..].to_vec();
                match operator {
                    MathOperator::Eq
                    | MathOperator::Neq
                    | MathOperator::Gt
                    | MathOperator::Geq
                    | MathOperator::Lt
                    | MathOperator::Leq => {
                        if operator == MathOperator::Neq {
                            // `neq` has no counterpart in the common condition; the expansion
                            // keeps the meaning exactly and is reported.
                            if arguments.len() != 2 {
                                return Err(comparison_arity(operator, arguments.len()));
                            }
                            let left = operand_of(&arguments[0], context)?;
                            let right = operand_of(&arguments[1], context)?;
                            context.report.push(entry(
                                "operator-expanded",
                                None,
                                "the comparison `neq` is expanded into `level < k | level > k`",
                            ));
                            let below =
                                build_comparison(MathOperator::Lt, left.clone(), right.clone())?;
                            let above = build_comparison(MathOperator::Gt, left, right)?;
                            built.push(Condition::Or(vec![below, above]));
                            continue;
                        }
                        if arguments.len() != 2 {
                            return Err(comparison_arity(operator, arguments.len()));
                        }
                        let left = operand_of(&arguments[0], context)?;
                        let right = operand_of(&arguments[1], context)?;
                        let condition = build_comparison(operator, left, right)?;
                        built.push(condition);
                    }
                    MathOperator::And | MathOperator::Or | MathOperator::Not => {
                        if arguments.is_empty() {
                            // The constructors fold the empty case.
                            built.push(match operator {
                                MathOperator::And => Condition::True,
                                _ => Condition::False,
                            });
                        } else if arguments.len() == 1 && operator == MathOperator::Not {
                            stack.push(FormulaFrame::Combine { operator, count: 1 });
                            stack.push(FormulaFrame::Enter(arguments[0].clone()));
                        } else {
                            stack.push(FormulaFrame::Combine {
                                operator,
                                count: arguments.len(),
                            });
                            for argument in arguments.iter().rev() {
                                stack.push(FormulaFrame::Enter(argument.clone()));
                            }
                        }
                    }
                    MathOperator::Implies | MathOperator::Xor => {
                        if arguments.len() != 2 {
                            return Err(entry(
                                "invalid-formula",
                                None,
                                format!(
                                    "the operator `<{}/>` takes exactly two arguments, the \
                                     formula gives it {}",
                                    operator.name(),
                                    arguments.len()
                                ),
                            ));
                        }
                        stack.push(FormulaFrame::Combine {
                            operator,
                            count: arguments.len(),
                        });
                        for argument in arguments.iter().rev() {
                            stack.push(FormulaFrame::Enter(argument.clone()));
                        }
                    }
                    _ => return Err(unsupported(operator, "a Boolean position")),
                }
            }
        }
    }
    built
        .pop()
        .ok_or_else(|| entry("invalid-formula", None, "the formula is empty"))
}

/// The two arguments of a binary Boolean operator, or the arity error.
fn two_arguments(
    operator: MathOperator,
    arguments: Vec<Condition>,
) -> Result<(Condition, Condition), ReportEntry> {
    let mut arguments = arguments;
    if arguments.len() != 2 {
        return Err(entry(
            "invalid-formula",
            None,
            format!(
                "the operator `<{}/>` takes exactly two arguments, the formula gives it {}",
                operator.name(),
                arguments.len()
            ),
        ));
    }
    let right = arguments.pop().expect("two arguments");
    let left = arguments.pop().expect("two arguments");
    Ok((left, right))
}

/// The error for a comparison with the wrong number of arguments.
fn comparison_arity(operator: MathOperator, given: usize) -> ReportEntry {
    entry(
        "invalid-formula",
        None,
        format!(
            "the comparison `<{}/>` takes exactly two arguments, the formula gives it {given}",
            operator.name()
        ),
    )
}

/// Reads one argument of a comparison: an identifier or a number.
fn operand_of(node: &MathNode, context: &FormulaContext) -> Result<Operand, ReportEntry> {
    match node {
        MathNode::Ci(element) => {
            let symbol = element.symbol();
            if symbol.is_empty() {
                return Err(entry(
                    "invalid-formula",
                    None,
                    "the formula contains an empty `<ci>` element",
                ));
            }
            resolve_ci(&symbol, context)
        }
        MathNode::Cn(element) => {
            let payload = element.payload();
            payload
                .trim()
                .parse::<i64>()
                .map(Operand::Constant)
                .map_err(|_| {
                    entry(
                        "invalid-formula",
                        None,
                        format!(
                            "the formula compares with `{}`, which is not an integer",
                            payload.trim()
                        ),
                    )
                })
        }
        _ => Err(entry(
            "invalid-formula",
            None,
            format!(
                "the formula compares `<{}/>` with a level; a comparison takes an identifier or \
                 a number",
                node.element_name()
            ),
        )),
    }
}

/// Reads the `<math>` formula of a `<functionTerm>` element, or reports what is wrong with it.
fn formula_of(term: &XmlElement) -> Result<MathNode, ReportEntry> {
    let math = term
        .child_elements()
        .into_iter()
        .find(|child| child.tag_name() == "math" && child.namespace_url() == URL_MATHML)
        .ok_or_else(|| {
            entry(
                "invalid-formula",
                None,
                "a function term has no MathML `math` element",
            )
        })?;
    MathNode::try_from_element(math)
        .and_then(|node| match node {
            MathNode::Math(math) => math.expression(),
            _ => None,
        })
        .ok_or_else(|| {
            entry(
                "invalid-formula",
                None,
                "the `math` element of a function term is not a formula of the SBML subset",
            )
        })
}

/// One term of a `<listOfFunctionTerms>` element, read from the document.
enum TermKind {
    Default(u32),
    Function { level: u32, formula: MathNode },
}

/// Reads one term of a `<listOfFunctionTerms>` element, or `None` for a child that is not a term.
fn read_term(term: &XmlElement) -> Result<Option<TermKind>, ReportEntry> {
    match term.tag_name().as_str() {
        "defaultTerm" => {
            let level = term
                .get_attribute("resultLevel")
                .and_then(|text| text.trim().parse::<u32>().ok())
                .ok_or_else(|| {
                    entry(
                        "invalid-attribute",
                        None,
                        "a default term has no `resultLevel` or it is not a non-negative integer",
                    )
                })?;
            Ok(Some(TermKind::Default(level)))
        }
        "functionTerm" => {
            let level = term
                .get_attribute("resultLevel")
                .and_then(|text| text.trim().parse::<u32>().ok())
                .ok_or_else(|| {
                    entry(
                        "invalid-attribute",
                        None,
                        "a function term has no `resultLevel` or it is not a non-negative integer",
                    )
                })?;
            Ok(Some(TermKind::Function {
                level,
                formula: formula_of(term)?,
            }))
        }
        _ => Ok(None),
    }
}

/// The free-text notes of an element: one note per `<p>` of its XHTML body, or the whole body
/// text when it has no paragraph. The annotations of an element are raw XML as far as
/// `biodivine-lib-sbml` exposes them; the RDF `annotation` content is left to a later conversion
/// step and is not read here.
/// The `annotation` child of an element, when it has one. The child is looked up by its local
/// name: a document writes it in the namespace that is in scope for the element (the document
/// element of a Level 3 Version 1 document is the core namespace; a document this crate writes
/// leaves it in none), and both are the same `annotation` element to the reader.
fn annotation_child(element: &XmlElement) -> Option<XmlElement> {
    element
        .child_elements()
        .into_iter()
        .find(|child| child.tag_name() == "annotation")
}

/// Whether every character of `text` can appear in an XML document.
fn valid_text(text: &str) -> bool {
    text.chars().all(is_valid_xml_char)
}

fn read_notes(element: &XmlElement) -> Vec<String> {
    let Some(notes) = element
        .child_elements()
        .into_iter()
        .find(|child| child.tag_name() == "notes")
    else {
        return Vec::new();
    };
    let Some(body) = notes
        .child_elements()
        .into_iter()
        .find(|child| child.tag_name() == "body")
    else {
        return Vec::new();
    };
    let paragraphs: Vec<XmlElement> = body
        .child_elements()
        .into_iter()
        .filter(|child| child.tag_name() == "p")
        .collect();
    if paragraphs.is_empty() {
        let text = body.text_content();
        let text = text.trim();
        if text.is_empty() {
            Vec::new()
        } else {
            vec![text.to_string()]
        }
    } else {
        paragraphs
            .iter()
            .map(|paragraph| paragraph.text_content().trim().to_string())
            .filter(|text| !text.is_empty())
            .collect()
    }
}

/// The children of a list element of a transition (`listOfInputs`, `listOfOutputs` or
/// `listOfFunctionTerms`), read from the raw element so that a transition without the list is
/// `None` and a malformed one is a diagnostic, never a panic.
fn qual_child_list(element: &XmlElement, name: &str) -> Option<Vec<XmlElement>> {
    element
        .child_elements()
        .into_iter()
        .find(|child| child.tag_name() == name && child.namespace_url() == URL_PACKAGE_QUAL)
        .map(|list| list.child_elements())
}

// ---------------------------------------------------------------------------------------------
// Import: the document into the model
// ---------------------------------------------------------------------------------------------

/// Reads an SBML-qual document into the common model. See the [module documentation](self).
///
/// ```
/// use biodivine_lib_io_logical::{LogicalModel, VariableName, sbml};
/// use biodivine_lib_sbml::Sbml;
///
/// let document = Sbml::read_str(r#"
/// <sbml xmlns="http://www.sbml.org/sbml/level3/version1/core" level="3" version="1"
///       xmlns:qual="http://www.sbml.org/sbml/level3/version1/qual/version1" qual:required="true">
///   <model>
///     <listOfCompartments><compartment id="cell" constant="true"/></listOfCompartments>
///     <qual:listOfQualitativeSpecies>
///       <qual:qualitativeSpecies qual:id="target" qual:compartment="cell"
///                                qual:maxLevel="1" qual:constant="false"/>
///       <qual:qualitativeSpecies qual:id="signal" qual:compartment="cell"
///                                qual:maxLevel="1" qual:constant="true"/>
///     </qual:listOfQualitativeSpecies>
///     <qual:listOfTransitions>
///       <qual:transition>
///         <qual:listOfInputs>
///           <qual:input qual:qualitativeSpecies="signal" qual:transitionEffect="none"/>
///         </qual:listOfInputs>
///         <qual:listOfOutputs>
///           <qual:output qual:qualitativeSpecies="target" qual:transitionEffect="assignmentLevel"/>
///         </qual:listOfOutputs>
///         <qual:listOfFunctionTerms>
///           <qual:defaultTerm qual:resultLevel="0"/>
///           <qual:functionTerm qual:resultLevel="1">
///             <math xmlns="http://www.w3.org/1998/Math/MathML">
///               <apply><eq/><ci>signal</ci><cn type="integer">1</cn></apply>
///             </math>
///           </qual:functionTerm>
///         </qual:listOfFunctionTerms>
///       </qual:transition>
///     </qual:listOfTransitions>
///   </model>
/// </sbml>"#).unwrap();
/// let conversion = sbml::to_logical(&document).expect("a qual document");
/// let model: &LogicalModel = conversion.value();
/// let target = model.find_variable(&VariableName::new("target").unwrap()).unwrap();
/// assert_eq!(target.update_function().terms().unwrap().len(), 1);
/// // The species carry compartments, which the common model has no place for: that is reported.
/// assert!(conversion
///     .report()
///     .entries()
///     .iter()
///     .any(|e| e.code() == "compartment-dropped"));
/// ```
pub fn to_logical(document: &Sbml) -> Result<Conversion<LogicalModel>, ConversionError> {
    let mut report: Vec<ReportEntry> = Vec::new();
    let mut errors: Vec<ReportEntry> = Vec::new();
    let mut logical = LogicalModel::new();

    let Some(model) = document.model().get() else {
        let error = ConversionError::new(vec![entry(
            "no-model",
            None,
            "the document has no `<model>` element",
        )])
        .expect("an error is not empty");
        return Err(error);
    };

    // Core content outside the qual package is not part of a qualitative model; it is reported,
    // never read.
    let present: Vec<&str> = CORE_CONTENT_LISTS
        .iter()
        .copied()
        .filter(|name| match *name {
            "species" => model.species().get().is_some_and(|list| !list.is_empty()),
            "parameters" => model
                .parameters()
                .get()
                .is_some_and(|list| !list.is_empty()),
            "reactions" => model.reactions().get().is_some_and(|list| !list.is_empty()),
            "rules" => model.rules().get().is_some_and(|list| !list.is_empty()),
            "events" => model.events().get().is_some_and(|list| !list.is_empty()),
            _ => model
                .initial_assignments()
                .get()
                .is_some_and(|list| !list.is_empty()),
        })
        .collect();
    if !present.is_empty() {
        report.push(entry(
            "core-content-ignored",
            None,
            format!(
                "the core SBML content `{}` is outside the qual package and is not read",
                present.join("`, `")
            ),
        ));
    }

    // The species, in document order.
    let mut species_names: HashSet<String> = HashSet::new();
    let mut has_compartments = false;
    let mut constants: Vec<VariableName> = Vec::new();
    if let Some(list) = model.qual_species().get() {
        let species_elements: Vec<XmlElement> =
            list.iter().map(|s| s.xml_element().clone()).collect();
        for (index, element) in species_elements.iter().enumerate() {
            match read_species(element, index) {
                Ok((mut variable, constant, notes)) => {
                    let name = variable.identifier().clone();
                    if species_names.contains(name.as_str()) {
                        errors.push(entry(
                            "duplicate-species",
                            Some(name.clone()),
                            format!("the species `{name}` is declared more than once"),
                        ));
                        continue;
                    }
                    if element.get_attribute("compartment").is_some() {
                        has_compartments = true;
                    }
                    if constant {
                        constants.push(name.clone());
                    }
                    let mut annotations = Annotations::new();
                    for note in notes {
                        annotations.add_note(note);
                    }
                    if let Some(annotation) = annotation_child(element) {
                        let content = read_qualifiers(&annotation);
                        if content.recognized {
                            let mut normalized = false;
                            for (qualifier, namespace, resource) in
                                resources_to_compact(&content.qualifiers)
                            {
                                if namespace == NS_BQMODEL {
                                    normalized = true;
                                }
                                annotations.add_qualifier(Annotation::new(qualifier, resource));
                            }
                            if normalized {
                                report.push(entry(
                                    "annotation-namespace-normalized",
                                    Some(name.clone()),
                                    format!(
                                        "the annotations of `{name}` sit in the `bqmodel` namespace; \
                                         the common model holds the name of the qualifier, and the \
                                         written document carries them as biological (`bqbiol`) \
                                         qualifiers"
                                    ),
                                ));
                            }
                        } else {
                            report.push(entry(
                                "annotation-ignored",
                                Some(name.clone()),
                                format!(
                                    "the annotations of `{name}` are not RDF; their content is not \
                                     read"
                                ),
                            ));
                        }
                    }
                    variable.set_annotations(annotations);
                    if let Err(error) = logical.add_variable(variable) {
                        errors.push(entry(
                            "invalid-attribute",
                            Some(name.clone()),
                            error.to_string(),
                        ));
                    }
                    species_names.insert(name.as_str().to_string());
                }
                Err(error) => errors.push(error),
            }
        }
    }
    for name in &constants {
        report.push(entry(
            "constant-species",
            Some(name.clone()),
            "the species is marked `constant`: its level never changes; the common model holds \
             it as a variable without an update function",
        ));
    }

    // The transitions, in document order.
    if let Some(transitions) = model.transitions().get() {
        let transition_elements: Vec<XmlElement> = transitions
            .iter()
            .map(|t| t.xml_element().clone())
            .collect();
        for (index, element) in transition_elements.iter().enumerate() {
            if let Err(error) = read_transition(
                element,
                index,
                &mut logical,
                &species_names,
                &mut report,
                &mut errors,
            ) {
                errors.push(error);
            }
        }
    }

    if has_compartments
        || model
            .compartments()
            .get()
            .is_some_and(|list| !list.is_empty())
    {
        report.push(entry(
            "compartment-dropped",
            None,
            "the species carry compartments; the common model has no place for them",
        ));
    }

    // The annotations of the model as a whole: its notes, its RDF qualifiers, its creators and
    // its dates.
    let model_xml = model.xml_element();
    let mut model_annotations = Annotations::new();
    for note in read_notes(model_xml) {
        model_annotations.add_note(note);
    }
    if let Some(annotation) = annotation_child(model_xml) {
        let (content, creators, contributors, created, modified) = read_model(&annotation);
        if content.recognized {
            for (qualifier, _namespace, resource) in resources_to_compact(&content.qualifiers) {
                model_annotations.add_qualifier(Annotation::new(qualifier, resource));
            }
            for creator in creators {
                model_annotations.add_creator(creator);
            }
            for contributor in contributors {
                model_annotations.add_contributor(contributor);
            }
            model_annotations.set_created(created);
            model_annotations.set_modified(modified);
        } else {
            report.push(entry(
                "annotation-ignored",
                None,
                "the annotations of the model are not RDF; their content is not read",
            ));
        }
    }
    logical.set_annotations(model_annotations);

    if !errors.is_empty() {
        let error = ConversionError::new(errors).expect("errors are not empty");
        return Err(error);
    }

    // Conflicting terms are a property of the model, decided by the validation machinery; the
    // conversion reports them and keeps the document order, which is what the specification's
    // "the first matching term wins" reads over.
    let validation = logical.validate();
    for issue in validation.issues() {
        if issue.code() == ValidationIssue::CODE_CONFLICTING_TERMS {
            report.push(entry(
                "conflicting-terms",
                issue.variable().cloned(),
                issue.message(),
            ));
        }
    }

    Ok(Conversion::new(logical, ConversionReport::new(report)))
}

/// Reads one qualitative species element into a variable, reporting what the document says.
fn read_species(
    species: &XmlElement,
    index: usize,
) -> Result<(Variable, bool, Vec<String>), ReportEntry> {
    let what = format!("the qualitative species number {}", index + 1);
    let id = species
        .get_attribute("id")
        .filter(|text| !text.trim().is_empty())
        .ok_or_else(|| {
            entry(
                "missing-species-id",
                None,
                format!("{what} has no `qual:id`"),
            )
        })?;
    let name = VariableName::new(id.clone()).map_err(|_| {
        entry(
            "missing-species-id",
            None,
            format!("{what} has an empty `qual:id`"),
        )
    })?;
    let mut variable = Variable::new(name.clone());
    if let Some(display) = species.get_attribute("name") {
        variable.set_display_name(display);
    }
    let max_level = read_level_attribute(species, "maxLevel", &what)?.unwrap_or(1);
    variable
        .set_max_level(Level::new(max_level))
        .map_err(|error| entry("invalid-attribute", Some(name.clone()), error.to_string()))?;
    if let Some(initial) = read_level_attribute(species, "initialLevel", &what)? {
        variable
            .set_initial_level(Level::new(initial))
            .map_err(|error| {
                entry(
                    "invalid-attribute",
                    Some(name.clone()),
                    format!("{what}: {error}"),
                )
            })?;
    }
    let constant = match species.get_attribute("constant") {
        None => false,
        Some(text) => match text.trim() {
            "true" => true,
            "false" => false,
            _ => {
                return Err(entry(
                    "invalid-attribute",
                    Some(name.clone()),
                    format!(
                        "the attribute `qual:constant` of {what} is `{}`, which is neither \
                         `true` nor `false`",
                        text.trim()
                    ),
                ));
            }
        },
    };
    let notes = read_notes(species);
    Ok((variable, constant, notes))
}

/// Reads one transition: its update function goes to every species it outputs, and its inputs
/// become regulations of those species.
fn read_transition(
    element: &XmlElement,
    index: usize,
    logical: &mut LogicalModel,
    species_names: &HashSet<String>,
    report: &mut Vec<ReportEntry>,
    errors: &mut Vec<ReportEntry>,
) -> Result<(), ReportEntry> {
    let what = format!("the transition number {}", index + 1);

    // The inputs, read from the raw attributes so that a malformed one is a diagnostic.
    let mut input_constants: HashMap<String, (String, Option<u32>)> = HashMap::new();
    let mut regulations: Vec<(String, SbmlSign, Option<u32>)> = Vec::new();
    if let Some(input_elements) = qual_child_list(element, "listOfInputs") {
        for input_element in input_elements {
            let species = input_element
                .get_attribute("qualitativeSpecies")
                .filter(|text| !text.trim().is_empty())
                .ok_or_else(|| {
                    entry(
                        "unknown-species",
                        None,
                        format!("{what} has an input without a `qual:qualitativeSpecies`"),
                    )
                })?;
            if !species_names.contains(&species) {
                errors.push(entry(
                    "unknown-species",
                    None,
                    format!(
                        "{what} has an input whose species `{species}` the document does not \
                         declare"
                    ),
                ));
            }
            let effect = match input_element.get_attribute("transitionEffect") {
                Some(text) => {
                    TransitionInputEffect::try_from(text.trim().to_owned()).map_err(|error| {
                        entry(
                            "invalid-attribute",
                            None,
                            format!("{what} has an input with {error}"),
                        )
                    })?
                }
                None => {
                    return Err(entry(
                        "invalid-attribute",
                        None,
                        format!("{what} has an input without a `qual:transitionEffect`"),
                    ));
                }
            };
            if matches!(effect, TransitionInputEffect::Consumption) {
                errors.push(entry(
                    "consumption-effect",
                    None,
                    format!(
                        "{what} consumes the species `{species}`; the common model has no place \
                         for a level change outside the terms"
                    ),
                ));
            }
            let threshold =
                read_level_attribute(&input_element, "thresholdLevel", &format!("{what} input"))?;
            let sign = match input_element.get_attribute("sign") {
                None => SbmlSign::Unknown,
                Some(text) => SbmlSign::try_from(text.trim().to_owned()).map_err(|error| {
                    entry(
                        "invalid-attribute",
                        None,
                        format!("{what} has an input with {error}"),
                    )
                })?,
            };
            if let Some(id) = input_element.get_attribute("id") {
                input_constants.insert(id, (species.clone(), threshold));
            }
            regulations.push((species, sign, threshold));
        }
    }

    // The outputs.
    let mut output_constants: HashMap<String, Option<u32>> = HashMap::new();
    let mut outputs_species: Vec<String> = Vec::new();
    if let Some(output_elements) = qual_child_list(element, "listOfOutputs") {
        for output_element in output_elements {
            let species = output_element
                .get_attribute("qualitativeSpecies")
                .filter(|text| !text.trim().is_empty())
                .ok_or_else(|| {
                    entry(
                        "unknown-species",
                        None,
                        format!("{what} has an output without a `qual:qualitativeSpecies`"),
                    )
                })?;
            if !species_names.contains(&species) {
                errors.push(entry(
                    "unknown-species",
                    None,
                    format!(
                        "{what} has an output whose species `{species}` the document does not \
                         declare"
                    ),
                ));
                continue;
            }
            let effect = match output_element.get_attribute("transitionEffect") {
                Some(text) => {
                    TransitionOutputEffect::try_from(text.trim().to_owned()).map_err(|error| {
                        entry(
                            "invalid-attribute",
                            None,
                            format!("{what} has an output with {error}"),
                        )
                    })?
                }
                None => {
                    return Err(entry(
                        "invalid-attribute",
                        None,
                        format!("{what} has an output without a `qual:transitionEffect`"),
                    ));
                }
            };
            if matches!(effect, TransitionOutputEffect::Production) {
                errors.push(entry(
                    "production-effect",
                    None,
                    format!(
                        "{what} produces the species `{species}`; the common model has no place \
                         for a level change outside the terms"
                    ),
                ));
            }
            let output_level =
                read_level_attribute(&output_element, "outputLevel", &format!("{what} output"))?;
            if let Some(id) = output_element.get_attribute("id") {
                output_constants.insert(id, output_level);
            }
            outputs_species.push(species);
        }
    }

    if outputs_species.is_empty() {
        report.push(entry(
            "outputless-transition",
            None,
            format!("{what} has no output; it changes no level"),
        ));
        return Ok(());
    }

    // The notes of the transition and of its inputs and outputs join the notes of the variables
    // the transition assigns, so that they survive the round trip.
    let mut collected_notes = read_notes(element);
    if let Some(input_elements) = qual_child_list(element, "listOfInputs") {
        for input_element in input_elements {
            collected_notes.extend(read_notes(&input_element));
        }
    }
    if let Some(output_elements) = qual_child_list(element, "listOfOutputs") {
        for output_element in output_elements {
            collected_notes.extend(read_notes(&output_element));
        }
    }

    // The terms, in document order.
    let mut terms: Vec<Term> = Vec::new();
    let mut default_level = Level::new(0);
    let mut has_terms_list = false;
    if let Some(term_elements) = qual_child_list(element, "listOfFunctionTerms") {
        has_terms_list = true;
        for term_element in term_elements {
            let Some(term) = read_term(&term_element)? else {
                continue;
            };
            match term {
                TermKind::Default(level) => default_level = Level::new(level),
                TermKind::Function { level, formula } => {
                    let mut context = FormulaContext {
                        inputs: &input_constants,
                        outputs: &output_constants,
                        report,
                    };
                    let condition = build_condition(&formula, &mut context)?;
                    terms.push(Term::new(Level::new(level), condition));
                }
            }
        }
    }

    // The update function of every output species: the first transition with terms wins.
    if has_terms_list {
        for species in &outputs_species {
            let Ok(name) = VariableName::new(species.clone()) else {
                continue;
            };
            let Some(variable) = logical.find_variable_mut(&name) else {
                continue;
            };
            if !variable.update_function().is_unknown() {
                report.push(entry(
                    "multiple-transitions",
                    Some(name),
                    format!(
                        "{what} assigns `{species}`, which an earlier transition already \
                         assigns; the first one wins"
                    ),
                ));
                continue;
            }
            let update = UpdateFunction::Specified {
                terms: terms.clone(),
                default_level,
            };
            if let Err(error) = variable.set_update_function(update) {
                errors.push(entry(
                    "invalid-attribute",
                    Some(name),
                    format!("{what}: {error}"),
                ));
            }
        }
    }

    // The notes of the transition and its parts, once per assigned species.
    if !collected_notes.is_empty() {
        for species in &outputs_species {
            let Ok(name) = VariableName::new(species.clone()) else {
                continue;
            };
            let Some(variable) = logical.find_variable_mut(&name) else {
                continue;
            };
            let mut annotations = variable.annotations().clone();
            for note in &collected_notes {
                annotations.add_note(note.clone());
            }
            variable.set_annotations(annotations);
        }
    }

    // The annotations of the transition join the annotations of the variables it assigns, the
    // way its notes do.
    if let Some(annotation) = annotation_child(element) {
        let content = read_qualifiers(&annotation);
        if content.recognized {
            let pairs = resources_to_compact(&content.qualifiers);
            let normalized = pairs
                .iter()
                .any(|(_qualifier, namespace, _resource)| namespace == NS_BQMODEL);
            for species in &outputs_species {
                let Ok(name) = VariableName::new(species.clone()) else {
                    continue;
                };
                let Some(variable) = logical.find_variable_mut(&name) else {
                    continue;
                };
                let mut annotations = variable.annotations().clone();
                for (qualifier, _namespace, resource) in &pairs {
                    annotations.add_qualifier(Annotation::new(qualifier.clone(), resource.clone()));
                }
                variable.set_annotations(annotations);
            }
            if normalized {
                report.push(entry(
                    "annotation-namespace-normalized",
                    None,
                    format!(
                        "{what} carries annotations in the `bqmodel` namespace; the common model \
                         holds the name of the qualifier, and the written document carries them as \
                         biological (`bqbiol`) qualifiers"
                    ),
                ));
            }
        } else {
            report.push(entry(
                "annotation-ignored",
                None,
                format!("{what} has annotations that are not RDF; their content is not read"),
            ));
        }
    }

    // The regulations: every input of a transition with outputs regulates its species.
    for (species, sign, threshold) in &regulations {
        for target in &outputs_species {
            let (Ok(source), Ok(target_name)) = (
                VariableName::new(species.clone()),
                VariableName::new(target.clone()),
            ) else {
                continue;
            };
            let sign = match sign {
                SbmlSign::Positive => Sign::Positive,
                SbmlSign::Negative => Sign::Negative,
                SbmlSign::Dual => Sign::Dual,
                SbmlSign::Unknown => Sign::Unknown,
            };
            let mut regulation = Regulation::new(source, target_name).with_sign(sign);
            if let Some(threshold) = threshold {
                regulation = regulation.with_threshold(Level::new(*threshold));
            }
            if let Err(error) = logical.add_regulation(regulation) {
                errors.push(entry("invalid-attribute", None, error.to_string()));
            }
        }
    }

    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Export: the model into a document
// ---------------------------------------------------------------------------------------------

/// The Boolean operator a `Combine` frame of the export walk builds.
#[derive(Clone, Copy)]
enum CombineKind {
    Not,
    And,
    Or,
}

/// Writes a condition as a MathML formula, iteratively: a condition can nest as deeply as the
/// model holds it, and no build may overflow the stack.
fn condition_to_node(condition: &Condition, document: &Document) -> Result<MathNode, ReportEntry> {
    enum Frame<'a> {
        Visit(&'a Condition),
        Combine { kind: CombineKind, count: usize },
    }
    let mut stack: Vec<Frame> = vec![Frame::Visit(condition)];
    let mut built: Vec<MathNode> = Vec::new();
    while let Some(frame) = stack.pop() {
        match frame {
            Frame::Visit(node) => match node {
                Condition::True => built.push(MathConstant::True.node(document.clone())),
                Condition::False => built.push(MathConstant::False.node(document.clone())),
                Condition::Comparison {
                    variable,
                    operator,
                    level,
                } => {
                    let operator = match operator {
                        ComparisonOperator::Less => MathOperator::Lt,
                        ComparisonOperator::LessOrEqual => MathOperator::Leq,
                        ComparisonOperator::Equal => MathOperator::Eq,
                        ComparisonOperator::GreaterOrEqual => MathOperator::Geq,
                        ComparisonOperator::Greater => MathOperator::Gt,
                    };
                    built.push(MathNode::apply(
                        document.clone(),
                        operator,
                        [
                            MathNode::ci(document.clone(), variable.as_str()),
                            MathNode::integer(document.clone(), i64::from(level.value())),
                        ],
                    ));
                }
                Condition::Not(inner) => {
                    stack.push(Frame::Combine {
                        kind: CombineKind::Not,
                        count: 1,
                    });
                    stack.push(Frame::Visit(inner));
                }
                Condition::And(children) | Condition::Or(children) => {
                    let kind = if matches!(node, Condition::And(_)) {
                        CombineKind::And
                    } else {
                        CombineKind::Or
                    };
                    match children.len() {
                        // The constructors of the condition fold these; a hand-built condition
                        // can still carry them.
                        0 => built.push(match kind {
                            CombineKind::And => MathConstant::True.node(document.clone()),
                            _ => MathConstant::False.node(document.clone()),
                        }),
                        1 => stack.push(Frame::Visit(&children[0])),
                        _ => {
                            stack.push(Frame::Combine {
                                kind,
                                count: children.len(),
                            });
                            for child in children.iter().rev() {
                                stack.push(Frame::Visit(child));
                            }
                        }
                    }
                }
                Condition::Call { function, .. } => {
                    return Err(entry(
                        "call-not-expressible",
                        None,
                        format!(
                            "the condition calls the uninterpreted function `{function}`, which \
                             SBML-qual has no place for"
                        ),
                    ));
                }
            },
            Frame::Combine { kind, count } => {
                let arguments: Vec<MathNode> = built.drain(built.len() - count..).rev().collect();
                let operator = match kind {
                    CombineKind::Not => MathOperator::Not,
                    CombineKind::And => MathOperator::And,
                    CombineKind::Or => MathOperator::Or,
                };
                built.push(MathNode::apply(document.clone(), operator, arguments));
            }
        }
    }
    built
        .pop()
        .ok_or_else(|| entry("invalid-formula", None, "the condition is empty"))
}

/// The variables a condition references, in order of first appearance (crate-internal tree walk).
fn referenced_variables(condition: &Condition) -> Vec<VariableName> {
    let (nodes, _) = crate::condition::collect_nodes(condition);
    let mut seen: HashSet<String> = HashSet::new();
    let mut names: Vec<VariableName> = Vec::new();
    for node in nodes {
        if let Condition::Comparison { variable, .. } = node
            && seen.insert(variable.as_str().to_string())
            && let Ok(name) = VariableName::new(variable.as_str())
        {
            names.push(name);
        }
    }
    names
}

/// The notes of a variable as an XHTML `notes` element, or the error when a note holds a
/// character that cannot appear in an XML document.
fn notes_element(document: &Document, notes: &[String]) -> Result<XmlElement, ReportEntry> {
    for note in notes {
        if !note.chars().all(is_valid_xml_char) {
            return Err(entry(
                "invalid-text",
                None,
                "a note holds a character that cannot appear in an XML document",
            ));
        }
    }
    let notes_element = XmlElement::new_qualified(document.clone(), "notes", NS_SBML_CORE);
    let body = XmlElement::new_qualified(document.clone(), "body", NS_HTML);
    for note in notes {
        let paragraph = XmlElement::new_qualified(document.clone(), "p", NS_HTML);
        paragraph.set_text_content(note);
        body.element().append_child(paragraph.element().node());
    }
    notes_element.element().append_child(body.element().node());
    Ok(notes_element)
}

/// The first identifier based on `base` that `used` does not hold.
fn fresh_id(base: &str, used: &HashSet<String>) -> String {
    if !used.contains(base) {
        return base.to_string();
    }
    let mut attempt = 2;
    loop {
        let candidate = format!("{base}_{attempt}");
        if !used.contains(&candidate) {
            return candidate;
        }
        attempt += 1;
    }
}

/// Writes a common model as an SBML-qual document. See the [module documentation](self).
///
/// ```
/// use biodivine_lib_io_logical::{
///     ComparisonOperator, Condition, ConversionOptions, Level, LogicalModel, Regulation, Sign,
///     Term, UpdateFunction, Variable, VariableName, sbml,
/// };
///
/// let a = VariableName::new("a").unwrap();
/// let b = VariableName::new("b").unwrap();
/// let mut model = LogicalModel::new();
/// model.add_variable(Variable::new(a.clone())).unwrap();
/// let mut b_variable = Variable::new(b.clone());
/// b_variable
///     .set_update_function(UpdateFunction::Specified {
///         terms: vec![Term::new(
///             Level::new(1),
///             Condition::comparison(a.clone(), ComparisonOperator::GreaterOrEqual, Level::new(1)),
///         )],
///         default_level: Level::new(0),
///     })
///     .unwrap();
/// model.add_variable(b_variable).unwrap();
/// // The regulation is what the written transition carries as an input; without it the
/// // round trip would grow one (an input is a regulation as far as the document says).
/// model
///     .add_regulation(Regulation::new(a.clone(), b.clone()).with_sign(Sign::Positive))
///     .unwrap();
///
/// let conversion =
///     sbml::from_logical(&model, &ConversionOptions::default()).expect("a Boolean model");
/// let written = conversion.value().to_xml_string().unwrap();
/// assert!(written.contains("<ci>a</ci>"));
/// // What was written reads back as the model it came from.
/// let read = biodivine_lib_sbml::Sbml::read_str(&written).unwrap();
/// let back = sbml::to_logical(&read).expect("reads back");
/// assert_eq!(back.value(), &model);
/// ```
pub fn from_logical(
    model: &LogicalModel,
    options: &ConversionOptions,
) -> Result<Conversion<Sbml>, ConversionError> {
    let mut report: Vec<ReportEntry> = Vec::new();
    let mut errors: Vec<ReportEntry> = Vec::new();

    // Names the format cannot express: rewrite injectively, or refuse.
    let renamed: Cow<LogicalModel> = match options.renaming() {
        Renaming::Refuse => {
            for variable in model.variables() {
                if !is_valid_sid(variable.identifier().as_str()) {
                    errors.push(entry(
                        "invalid-name",
                        Some(variable.identifier().clone()),
                        format!(
                            "the name `{}` is not a valid SBML identifier; enable renaming to \
                             rewrite it",
                            variable.identifier()
                        ),
                    ));
                }
            }
            Cow::Borrowed(model)
        }
        Renaming::Allow => match model.rename_invalid_names(is_valid_sid, propose_sid) {
            Ok(rewriting) => {
                report.extend(rewriting.report().entries().iter().cloned());
                Cow::Owned(rewriting.model().clone())
            }
            Err(error) => {
                errors.push(entry("invalid-name", None, error.to_string()));
                Cow::Borrowed(model)
            }
        },
    };
    if !errors.is_empty() {
        let error = ConversionError::new(errors).expect("errors are not empty");
        return Err(error);
    }

    // The specification requires that states where several terms hold give them equal levels
    // (section 3.6.6); making the terms disjoint satisfies that outright and preserves the level
    // every state selects, so it never changes the dynamics. Already-disjoint terms come back
    // unchanged.
    let working = renamed.disjoint_update_functions();

    // Every condition must resolve against the variables of the model, or the written document
    // could not name them.
    for variable in working.variables() {
        if let UpdateFunction::Specified { terms, .. } = variable.update_function() {
            for term in terms {
                for name in referenced_variables(term.condition()) {
                    if working.find_variable(&name).is_none() {
                        errors.push(entry(
                            "unknown-variable",
                            Some(name.clone()),
                            format!(
                                "the condition of `{}` references `{name}`, which the model does \
                                 not define; the written document could not resolve it",
                                variable.identifier()
                            ),
                        ));
                    }
                }
            }
        }
    }
    if !errors.is_empty() {
        let error = ConversionError::new(errors).expect("errors are not empty");
        return Err(error);
    }

    // The document.
    let sbml = Sbml::read_str(SKELETON).map_err(|error| {
        ConversionError::new(vec![entry(
            "document-error",
            None,
            format!("the SBML library refuses the skeleton document: {error}"),
        )])
        .expect("an error is not empty")
    })?;
    let model_element = sbml.model().get().expect("the skeleton has a model");
    let document = model_element.xml_element().document();

    // One compartment for every species, its identifier clear of every variable name.
    let mut used: HashSet<String> = working
        .variables()
        .iter()
        .map(|variable| variable.identifier().as_str().to_string())
        .collect();
    let compartment_id = fresh_id("compartment_0", &used);
    used.insert(compartment_id.clone());
    let compartment_sid = SId::try_from(compartment_id.as_str()).expect("a valid identifier");
    let compartment = Compartment::new(document.clone(), true);
    compartment.id().set(&compartment_sid);
    model_element
        .compartments()
        .get_or_create()
        .push(compartment);

    // The species, in model order. The counter numbers the `metaid` of every element that
    // carries RDF annotations, in document order.
    let mut metaid: u32 = 0;
    for variable in working.variables() {
        let name = variable.identifier().as_str();
        let species_sid = SId::try_from(name).expect("renamed above");
        let species = QualitativeSpecies::new(
            document.clone(),
            species_sid,
            compartment_sid.clone(),
            variable.max_level().value() == 0,
        );
        if let Some(display) = variable.display_name() {
            species.name().set_some(&display.to_owned());
        }
        species.max_level().set_some(&variable.max_level().value());
        if let Some(initial) = variable.initial_level() {
            species.initial_level().set_some(&initial.value());
        }
        let notes = variable.annotations().notes();
        if !notes.is_empty() {
            match notes_element(&document, notes) {
                Ok(element) => {
                    species.notes().set(element);
                }
                Err(error) => {
                    errors.push(error);
                    continue;
                }
            }
        }
        // The annotations of the variable as RDF on the species element: one biological
        // qualifier element per pair, the subject the `metaid` of the species.
        let qualifiers = variable.annotations().qualifiers();
        if !qualifiers.is_empty() {
            let mut invalid = false;
            let mut resources: Vec<String> = Vec::with_capacity(qualifiers.len());
            for annotation in qualifiers {
                if !valid_text(annotation.qualifier()) || !valid_text(annotation.resource()) {
                    invalid = true;
                    break;
                }
                resources.push(compact_to_resource(annotation.resource()));
            }
            if invalid {
                errors.push(entry(
                    "invalid-text",
                    Some(variable.identifier().clone()),
                    "an annotation of the variable holds a character that cannot appear in an XML \
                     document",
                ));
            } else {
                metaid += 1;
                let metaid_text = format!("metaid_{metaid:07}");
                let meta_id = MetaId::try_from(metaid_text.as_str())
                    .expect("a generated metaid is a valid XML identifier");
                species.meta_id().set_some(&meta_id);
                let pairs: Vec<QualifiedResource<'_>> = qualifiers
                    .iter()
                    .zip(&resources)
                    .map(|(annotation, resource)| QualifiedResource {
                        namespace: NS_BQBIOL,
                        qualifier: annotation.qualifier(),
                        resource,
                    })
                    .collect();
                let annotation_element = build_annotation(
                    &document,
                    &format!("#{metaid_text}"),
                    &pairs,
                    &[],
                    &[],
                    None,
                    None,
                );
                species.annotation().set(annotation_element);
            }
        }
        model_element.qual_species().get_or_create().push(species);
    }

    // One transition per variable with an update function, in model order.
    for variable in working.variables() {
        let UpdateFunction::Specified {
            terms,
            default_level,
        } = variable.update_function()
        else {
            continue;
        };
        if variable.max_level().value() == 0 {
            report.push(entry(
                "update-function-dropped",
                Some(variable.identifier().clone()),
                "the variable's maximum level is 0: its level cannot change, so no transition is \
                 written",
            ));
            continue;
        }

        // The terms, default first as the format's own documents write it.
        let terms_list = XmlList::<AbstractTerm>::from(XmlElement::new_qualified(
            document.clone(),
            "listOfFunctionTerms",
            NS_QUAL,
        ));
        terms_list.push(DefaultTerm::new(document.clone(), default_level.value()).upcast());
        for term in terms {
            let node = match condition_to_node(term.condition(), &document) {
                Ok(node) => node,
                Err(error) => {
                    errors.push(error);
                    continue;
                }
            };
            let math = Math::new(document.clone(), node);
            terms_list
                .push(FunctionTerm::new(document.clone(), term.level().value(), math).upcast());
        }
        let transition = Transition::new(document.clone(), terms_list);

        // The identifier, clear of every other identifier of the document.
        let transition_id = fresh_id(&format!("tr_{}", variable.identifier().as_str()), &used);
        used.insert(transition_id.clone());
        transition
            .qual_id()
            .set_some(&SId::try_from(transition_id.as_str()).expect("a valid identifier"));

        // The inputs: the variables the conditions reference, in order of first appearance,
        // then the sources of regulations the conditions do not mention, so that their signs
        // survive.
        let mut written: HashSet<String> = HashSet::new();
        let mut input_names: Vec<VariableName> = Vec::new();
        for term in terms {
            for name in referenced_variables(term.condition()) {
                if written.insert(name.as_str().to_string()) {
                    input_names.push(name);
                }
            }
        }
        for regulation in working.regulations() {
            if regulation.target() == variable.identifier()
                && written.insert(regulation.source().as_str().to_string())
            {
                input_names.push(regulation.source().clone());
            }
        }
        for source in &input_names {
            let species_sid = SId::try_from(source.as_str()).expect("a variable of the model");
            let input = QualInput::new(document.clone(), species_sid, TransitionInputEffect::None);
            if let Some(regulation) = working.regulations().iter().find(|regulation| {
                regulation.source() == source && regulation.target() == variable.identifier()
            }) {
                let sign = match regulation.sign() {
                    Sign::Positive => SbmlSign::Positive,
                    Sign::Negative => SbmlSign::Negative,
                    Sign::Dual => SbmlSign::Dual,
                    Sign::Unknown => SbmlSign::Unknown,
                };
                if sign != SbmlSign::Unknown {
                    input.sign().set_some(&sign);
                }
            }
            transition.inputs().get_or_create().push(input);
        }

        // The output.
        let species_sid = SId::try_from(variable.identifier().as_str()).expect("renamed above");
        transition.outputs().get_or_create().push(QualOutput::new(
            document.clone(),
            species_sid,
            TransitionOutputEffect::AssignmentLevel,
        ));

        model_element.transitions().get_or_create().push(transition);
    }

    // The annotations of the model as a whole: its notes, its RDF qualifiers, its creators and
    // its dates, on the model element. The subject of the RDF is the `metaid` of the model.
    let model_annotations = working.annotations();
    if !model_annotations.is_empty() {
        let notes = model_annotations.notes();
        if !notes.is_empty() {
            match notes_element(&document, notes) {
                Ok(element) => {
                    model_element.notes().set(element);
                }
                Err(error) => errors.push(error),
            }
        }
        let qualifiers = model_annotations.qualifiers();
        let creators = model_annotations.creators();
        let contributors = model_annotations.contributors();
        let created = model_annotations.created();
        let modified = model_annotations.modified();
        let has_rdf = !qualifiers.is_empty()
            || !creators.is_empty()
            || !contributors.is_empty()
            || created.is_some()
            || modified.is_some();
        if has_rdf {
            let mut invalid = None;
            for annotation in qualifiers {
                if !valid_text(annotation.qualifier()) || !valid_text(annotation.resource()) {
                    invalid = Some(
                        "an annotation of the model holds a character that cannot appear in an \
                         XML document",
                    );
                    break;
                }
            }
            for person in creators.iter().chain(contributors.iter()) {
                for part in [
                    person.family(),
                    person.given(),
                    person.organization(),
                    person.email(),
                ] {
                    if part.is_some_and(|part| !valid_text(part)) {
                        invalid = Some(
                            "a creator or a contributor of the model holds a character that \
                             cannot appear in an XML document",
                        );
                        break;
                    }
                }
                if invalid.is_some() {
                    break;
                }
            }
            for date in [created, modified].into_iter().flatten() {
                if !valid_text(date) {
                    invalid = Some(
                        "a date of the model holds a character that cannot appear in an XML \
                         document",
                    );
                    break;
                }
            }
            match invalid {
                Some(message) => errors.push(entry("invalid-text", None, message)),
                None => {
                    metaid += 1;
                    let metaid_text = format!("metaid_{metaid:07}");
                    let meta_id = MetaId::try_from(metaid_text.as_str())
                        .expect("a generated metaid is a valid XML identifier");
                    model_element.meta_id().set_some(&meta_id);
                    let resources: Vec<String> = qualifiers
                        .iter()
                        .map(|annotation| compact_to_resource(annotation.resource()))
                        .collect();
                    let pairs: Vec<QualifiedResource<'_>> = qualifiers
                        .iter()
                        .zip(&resources)
                        .map(|(annotation, resource)| QualifiedResource {
                            namespace: model_qualifier_namespace(annotation.qualifier()),
                            qualifier: annotation.qualifier(),
                            resource,
                        })
                        .collect();
                    let annotation_element = build_annotation(
                        &document,
                        &format!("#{metaid_text}"),
                        &pairs,
                        creators,
                        contributors,
                        created,
                        modified,
                    );
                    model_element.annotation().set(annotation_element);
                }
            }
        }
    }

    // The metadata the transition inputs cannot carry.
    for regulation in working.regulations() {
        let target_has_function =
            working
                .find_variable(regulation.target())
                .is_some_and(|variable| {
                    !variable.update_function().is_unknown() && variable.max_level().value() > 0
                });
        if !target_has_function {
            report.push(entry(
                "regulation-dropped",
                Some(regulation.target().clone()),
                format!(
                    "the regulation `{}` → `{}` has no transition to attach it to: its target \
                     has no update function",
                    regulation.source(),
                    regulation.target()
                ),
            ));
        }
        if regulation.threshold().is_some() {
            report.push(entry(
                "threshold-dropped",
                Some(regulation.target().clone()),
                format!(
                    "the threshold of the regulation `{}` → `{}` is not written as an attribute: \
                     the formula of the transition carries the threshold, as the specification \
                     allows",
                    regulation.source(),
                    regulation.target()
                ),
            ));
        }
        if regulation.essentiality() != Essentiality::Unknown {
            report.push(entry(
                "essentiality-dropped",
                Some(regulation.target().clone()),
                format!(
                    "the essentiality of the regulation `{}` → `{}` has no attribute in the \
                     format",
                    regulation.source(),
                    regulation.target()
                ),
            ));
        }
    }
    for variable in working.variables() {
        if variable.position().is_some() {
            report.push(entry(
                "position-dropped",
                Some(variable.identifier().clone()),
                "the position of the variable has no place in the format",
            ));
        }
    }

    if !errors.is_empty() {
        let error = ConversionError::new(errors).expect("errors are not empty");
        return Err(error);
    }

    Ok(Conversion::new(sbml, ConversionReport::new(report)))
}
