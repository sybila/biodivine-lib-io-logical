//! Conversion between the MaBoSS format and the common [`LogicalModel`].
//!
//! A MaBoSS model is a `.bnd` file — a Boolean network whose nodes carry *rates* — with any
//! number of `.cfg` run-configuration files that give the parameters their values. The crate
//! that reads and writes the format is [`biodivine_lib_io_maboss`]; this module converts
//! between its model and the common one.
//!
//! # What the conversion does
//!
//! [`to_logical`] reads a model into the common model. **The rates define the dynamics, not the
//! `logic` attribute**: the function of every node is the one
//! [`BndModel::derive_functions`](biodivine_lib_io_maboss::BndModel::derive_functions) derives
//! from its rates — `(!x & rate_up > 0) | (x & !(rate_down > 0))` — evaluated with the parameter
//! values of the first configuration file. The loss of the rates is a report entry per node
//! whose dynamics come from them. A `logic` attribute that disagrees with the derived function
//! is a report entry (the rates win); one the comparison could not decide is a report entry
//! too. A node with neither rates nor logic never changes — an input of the reference
//! implementation — and becomes a variable with an unknown update function, the common model's
//! input. A parameter without a value, a rate whose sign is not a number in some state, an
//! alias or a node or a function the derivation cannot resolve are errors that name them; the
//! derivation reports one offender at a time, in the order the file declares them, so the error
//! names the first.
//!
//! The derived function of a node is an expression of the format — arithmetic, comparisons,
//! conditionals and the two built-in functions `log` and `exp` over the nodes — and the common
//! model holds a Boolean condition over levels. The conversion reads the function exactly, in
//! two steps. The first is syntactic: a fragment of the expression — the Boolean operators, the
//! comparisons of Boolean-valued operands, the conditionals with defined branches, and the
//! arithmetic of values `0` and `1` — maps to a condition node by node, and the mapping is
//! exact wherever it applies (every rule is recorded with its evidence in the source of this
//! module). An expression outside the fragment falls to the second step: the function is
//! evaluated in every state of the variables it mentions — the arithmetic of the reference
//! engine, through
//! [`evaluate`](biodivine_lib_io_maboss::evaluate) — and the condition is built from the truth
//! table as a reduced ordered decision tree, which is exact too. A call of `log` or `exp` is an
//! error: the reference implementation interprets those functions, and the common model has no
//! place for an interpreted call (its calls are uninterpreted, and reading one as
//! uninterpreted would change its meaning). A function that mentions more variables than the
//! state-space limit, or whose evaluation would do more work than the limit allows, is an error
//! that names it; no model of the corpus and the reference repository reaches either.
//!
//! The configuration is read for its parameter values; its run settings, its node attributes
//! (the initial states included), its schedules and its initial-state groups have no
//! counterpart in the common model and are report entries. So are the comments and the
//! declarations of the `.bnd` file that are not nodes — a `SINGLE_EXPRESSION` and the
//! `targets , factors` header.
//!
//! [`from_logical`] writes a common model as a MaBoSS model: a `.bnd` file and one `.cfg` file.
//! Every variable becomes a node with
//!
//! ```text
//! logic     = <the Boolean function>
//! rate_up   = @logic ? $u_x : 0
//! rate_down = @logic ? 0 : $d_x
//! ```
//!
//! and the configuration sets every parameter to `1`, so that reading the model back derives
//! the same function: with `$u_x = $d_x = 1`, `rate_up > 0` holds exactly when the logic does
//! and `rate_down > 0` exactly when it does not, and `(!x & rate_up > 0) | (x & !(rate_down >
//! 0))` is the logic itself. An input is written with the identity function, the encoding of
//! `.bnet` and BooleanNet (a MaBoSS node with no rates and no logic would read back as an
//! input, but the identity is the format's own way of saying a variable never changes, and it
//! is what the other Boolean formats write). **The format is Boolean**: a variable, term,
//! default or comparison above level `1` is the error `multi-level-variable`; the
//! multi-valued-to-Boolean encoding is not applied here. A condition that calls an
//! uninterpreted function is the error `call-not-expressible`; a condition that names a
//! variable the model does not define is `unknown-variable`; a variable that is partially
//! specified (nothing defines its function and something regulates it) is
//! `update-function-missing`, because every node of a network has a function.
//!
//! # Names
//!
//! A node of a `.bnd` file is an identifier — it starts with a letter or an underscore and
//! continues with letters, digits and underscores — and the words `node`, `single_expression`,
//! `not`, `and`, `or` and `xor` are keywords in any case, never identifiers. A variable whose
//! name is not such an identifier cannot be declared or referenced, so the conversion refuses
//! it by default (`invalid-name`) and rewrites it injectively under [`Renaming::Allow`],
//! recording the mapping; the generated parameter names `$u_x` and `$d_x` stay identifiers
//! whenever the node name is, and two nodes never produce the same parameter.
//!
//! # What the format can express, and what it cannot
//!
//! MaBoSS holds Boolean variables with stochastic rates. It has no place for a level above `1`
//! (error), for a regulation (report entry), for an initial level, a position, a display name or
//! per-variable annotations (report entries), for the annotations of the model as a whole
//! (report entry), or for a call of an uninterpreted function (error). The initial states of a
//! simulation live in the configuration as `istate` attributes; the conversion reports them
//! rather than writing them, because the common model holds one initial level per variable and
//! a simulation may hold several initial states or groups.
//!
//! # Codes
//!
//! Report entries and errors produced here, in kebab-case:
//!
//! - `missing-parameter` — a rate references a parameter the configuration does not give a
//!   value to (an error; `to_logical`).
//! - `unknown-alias`, `alias-cycle`, `unknown-node` — a rate references an attribute the node
//!   does not define, its attributes reference each other in a cycle, or a node the network does
//!   not declare (errors; `to_logical`).
//! - `unknown-function` — a rate calls a function the user links into the simulation at run
//!   time, whose meaning is not in the file (an error; `to_logical`).
//! - `rate-not-decidable` — a rate evaluates to an infinity or a `NaN` in some state with the
//!   parameter values of the configuration, so its sign is not a number there (an error;
//!   `to_logical`).
//! - `alias-expansion-too-large` — expanding the aliases of a rate produces more expressions
//!   than the limit of the derivation (an error; `to_logical`).
//! - `duplicate-node` — the network declares the same node twice (an error; `to_logical`).
//! - `unresolvable-parameter` — an assignment of the configuration does not denote a number
//!   (an error; `to_logical`).
//! - `derivation-failed` — a problem of the derivation outside the variants above: the error
//!   type of the format crate is non-exhaustive, and a variant a later version adds is reported
//!   under this code, with its message (an error; `to_logical`).
//! - `rate-call-not-expressible` — a derived function calls `log` or `exp`, which the reference
//!   implementation interprets; the common model holds only uninterpreted calls, and reading an
//!   interpreted one as uninterpreted would change its meaning (an error; `to_logical`).
//! - `function-state-space-too-large` — a derived function mentions more variables than the
//!   state-enumeration reading allows (an error; `to_logical`).
//! - `function-evaluation-too-large` — evaluating a derived function state by state would do
//!   more work than the limit allows (an error; `to_logical`).
//! - `expression-evaluation-failed` — the evaluation of a derived function stopped on a leaf it
//!   could not read; the derivation resolved every parameter and alias, so this is a tree the
//!   conversion was not given (an error; `to_logical`).
//! - `rates-dropped` — the dynamics of a node come from its rates; the common model holds the
//!   derived function and the rates are not carried (a report entry; `to_logical`).
//! - `logic-disagrees` — the `logic` attribute of a node gives a different function from the one
//!   its rates derive; the rates win (a report entry; `to_logical`).
//! - `logic-comparison-undecided` — the comparison of the `logic` attribute with the derived
//!   function was not run: the state space exceeds the limit of the derivation, or the attribute
//!   cannot be evaluated with the parameter values (a report entry; `to_logical`).
//! - `element-not-expressible` — a `SINGLE_EXPRESSION` declaration or the `targets , factors`
//!   header of the `.bnd` file: the common model has no place for them (a report entry;
//!   `to_logical`).
//! - `config-content-dropped` — a run setting, a node attribute, a schedule, an initial-state
//!   group or a further configuration file of the model: the common model has no place for them
//!   (a report entry; `to_logical`).
//! - `operator-expanded` — the operator `^` of a rate, expanded into the Boolean structure it
//!   means (a report entry; `to_logical`).
//! - `multi-level-variable` *(error; `from_logical`)* — a variable, term, default or comparison
//!   level above `1`, which the Boolean format cannot express.
//! - `invalid-name` *(error; `from_logical`)* — a variable name that is not a MaBoSS
//!   identifier, refused because renaming is off.
//! - `unknown-variable` *(error; `from_logical`)* — a condition names a variable the model does
//!   not define.
//! - `update-function-missing` *(error; `from_logical`)* — a variable that is partially
//!   specified: every node of a network has a function.
//! - `call-not-expressible` *(error; `from_logical`)* — a call of an uninterpreted function,
//!   which the format has no syntax for.
//! - `regulation-not-expressible`, `initial-level-dropped`, `position-dropped`,
//!   `display-name-dropped`, `variable-annotations-dropped`, `model-annotations-dropped`,
//!   `renamed` — the same codes the other converters use, for the same content (report
//!   entries; `from_logical`).
//!
//! # Example
//!
//! A model converts to MaBoSS and back, and the functions survive:
//!
//! ```
//! use biodivine_lib_io_logical::{
//!     ComparisonOperator, Condition, ConversionOptions, Level, LogicalModel, Term,
//!     UpdateFunction, Variable, VariableName, maboss,
//! };
//!
//! let a = VariableName::new("a").unwrap();
//! let b = VariableName::new("b").unwrap();
//! let mut model = LogicalModel::new();
//! model.add_variable(Variable::new(a.clone())).unwrap();
//! model.add_variable(Variable::new(b.clone())).unwrap();
//! model
//!     .set_update_function(
//!         &b,
//!         UpdateFunction::Specified {
//!             terms: vec![Term::new(
//!                 Level::new(1),
//!                 Condition::comparison(a.clone(), ComparisonOperator::GreaterOrEqual, Level::new(1)),
//!             )],
//!             default_level: Level::new(0),
//!         },
//!     )
//!     .unwrap();
//!
//! let maboss_model = maboss::from_logical(&model, &ConversionOptions::default())
//!     .expect("the model expresses in MaBoSS")
//!     .into_value();
//! // The written parts read back as a model.
//! let reread = biodivine_lib_io_maboss::MaBoSSModel::read_parts(maboss_model.write_parts())
//!     .expect("the written parts read")
//!     .into_value();
//! let back = maboss::to_logical(&reread)
//!     .expect("the written model converts")
//!     .into_value();
//!
//! // The function of `b` survived the round trip: it selects the same level as the model it
//! // was written from in every state. (The written function is exact but not minimal — the
//! // rates wrap it in `(!b & …) | (b & …)` — so the comparison is over the states, not over
//! // the shape of the condition.)
//! let written = model.find_variable(&b).unwrap().update_function();
//! let round = back.find_variable(&b).unwrap().update_function();
//! for av in [0, 1] {
//!     for bv in [0, 1] {
//!         let state = [
//!             (a.to_string(), av),
//!             (b.to_string(), bv),
//!         ];
//!         assert_eq!(
//!             selects(written, &state),
//!             selects(round, &state),
//!             "the state {state:?} selects another level"
//!         );
//!     }
//! }
//!
//! /// The level a function selects in a state: the first term whose condition holds, the
//! /// default when none does.
//! fn selects(function: &UpdateFunction, state: &[(String, u32)]) -> u32 {
//!     let UpdateFunction::Specified {
//!         terms,
//!         default_level,
//!     } = function
//!     else {
//!         panic!("the functions are specified");
//!     };
//!     for term in terms {
//!         if holds(term.condition(), state) {
//!             return term.level().value();
//!         }
//!     }
//!     default_level.value()
//! }
//!
//! /// Whether a condition holds in a state.
//! fn holds(condition: &Condition, state: &[(String, u32)]) -> bool {
//!     let level = |name: &VariableName| {
//!         state
//!             .iter()
//!             .find(|(variable, _)| variable == name.as_str())
//!             .map(|(_, level)| *level)
//!             .expect("the condition names a variable of the model")
//!     };
//!     match condition {
//!         Condition::True => true,
//!         Condition::False => false,
//!         Condition::Comparison {
//!             variable,
//!             operator,
//!             level: bound,
//!         } => {
//!             let value = i64::from(level(variable));
//!             let bound = i64::from(bound.value());
//!             match operator {
//!                 ComparisonOperator::Less => value < bound,
//!                 ComparisonOperator::LessOrEqual => value <= bound,
//!                 ComparisonOperator::Equal => value == bound,
//!                 ComparisonOperator::GreaterOrEqual => value >= bound,
//!                 ComparisonOperator::Greater => value > bound,
//!             }
//!         }
//!         Condition::And(children) => children.iter().all(|child| holds(child, state)),
//!         Condition::Or(children) => children.iter().any(|child| holds(child, state)),
//!         Condition::Not(inner) => !holds(inner, state),
//!         Condition::Call { .. } => panic!("the model has no calls"),
//!     }
//! }
//! ```

use std::collections::HashMap;

use biodivine_lib_io_core::{Expression, Span};
use biodivine_lib_io_maboss::{
    Attribute, BndModel, ConfigPart, DerivationError, DerivationOptions, DynamicsSource, Element,
    LogicComparison, MaBoSSModel, NodeDecl, ParameterAssignment, ParameterValues, RunConfigElement,
    RunConfigModel,
};

use crate::condition::{ComparisonOperator, Condition};
use crate::conversion::{Conversion, ConversionOptions, ConversionReport, Renaming, ReportEntry};
use crate::error::ConversionError;
use crate::logical_model::LogicalModel;
use crate::name::{Level, VariableName};
use crate::update::{Term, UpdateFunction};
use crate::variable::Variable;

/// The number of variables a derived function may mention for the state-enumeration reading:
/// `2^20` states, the same limit the derivation uses for its zero tests. Beyond it the reading
/// is the error `function-state-space-too-large`.
const STATE_LIMIT: usize = 20;

/// The number of expression-node evaluations the state-enumeration reading may do: the states
/// times the nodes of the function. The limit keeps the work proportional to a model rather
/// than to the product of a large state space and a large expression; no model of the corpus
/// and the reference repository comes near it.
const EVALUATION_WORK_LIMIT: u64 = 1 << 27;

fn entry(code: &str, variable: Option<VariableName>, message: impl Into<String>) -> ReportEntry {
    ReportEntry::new(code, variable, message)
}

// -------------------------------------------------------------------------------------------------
// to_logical
// -------------------------------------------------------------------------------------------------

/// Reads a MaBoSS model into the common model.
///
/// The rates define the dynamics; everything the conversion follows and reports is in the
/// [module documentation](self).
pub fn to_logical(model: &MaBoSSModel) -> Result<Conversion<LogicalModel>, ConversionError> {
    let mut report: Vec<ReportEntry> = Vec::new();
    let mut errors: Vec<ReportEntry> = Vec::new();

    // The configuration: the first `.cfg` file gives the parameter values the rates are read
    // with; a model without one is read with no parameters at all, and a rate that references
    // one is the error that names it.
    let values = match model.configs().first() {
        Some(part) => match ParameterValues::from_config(part.config()) {
            Ok(values) => values,
            Err(error) => {
                errors.push(entry(derivation_code(&error), None, error.to_string()));
                return Err(fail(errors));
            }
        },
        None => ParameterValues::new(),
    };
    for part in model.configs().iter().skip(1) {
        report.push(entry(
            "config-content-dropped",
            None,
            format!(
                "the model holds the configuration `{}` beside the one the conversion reads; \
                 the converted model does not carry it",
                part.name()
            ),
        ));
    }

    // The derivation of the functions from the rates. The derivation reports one offender at a
    // time, in the order the file declares them; the error names it.
    let derivation = match model
        .network()
        .derive_functions(&values, &DerivationOptions::new())
    {
        Ok(derivation) => derivation,
        Err(error) => {
            errors.push(entry(derivation_code(&error), None, error.to_string()));
            return Err(fail(errors));
        }
    };

    // The variables, in the order the file declares the nodes.
    let mut logical = LogicalModel::new();
    for node in derivation.nodes() {
        let Ok(name) = VariableName::new(node.name()) else {
            errors.push(entry(
                "invalid-name",
                None,
                format!("the node `{}` has an empty name", node.name()),
            ));
            continue;
        };
        let mut variable = Variable::new(name.clone());
        match node.source() {
            DynamicsSource::Rates => report.push(entry(
                "rates-dropped",
                Some(name.clone()),
                format!(
                    "the dynamics of the node `{}` come from its rates; the common model holds \
                     the function the rates derive and the rates are not carried",
                    node.name()
                ),
            )),
            // The dynamics are the `logic` attribute, which the function carries; nothing is
            // lost.
            DynamicsSource::Logic => {}
            // The node never changes: an input of the reference implementation, and the common
            // model's input is the unknown function.
            DynamicsSource::Neither => {}
            // The enum is non-exhaustive; the variants above are the ones the format has.
            _ => {}
        }
        match node.logic_comparison() {
            LogicComparison::Disagrees => report.push(entry(
                "logic-disagrees",
                Some(name.clone()),
                format!(
                    "the `logic` attribute of the node `{}` gives a different function from the \
                     one its rates derive; the rates define the dynamics, and the converted \
                     function is the one the rates derive",
                    node.name()
                ),
            )),
            LogicComparison::NotDecided => report.push(entry(
                "logic-comparison-undecided",
                Some(name.clone()),
                format!(
                    "the `logic` attribute of the node `{}` was not compared with the derived \
                     function: the state space of the network exceeds the limit of the \
                     derivation, or the attribute cannot be evaluated with the parameter values",
                    node.name()
                ),
            )),
            LogicComparison::Absent | LogicComparison::Agrees => {}
            // The enum is non-exhaustive; the variants above are the ones the format has.
            _ => {}
        }
        if node.source() != DynamicsSource::Neither {
            let mut function_errors: Vec<ReportEntry> = Vec::new();
            let mut rewrites: Vec<ReportEntry> = Vec::new();
            match function_to_condition(
                node.name(),
                node.function(),
                &mut function_errors,
                &mut rewrites,
            ) {
                Ok(condition) => {
                    let update = UpdateFunction::Specified {
                        terms: vec![Term::new(Level::new(1), condition)],
                        default_level: Level::new(0),
                    };
                    if let Err(error) = variable.set_update_function(update) {
                        errors.push(entry(
                            "invalid-name",
                            Some(name.clone()),
                            format!("the function of the node `{}`: {error}", node.name()),
                        ));
                        continue;
                    }
                    report.extend(rewrites);
                }
                Err(()) => {
                    errors.extend(function_errors);
                    continue;
                }
            }
        }
        if let Err(error) = logical.add_variable(variable) {
            errors.push(entry(
                "duplicate-node",
                Some(name.clone()),
                format!("the node `{}`: {error}", node.name()),
            ));
        }
    }

    // The declarations of the `.bnd` file that are not nodes, and the content of the
    // configuration the common model has no place for.
    for element in model.network().elements() {
        match element {
            Element::Comment(comment) => report.push(entry(
                "comments-dropped",
                None,
                format!(
                    "the comment `{}` of the network is not part of the common model",
                    comment.text()
                ),
            )),
            Element::SingleExpression(_) => report.push(entry(
                "element-not-expressible",
                None,
                "the network holds a `SINGLE_EXPRESSION` declaration; the common model has no \
                 place for an expression that is not the function of a node",
            )),
            Element::TargetsFactorsHeader => report.push(entry(
                "element-not-expressible",
                None,
                "the network holds the `targets , factors` header of the old `.bnet` shape; the \
                 common model has no place for it",
            )),
            Element::Node(_) | Element::Shorthand(_) => {}
        }
    }
    if let Some(part) = model.configs().first() {
        for element in part.config().elements() {
            match element {
                RunConfigElement::Parameter(_) => {
                    // The parameter values are the context the rates are read with; the
                    // function the conversion carries is the one they give.
                }
                RunConfigElement::Setting(setting) => report.push(entry(
                    "config-content-dropped",
                    None,
                    format!(
                        "the configuration sets the run setting `{}`, which the common model has \
                         no place for",
                        setting.key()
                    ),
                )),
                RunConfigElement::NodeAttribute(attribute) => report.push(entry(
                    "config-content-dropped",
                    VariableName::new(attribute.node().to_owned()).ok(),
                    format!(
                        "the configuration gives the node `{}` the attribute `{}`, which the \
                         common model has no place for",
                        attribute.node(),
                        attribute.attribute()
                    ),
                )),
                RunConfigElement::NodeSchedule(schedule) => report.push(entry(
                    "config-content-dropped",
                    None,
                    format!(
                        "the configuration holds a schedule for the attribute `{}` of the node \
                         `{}`, which the common model has no place for",
                        schedule.attribute(),
                        schedule.node()
                    ),
                )),
                RunConfigElement::IStateGroup(group) => report.push(entry(
                    "config-content-dropped",
                    None,
                    format!(
                        "the configuration holds the initial-state group [{}] of the attribute \
                         `{}`; the common model holds one initial level per variable and a \
                         simulation may hold several states or groups",
                        group.nodes().join(", "),
                        group.attribute()
                    ),
                )),
                RunConfigElement::Empty => {}
                RunConfigElement::Comment(comment) => report.push(entry(
                    "comments-dropped",
                    None,
                    format!(
                        "the comment `{}` of the configuration is not part of the common model",
                        comment.text()
                    ),
                )),
            }
        }
    }

    if !errors.is_empty() {
        return Err(fail(errors));
    }
    Ok(Conversion::new(logical, ConversionReport::new(report)))
}

/// The error of a failed conversion: the entries, never empty.
fn fail(errors: Vec<ReportEntry>) -> ConversionError {
    ConversionError::new(errors).expect("the errors are not empty")
}

/// The kebab-case code of a derivation problem. Every variant names its offender in its message.
fn derivation_code(error: &DerivationError) -> &'static str {
    match error {
        DerivationError::MissingParameter { .. } => "missing-parameter",
        DerivationError::UnknownAlias { .. } => "unknown-alias",
        DerivationError::AliasCycle { .. } => "alias-cycle",
        DerivationError::UnknownFunction { .. } => "unknown-function",
        DerivationError::UnknownNode { .. } => "unknown-node",
        DerivationError::RateNotDecidable { .. } => "rate-not-decidable",
        DerivationError::AliasExpansionTooLarge { .. } => "alias-expansion-too-large",
        DerivationError::DuplicateNode { .. } => "duplicate-node",
        DerivationError::UnresolvableParameter { .. } => "unresolvable-parameter",
        _ => "derivation-failed",
    }
}

// -------------------------------------------------------------------------------------------------
// The function of a node: from the expression of the format to the condition of the common model
// -------------------------------------------------------------------------------------------------

/// The Boolean function of one node, as the condition of the common model.
///
/// The function is the derived expression: every parameter and alias resolved, the nodes as its
/// only leaves besides the numbers and the two built-in calls. The reading is exact and has two
/// steps: the syntactic fragment first (any size), the state enumeration as the fallback (the
/// variables the function mentions at most). Every problem is pushed to `errors`, every rewrite
/// that keeps the meaning to `rewrites`; the `Err` says only that the function could not be
/// read.
fn function_to_condition(
    node: &str,
    function: &Expression,
    errors: &mut Vec<ReportEntry>,
    rewrites: &mut Vec<ReportEntry>,
) -> Result<Condition, ()> {
    // The built-in calls: the reference implementation interprets `log` and `exp`, and the
    // common model holds only uninterpreted calls. An error that names the rate and the node.
    let calls = collect_calls(function);
    if !calls.is_empty() {
        let attribute = rate_attribute_of(function);
        let name = VariableName::new(node).ok();
        for call in &calls {
            errors.push(entry(
                "rate-call-not-expressible",
                name.clone(),
                format!(
                    "the {attribute} of the node `{node}` calls the function `{call}`, which \
                     the reference implementation interprets; the common model holds only \
                     uninterpreted calls, and reading an interpreted one as uninterpreted would \
                     change its meaning"
                ),
            ));
        }
        return Err(());
    }

    // The syntactic reading first: it holds for every size, and the exported shape of this
    // module is inside it.
    if let Some((condition, mapped_rewrites)) = syntactic_condition(function) {
        rewrites.extend(mapped_rewrites);
        return Ok(condition);
    }

    // The state enumeration: the function evaluated in every state of the variables it mentions,
    // the condition built from the truth table. Exact, and bounded by the limits above.
    evaluate_condition(node, function, errors)
}

/// The attribute of the node whose rate holds a call of the derived function, read from the
/// shape the derivation builds: `(!x & rate_up > 0) | (x & !(rate_down > 0))`. A tree of
/// another shape is reported as holding the calls in `rates`.
fn rate_attribute_of(function: &Expression) -> &'static str {
    let Expression::Infix {
        left,
        operator,
        right,
        ..
    } = function
    else {
        return "rates";
    };
    if operator != "|" {
        return "rates";
    }
    let left_has_call = !collect_calls(left).is_empty();
    let right_has_call = !collect_calls(right).is_empty();
    match (left_has_call, right_has_call) {
        (true, false) => "rate_up",
        (false, true) => "rate_down",
        _ => "rates",
    }
}

/// Every call of an expression, deduplicated, in the order a walk meets them.
fn collect_calls(expression: &Expression) -> Vec<&str> {
    // An explicit stack: the tree can be a chain of a hundred thousand operators.
    let mut out: Vec<&str> = Vec::new();
    let mut stack = vec![expression];
    while let Some(node) = stack.pop() {
        match node {
            Expression::Call {
                name, arguments, ..
            } => {
                if !out.iter().any(|seen: &&str| *seen == name) {
                    out.push(name);
                }
                stack.extend(arguments.iter());
            }
            Expression::Prefix { operand, .. } => stack.push(operand),
            Expression::Infix { left, right, .. } => {
                stack.push(left);
                stack.push(right);
            }
            Expression::Conditional {
                condition,
                on_true,
                on_false,
            } => {
                stack.push(condition);
                stack.push(on_true);
                stack.push(on_false);
            }
            Expression::Identifier { .. } | Expression::Literal { .. } => {}
        }
    }
    out
}

// -------------------------------------------------------------------------------------------------
// The syntactic reading
// -------------------------------------------------------------------------------------------------

/// One node of the syntactic reading: whether the expression is Boolean-valued (it evaluates to
/// `0` or `1` in every state — the property the arithmetic and comparison rules need), the
/// number it reads as when it is a literal, and the condition under which it is not the number
/// `0`, when the fragment gives one.
#[derive(Clone)]
struct Mapped {
    /// Whether the expression evaluates to `0` or `1` in every state.
    boolean_valued: bool,
    /// The number the expression reads as, when it is a literal.
    literal: Option<f64>,
    /// The condition under which the expression is not the number `0` — exact wherever the
    /// fragment gives one — or [`None`] when the expression is outside the fragment.
    condition: Option<Condition>,
}

impl Mapped {
    fn unmapped() -> Mapped {
        Mapped {
            boolean_valued: false,
            literal: None,
            condition: None,
        }
    }
}

/// The syntactic reading of a derived function: the condition of the common model and the
/// rewrites the reading made (the expansion of `^`), or [`None`] when the function is outside
/// the fragment (the caller falls to the state enumeration).
///
/// Every rule is exact — the condition holds in exactly the states in which the expression is
/// not the number `0`, under the arithmetic of the reference engine — and the rules that
/// involve arithmetic require their operands to be Boolean-valued, so that the machine
/// arithmetic on the values `0` and `1` is the Boolean arithmetic the condition states. The
/// walk is a loop over an explicit stack, so a chain of a hundred thousand operators is as safe
/// as a short one.
fn syntactic_condition(function: &Expression) -> Option<(Condition, Vec<ReportEntry>)> {
    enum Task<'a> {
        Visit(&'a Expression),
        Prefix(&'a str),
        Infix(&'a str),
        Conditional,
    }
    let mut stack: Vec<Task<'_>> = vec![Task::Visit(function)];
    let mut built: Vec<Mapped> = Vec::new();
    let mut rewrites: Vec<ReportEntry> = Vec::new();

    while let Some(task) = stack.pop() {
        match task {
            Task::Visit(expression) => match expression {
                Expression::Identifier { name, .. } => {
                    // A node of the network: its value is its level, `0` or `1`. A name with a
                    // `$` or an `@` is a parameter or an alias the derivation resolved; one it
                    // left is outside the fragment.
                    if name.starts_with('$') || name.starts_with('@') {
                        built.push(Mapped::unmapped());
                    } else {
                        let condition = Condition::comparison(
                            VariableName::new(name).ok()?,
                            ComparisonOperator::GreaterOrEqual,
                            Level::new(1),
                        );
                        built.push(Mapped {
                            boolean_valued: true,
                            literal: None,
                            condition: Some(condition),
                        });
                    }
                }
                Expression::Literal { text, .. } => {
                    let value = literal_value(text)?;
                    built.push(Mapped {
                        boolean_valued: value == 0.0 || value == 1.0,
                        literal: Some(value),
                        condition: Some(if value == 0.0 {
                            Condition::False
                        } else {
                            Condition::True
                        }),
                    });
                }
                Expression::Prefix { operator, operand } => {
                    stack.push(Task::Prefix(operator));
                    stack.push(Task::Visit(operand));
                }
                Expression::Infix {
                    left,
                    operator,
                    right,
                } => {
                    stack.push(Task::Infix(operator));
                    stack.push(Task::Visit(right));
                    stack.push(Task::Visit(left));
                }
                Expression::Conditional {
                    condition,
                    on_true,
                    on_false,
                } => {
                    stack.push(Task::Conditional);
                    stack.push(Task::Visit(on_false));
                    stack.push(Task::Visit(on_true));
                    stack.push(Task::Visit(condition));
                }
                Expression::Call { .. } => {
                    // The calls were collected before the walk; one here is outside the
                    // fragment.
                    built.push(Mapped::unmapped());
                }
            },
            Task::Prefix(operator) => {
                let operand = built.pop()?;
                let mapped = match operator {
                    // `!e` is the number `1` exactly when `e` is the number `0`.
                    "!" => Mapped {
                        boolean_valued: true,
                        literal: None,
                        condition: operand.condition.map(not),
                    },
                    // `-e` and `+e` are the number `0` exactly when `e` is: the sign and the
                    // unary plus change no zero. The negation of a Boolean value is not
                    // Boolean (`-1`), so only the unary plus keeps it.
                    "-" => Mapped {
                        boolean_valued: false,
                        literal: None,
                        condition: operand.condition,
                    },
                    "+" => Mapped {
                        boolean_valued: operand.boolean_valued,
                        literal: operand.literal,
                        condition: operand.condition,
                    },
                    _ => return None,
                };
                built.push(mapped);
            }
            Task::Infix(operator) => {
                let right = built.pop()?;
                let left = built.pop()?;
                let mapped = match operator {
                    // The Boolean operators cast their operands with the C `(bool)`: anything
                    // but the number `0` holds. The condition of the result is the Boolean
                    // structure of the two conditions, exact for every operand.
                    "&" => Mapped {
                        boolean_valued: true,
                        literal: None,
                        condition: Some(and2(left.condition?, right.condition?)),
                    },
                    "|" => Mapped {
                        boolean_valued: true,
                        literal: None,
                        condition: Some(or2(left.condition?, right.condition?)),
                    },
                    "^" => {
                        rewrites.push(entry(
                            "operator-expanded",
                            None,
                            "the operator `^` of a rate is expanded into the Boolean structure \
                             it means",
                        ));
                        Mapped {
                            boolean_valued: true,
                            literal: None,
                            condition: Some(xor2(left.condition?, right.condition?)),
                        }
                    }
                    // The arithmetic of the values `0` and `1` is the Boolean arithmetic: a
                    // product is non-zero exactly when both factors are, a sum exactly when one
                    // is, a difference exactly when the two differ. With operands outside
                    // `0..=1` the machine arithmetic could differ (an overflow, an underflow, a
                    // sign), so the rule requires the operands to be Boolean-valued. A sum and a
                    // difference are not Boolean (`2` and `-1` are numbers outside `0..=1`),
                    // even of Boolean operands.
                    "*" if left.boolean_valued && right.boolean_valued => Mapped {
                        boolean_valued: true,
                        literal: None,
                        condition: Some(and2(left.condition?, right.condition?)),
                    },
                    "+" if left.boolean_valued && right.boolean_valued => Mapped {
                        boolean_valued: false,
                        literal: None,
                        condition: Some(or2(left.condition?, right.condition?)),
                    },
                    "-" if left.boolean_valued && right.boolean_valued => Mapped {
                        boolean_valued: false,
                        literal: None,
                        condition: Some(xor2(left.condition?, right.condition?)),
                    },
                    // `e / L` with `L` a Boolean-valued number other than `0`: the quotient is
                    // non-zero exactly when `e` is. With `L` in `0..=1` the quotient of a
                    // Boolean-valued `e` never underflows to `0` (the largest numerator is
                    // `1`), so the rule is exact on the machine arithmetic too.
                    "/" if right.boolean_valued
                        && right.literal.is_some_and(|value| value != 0.0)
                        && left.boolean_valued =>
                    {
                        Mapped {
                            boolean_valued: false,
                            literal: None,
                            condition: left.condition,
                        }
                    }
                    // A comparison of Boolean-valued operands: the values are `0` and `1`, and
                    // every comparison of two of them is a Boolean structure of their two
                    // states. The result is `0` or `1`, so it is Boolean-valued.
                    ">" | ">=" | "<" | "<=" | "==" | "!="
                        if left.boolean_valued && right.boolean_valued =>
                    {
                        Mapped {
                            boolean_valued: true,
                            literal: None,
                            condition: Some(comparison_structure(
                                operator,
                                left.condition?,
                                right.condition?,
                            )),
                        }
                    }
                    _ => return None,
                };
                built.push(mapped);
            }
            Task::Conditional => {
                let on_false = built.pop()?;
                let on_true = built.pop()?;
                let condition = built.pop()?;
                // The conditional selects a branch; its value is the selected branch's, and its
                // non-zero-ness is the branch the condition selects being non-zero. The result
                // is Boolean-valued exactly when both branches are.
                let condition = condition.condition?;
                let selected = or2(
                    and2(condition.clone(), on_true.condition?),
                    and2(not(condition), on_false.condition?),
                );
                built.push(Mapped {
                    boolean_valued: on_true.boolean_valued && on_false.boolean_valued,
                    literal: None,
                    condition: Some(selected),
                });
            }
        }
    }

    let mapped = built.pop()?;
    Some((mapped.condition?, rewrites))
}

/// The number a literal of the format denotes, read the way the reference engine reads it —
/// through the format crate's own evaluation, so that the two can never disagree.
fn literal_value(text: &str) -> Option<f64> {
    let expression = Expression::literal(text, Span::new(0, text.len()));
    biodivine_lib_io_maboss::evaluate(&expression, &|_| None).ok()
}

/// `a & b`, simplified.
fn and2(left: Condition, right: Condition) -> Condition {
    let mut parts = Vec::with_capacity(2);
    for condition in [left, right] {
        match condition {
            Condition::False => return Condition::False,
            Condition::True => {}
            other => parts.push(other),
        }
    }
    match parts.len() {
        0 => Condition::True,
        1 => parts.pop().expect("one part"),
        _ => Condition::And(parts),
    }
}

/// `a | b`, simplified.
fn or2(left: Condition, right: Condition) -> Condition {
    let mut parts = Vec::with_capacity(2);
    let mut true_found = false;
    for condition in [left, right] {
        match condition {
            Condition::True => true_found = true,
            Condition::False => {}
            other => parts.push(other),
        }
    }
    if true_found {
        return Condition::True;
    }
    match parts.len() {
        0 => Condition::False,
        1 => parts.pop().expect("one part"),
        _ => Condition::Or(parts),
    }
}

/// `!a`, simplified: `!!y` is `y` whatever `y` is, `!True` and `!False` are the other
/// constant, and every other condition is negated. The simplification takes the payload of a
/// `Not` apart with a replacement, the way the `Drop` implementation of the condition detaches
/// its children: a condition holds its own subtree, and moving a piece of it out is not
/// allowed.
fn not(condition: Condition) -> Condition {
    if matches!(condition, Condition::Not(_)) {
        let mut condition = condition;
        // The guard above says the variant is there; the replacement takes the payload out.
        if let Condition::Not(inner) = &mut condition {
            return std::mem::replace(inner.as_mut(), Condition::True);
        }
        unreachable!("the guard matched the variant");
    }
    match condition {
        Condition::True => Condition::False,
        Condition::False => Condition::True,
        Condition::Not(_) => unreachable!("the guard took the variant apart"),
        other => Condition::Not(Box::new(other)),
    }
}

/// `a ^ b`, the Boolean structure it means.
fn xor2(left: Condition, right: Condition) -> Condition {
    or2(
        and2(left.clone(), not(right.clone())),
        and2(not(left), right),
    )
}

/// The Boolean structure of a comparison of two Boolean-valued operands: `a` holds exactly when
/// its value is `1`, `b` exactly when its value is `1`.
fn comparison_structure(operator: &str, a: Condition, b: Condition) -> Condition {
    let not_a = not(a.clone());
    let not_b = not(b.clone());
    match operator {
        ">" => and2(a, not_b),
        ">=" => or2(b, not_a),
        "<" => and2(not_a, b),
        "<=" => or2(a, not_b),
        "==" => or2(and2(a, b), and2(not_a, not_b)),
        _ => or2(and2(a, not_b), and2(not_a, b)),
    }
}

// -------------------------------------------------------------------------------------------------
// The state-enumeration reading
// -------------------------------------------------------------------------------------------------

/// The state-enumeration reading: the function evaluated in every state of the variables it
/// mentions, the condition built from the truth table.
///
/// The evaluation is the arithmetic of the reference engine (the format crate's own), so the
/// condition agrees with the function in every state — including the states in which a rate is
/// an infinity or a `NaN`, whose comparisons the engine gives the way the C cast gives them.
fn evaluate_condition(
    node: &str,
    function: &Expression,
    errors: &mut Vec<ReportEntry>,
) -> Result<Condition, ()> {
    // The variables the function mentions, in the order the walk meets them.
    let mut mentioned: Vec<String> = Vec::new();
    collect_identifiers(function, &mut mentioned);
    if mentioned.len() > STATE_LIMIT {
        errors.push(entry(
            "function-state-space-too-large",
            VariableName::new(node).ok(),
            format!(
                "the function of the node `{node}` mentions {} variables; the \
                 state-enumeration reading holds at most {STATE_LIMIT}",
                mentioned.len()
            ),
        ));
        return Err(());
    }
    let states = 1u64 << mentioned.len();
    let nodes = count_nodes(function);
    if states.saturating_mul(nodes.max(1)) > EVALUATION_WORK_LIMIT {
        errors.push(entry(
            "function-evaluation-too-large",
            VariableName::new(node).ok(),
            format!(
                "the function of the node `{node}` has {nodes} operators over {} variables; the \
                 state-enumeration reading holds at most {EVALUATION_WORK_LIMIT} evaluations",
                mentioned.len()
            ),
        ));
        return Err(());
    }

    // The truth table: bit `i` of the state index is the value of `mentioned[i]`.
    let mut table: Vec<bool> = Vec::with_capacity(usize::try_from(states).expect("the states fit"));
    for index in 0..states {
        let value = match biodivine_lib_io_maboss::evaluate(function, &|name| {
            mentioned
                .iter()
                .position(|mentioned| mentioned == name)
                .map(|position| {
                    if (index >> position) & 1 == 1 {
                        1.0
                    } else {
                        0.0
                    }
                })
        }) {
            Ok(value) => value,
            Err(issue) => {
                errors.push(entry(
                    "expression-evaluation-failed",
                    VariableName::new(node).ok(),
                    format!(
                        "the function of the node `{node}` cannot be evaluated: the derivation \
                         resolved every leaf it holds, and the evaluation stopped at {issue:?}"
                    ),
                ));
                return Err(());
            }
        };
        table.push(value != 0.0);
    }

    Ok(decision_tree_condition(&mentioned, &table))
}

/// Every identifier of an expression, deduplicated, in the order a walk meets them.
fn collect_identifiers(expression: &Expression, out: &mut Vec<String>) {
    let mut stack = vec![expression];
    while let Some(node) = stack.pop() {
        match node {
            Expression::Identifier { name, .. } => {
                if !out.iter().any(|seen| seen == name) {
                    out.push(name.clone());
                }
            }
            Expression::Prefix { operand, .. } => stack.push(operand),
            Expression::Infix { left, right, .. } => {
                stack.push(left);
                stack.push(right);
            }
            Expression::Conditional {
                condition,
                on_true,
                on_false,
            } => {
                stack.push(condition);
                stack.push(on_true);
                stack.push(on_false);
            }
            Expression::Call { arguments, .. } => stack.extend(arguments.iter()),
            Expression::Literal { .. } => {}
        }
    }
}

/// The number of nodes of an expression.
fn count_nodes(expression: &Expression) -> u64 {
    let mut stack = vec![expression];
    let mut count = 0u64;
    while let Some(node) = stack.pop() {
        count += 1;
        match node {
            Expression::Prefix { operand, .. } => stack.push(operand),
            Expression::Infix { left, right, .. } => {
                stack.push(left);
                stack.push(right);
            }
            Expression::Conditional {
                condition,
                on_true,
                on_false,
            } => {
                stack.push(condition);
                stack.push(on_true);
                stack.push(on_false);
            }
            Expression::Call { arguments, .. } => stack.extend(arguments.iter()),
            Expression::Identifier { .. } | Expression::Literal { .. } => {}
        }
    }
    count
}

/// One node of the decision tree: the two terminals, or a variable with its two cofactors.
enum Tree {
    False,
    True,
    /// The variable at this index of `names`, with the cofactor for its value `0` and the one
    /// for its value `1`.
    Node(usize, usize, usize),
}

/// The condition of a truth table, as a reduced ordered decision tree over the variables in
/// `names` (the state index of the table holds variable `i` at bit `i`).
///
/// The tree is built by Shannon expansion on the highest variable first — the two cofactors of
/// a variable are contiguous halves of the table — with hash-consing, so that shared subtrees
/// are built once; the condition it gives is exact in every state and its size is the size of
/// the reduced tree, which is small for every function the corpus and the reference repository
/// hold. The recursion is one level per variable (at most [`STATE_LIMIT`] deep).
fn decision_tree_condition(names: &[String], table: &[bool]) -> Condition {
    let mut trees: Vec<Tree> = vec![Tree::False, Tree::True];
    let mut unique: HashMap<(usize, usize, usize), usize> = HashMap::new();
    let root = build_tree(table, names.len(), 0, table.len(), &mut trees, &mut unique);
    let mut memo: HashMap<usize, Condition> = HashMap::new();
    emit_tree(names, root, &trees, &mut memo)
}

/// Builds the tree of the table range `[lo, hi)` over the variables `0..count`, returning its
/// index in `trees`. The recursion is over the variable index, from the highest down; a range
/// whose values are all equal is a terminal, and a node whose two cofactors are the same tree
/// is that tree.
fn build_tree(
    table: &[bool],
    count: usize,
    lo: usize,
    hi: usize,
    trees: &mut Vec<Tree>,
    unique: &mut HashMap<(usize, usize, usize), usize>,
) -> usize {
    let first = table[lo];
    if table[lo..hi].iter().all(|value| *value == first) {
        return usize::from(first);
    }
    let variable = count - 1;
    let mid = lo + (hi - lo) / 2;
    let low = build_tree(table, variable, lo, mid, trees, unique);
    let high = build_tree(table, variable, mid, hi, trees, unique);
    if low == high {
        return low;
    }
    if let Some(index) = unique.get(&(variable, low, high)) {
        return *index;
    }
    let index = trees.len();
    trees.push(Tree::Node(variable, low, high));
    unique.insert((variable, low, high), index);
    index
}

/// The condition of one node of the decision tree, memoised: the tree is shared, and so is the
/// condition of its nodes. `f = (!x & cofactor-0) | (x & cofactor-1)`.
fn emit_tree(
    names: &[String],
    index: usize,
    trees: &[Tree],
    memo: &mut HashMap<usize, Condition>,
) -> Condition {
    match &trees[index] {
        Tree::False => Condition::False,
        Tree::True => Condition::True,
        Tree::Node(variable, low, high) => {
            if let Some(condition) = memo.get(&index) {
                return condition.clone();
            }
            let leaf = Condition::comparison(
                VariableName::new(names[*variable].clone())
                    .expect("a node name is a variable name"),
                ComparisonOperator::GreaterOrEqual,
                Level::new(1),
            );
            let low_condition = emit_tree(names, *low, trees, memo);
            let high_condition = emit_tree(names, *high, trees, memo);
            let condition = or2(
                and2(not(leaf.clone()), low_condition),
                and2(leaf, high_condition),
            );
            memo.insert(index, condition.clone());
            condition
        }
    }
}

// -------------------------------------------------------------------------------------------------
// from_logical
// -------------------------------------------------------------------------------------------------

/// Writes a common model as a MaBoSS model: a `.bnd` file and one `.cfg` file.
///
/// The rules the conversion follows, and everything it reports, are in the [module
/// documentation](self). The written model reads back, and the function the derivation derives
/// from its rates is the function the model was written from — the corpus test of this crate
/// asserts both over the models of the corpus.
pub fn from_logical(
    model: &LogicalModel,
    options: &ConversionOptions,
) -> Result<Conversion<MaBoSSModel>, ConversionError> {
    let mut report: Vec<ReportEntry> = Vec::new();
    let mut errors: Vec<ReportEntry> = Vec::new();
    // The format is Boolean: every level the common model holds must be `0` or `1`. The
    // multi-valued-to-Boolean encoding is not applied here.
    for variable in model.variables() {
        if variable.max_level().value() > 1 {
            errors.push(multi_level(variable.identifier()));
        }
        match variable.update_function() {
            UpdateFunction::Specified {
                terms,
                default_level,
            } => {
                if default_level.value() > 1 {
                    errors.push(multi_level(variable.identifier()));
                }
                for term in terms {
                    if term.level().value() > 1 {
                        errors.push(multi_level(variable.identifier()));
                    }
                    check_condition_levels(term.condition(), variable.identifier(), &mut errors);
                }
            }
            UpdateFunction::Unknown => {}
        }
    }
    if !errors.is_empty() {
        return Err(fail(errors));
    }

    // The names: a node of a `.bnd` file is an identifier, and the words of the grammar are
    // keywords in any case.
    let working;
    match options.renaming() {
        Renaming::Refuse => {
            for variable in model.variables() {
                if !is_valid_node_name(variable.identifier().as_str()) {
                    errors.push(entry(
                        "invalid-name",
                        Some(variable.identifier().clone()),
                        format!(
                            "the name `{}` cannot be written in the MaBoSS format; enable \
                             renaming to rewrite it",
                            variable.identifier()
                        ),
                    ));
                }
            }
            if !errors.is_empty() {
                return Err(fail(errors));
            }
            working = model.clone();
        }
        Renaming::Allow => {
            match model.rename_invalid_names(is_valid_node_name, propose_node_name) {
                Ok(rewriting) => {
                    report.extend(rewriting.report().entries().iter().cloned());
                    working = rewriting.model().clone();
                }
                Err(error) => {
                    errors.push(entry(
                        "invalid-name",
                        None,
                        format!("the name rewriting failed: {error}"),
                    ));
                    return Err(fail(errors));
                }
            }
        }
    }

    // A condition that names a variable the model does not define would reference a node the
    // written network does not declare.
    for variable in working.variables() {
        if let UpdateFunction::Specified { terms, .. } = variable.update_function() {
            for term in terms {
                check_condition_names(
                    term.condition(),
                    variable.identifier(),
                    &working,
                    &mut errors,
                );
            }
        }
    }
    if !errors.is_empty() {
        return Err(fail(errors));
    }

    // An input is written with the identity function, the encoding of the other Boolean
    // formats: every node of a network has a function.
    let mut with_identities = working.clone();
    with_identities.turn_inputs_into_identities();

    let mut network = BndModel::new();
    let mut config = RunConfigModel::new();
    for variable in with_identities.variables() {
        let name = variable.identifier();
        let text = name.as_str();

        // The variable metadata the format cannot write.
        if variable.initial_level().is_some() {
            report.push(entry(
                "initial-level-dropped",
                Some(name.clone()),
                "the MaBoSS format holds the initial states of a simulation in its \
                 configuration; the conversion writes none, and the initial level is dropped",
            ));
        }
        if variable.position().is_some() {
            report.push(entry(
                "position-dropped",
                Some(name.clone()),
                "the MaBoSS format has no variable position; it is dropped",
            ));
        }
        if variable.display_name().is_some() {
            report.push(entry(
                "display-name-dropped",
                Some(name.clone()),
                "the MaBoSS format has no display name; it is dropped",
            ));
        }
        if !variable.annotations().qualifiers().is_empty()
            || !variable.annotations().notes().is_empty()
        {
            report.push(entry(
                "variable-annotations-dropped",
                Some(name.clone()),
                "the common model's per-variable annotations have no MaBoSS counterpart; they \
                 are dropped",
            ));
        }

        let condition = match variable.update_function() {
            UpdateFunction::Unknown => {
                // After `turn_inputs_into_identities` the only variables left without a function
                // are partially specified ones, and every node of a network has a function.
                errors.push(entry(
                    "update-function-missing",
                    Some(name.clone()),
                    "the variable has no update function; every node of a MaBoSS network has a \
                     function",
                ));
                continue;
            }
            UpdateFunction::Specified {
                terms,
                default_level,
            } => selects_level_one(terms, *default_level),
        };
        let mut builder = MabossBuilder;
        let (logic, build_errors) =
            crate::expression_walk::build_condition(&condition, &mut builder);
        errors.extend(build_errors);
        let mut declaration = NodeDecl::new(text);
        declaration.add_attribute(Attribute::expression("logic", logic));
        declaration.add_attribute(Attribute::expression(
            "rate_up",
            Expression::conditional(
                Expression::identifier("@logic", Span::new(0, 0)),
                Expression::identifier(format!("$u_{text}"), Span::new(0, 0)),
                Expression::literal("0", Span::new(0, 0)),
            ),
        ));
        declaration.add_attribute(Attribute::expression(
            "rate_down",
            Expression::conditional(
                Expression::identifier("@logic", Span::new(0, 0)),
                Expression::literal("0", Span::new(0, 0)),
                Expression::identifier(format!("$d_{text}"), Span::new(0, 0)),
            ),
        ));
        network.add_element(Element::Node(declaration));

        // The configuration: every parameter set to `1`, so that the rates read back as the
        // logic itself.
        config.add_element(RunConfigElement::Parameter(ParameterAssignment::new(
            format!("u_{text}"),
            Expression::literal("1", Span::new(0, 0)),
        )));
        config.add_element(RunConfigElement::Parameter(ParameterAssignment::new(
            format!("d_{text}"),
            Expression::literal("1", Span::new(0, 0)),
        )));
    }

    // The regulations have no syntax in the format.
    for regulation in working.regulations() {
        report.push(entry(
            "regulation-not-expressible",
            Some(regulation.target().clone()),
            "the MaBoSS format has no regulations; the regulation is dropped",
        ));
    }
    if !working.annotations().qualifiers().is_empty() || !working.annotations().notes().is_empty() {
        report.push(entry(
            "model-annotations-dropped",
            None,
            "the annotations of the model as a whole have no MaBoSS counterpart; they are \
             dropped",
        ));
    }
    if !working.annotations().creators().is_empty()
        || !working.annotations().contributors().is_empty()
        || working.annotations().created().is_some()
        || working.annotations().modified().is_some()
    {
        report.push(entry(
            "model-annotations-dropped",
            None,
            "the creators, the contributors and the dates of the model have no MaBoSS \
             counterpart; they are dropped",
        ));
    }

    if !errors.is_empty() {
        return Err(fail(errors));
    }

    let mut output = MaBoSSModel::new();
    *output.network_mut() = network;
    output.add_config(ConfigPart::new("model.cfg", config));
    Ok(Conversion::new(output, ConversionReport::new(report)))
}

/// The error entry for a level a Boolean format cannot express.
fn multi_level(name: &VariableName) -> ReportEntry {
    ReportEntry::new(
        "multi-level-variable",
        Some(name.clone()),
        format!(
            "the variable `{name}` is not Boolean; a MaBoSS network holds the levels 0 and 1 \
             only"
        ),
    )
}

/// The levels of one condition: every comparison above `1` is the error `multi-level-variable`.
/// The walk is a loop over an explicit stack: a condition can be a chain of a hundred thousand
/// operators, and no code path may overflow the stack.
fn check_condition_levels(
    condition: &Condition,
    name: &VariableName,
    errors: &mut Vec<ReportEntry>,
) {
    let mut stack: Vec<&Condition> = vec![condition];
    while let Some(node) = stack.pop() {
        match node {
            Condition::True | Condition::False => {}
            Condition::Comparison { level, .. } => {
                if level.value() > 1 {
                    errors.push(multi_level(name));
                }
            }
            Condition::And(children) | Condition::Or(children) => stack.extend(children.iter()),
            Condition::Not(inner) => stack.push(inner),
            Condition::Call { arguments, .. } => stack.extend(arguments.iter()),
        }
    }
}

/// The names of one condition: a comparison over a variable the model does not define is the
/// error `unknown-variable`. The walk is a loop over an explicit stack, as above.
fn check_condition_names(
    condition: &Condition,
    name: &VariableName,
    model: &LogicalModel,
    errors: &mut Vec<ReportEntry>,
) {
    let mut stack: Vec<&Condition> = vec![condition];
    while let Some(node) = stack.pop() {
        match node {
            Condition::True | Condition::False => {}
            Condition::Comparison { variable, .. } => {
                if model.find_variable(variable).is_none() {
                    errors.push(entry(
                        "unknown-variable",
                        Some(name.clone()),
                        format!(
                            "the condition of `{name}` compares the level of `{variable}`, which \
                             the model does not define"
                        ),
                    ));
                }
            }
            Condition::And(children) | Condition::Or(children) => stack.extend(children.iter()),
            Condition::Not(inner) => stack.push(inner),
            Condition::Call { arguments, .. } => stack.extend(arguments.iter()),
        }
    }
}

/// The condition under which a Boolean update function selects level 1: the first matching term
/// wins, and the default when no term matches.
fn selects_level_one(terms: &[Term], default_level: Level) -> Condition {
    let mut alternatives: Vec<Condition> = Vec::new();
    let mut earlier: Vec<Condition> = Vec::new();
    for term in terms {
        if term.level() == Level::new(1) {
            if earlier.is_empty() {
                alternatives.push(term.condition().clone());
            } else {
                alternatives.push(Condition::And(vec![
                    term.condition().clone(),
                    Condition::Not(Box::new(Condition::Or(earlier.clone()))),
                ]));
            }
        }
        earlier.push(term.condition().clone());
    }
    if default_level == Level::new(1) {
        alternatives.push(Condition::Not(Box::new(Condition::Or(earlier))));
    }
    Condition::Or(alternatives)
}

/// Builds the expression of the format from a condition of the common model, with the shared
/// condition-to-expression walk: the walk is a loop over an explicit stack, so a condition a
/// hundred thousand operators deep is as safe as a short one.
struct MabossBuilder;

impl crate::expression_walk::ConditionBuilder for MabossBuilder {
    fn build_true(&mut self) -> Result<Expression, ReportEntry> {
        Ok(Expression::literal("1", Span::new(0, 0)))
    }

    fn build_false(&mut self) -> Result<Expression, ReportEntry> {
        Ok(Expression::literal("0", Span::new(0, 0)))
    }

    fn build_comparison(
        &mut self,
        variable: &VariableName,
        operator: ComparisonOperator,
        level: Level,
    ) -> Result<Expression, ReportEntry> {
        // The variable is Boolean (the levels above `1` were refused before the build), so the
        // comparison is one of the four Boolean functions of it: constant, the variable itself,
        // or its negation — decided by the value the comparison gives at `0` and at `1`.
        let bound = i64::from(level.value());
        let holds = |value: i64| match operator {
            ComparisonOperator::Less => value < bound,
            ComparisonOperator::LessOrEqual => value <= bound,
            ComparisonOperator::Equal => value == bound,
            ComparisonOperator::GreaterOrEqual => value >= bound,
            ComparisonOperator::Greater => value > bound,
        };
        let name = || Expression::identifier(variable.as_str().to_owned(), Span::new(0, 0));
        Ok(match (holds(0), holds(1)) {
            (false, false) => Expression::literal("0", Span::new(0, 0)),
            (true, true) => Expression::literal("1", Span::new(0, 0)),
            (false, true) => name(),
            (true, false) => Expression::prefix("!", name()),
        })
    }

    fn build_not(&mut self, operand: Expression) -> Result<Expression, ReportEntry> {
        Ok(Expression::prefix("!", operand))
    }

    fn build_and(&mut self, parts: Vec<Expression>) -> Result<Expression, ReportEntry> {
        Ok(fold(parts, "&"))
    }

    fn build_or(&mut self, parts: Vec<Expression>) -> Result<Expression, ReportEntry> {
        Ok(fold(parts, "|"))
    }

    fn build_call(
        &mut self,
        name: &str,
        _arguments: Vec<Expression>,
    ) -> Result<Expression, ReportEntry> {
        Err(entry(
            "call-not-expressible",
            None,
            format!(
                "the condition calls the uninterpreted function `{name}`, which the MaBoSS \
                 format has no syntax for: its calls are the functions a user links into the \
                 simulation at run time"
            ),
        ))
    }
}

/// Folds the parts of an `And` or an `Or` into one expression, to the right: the MaBoSS grammar
/// groups `&` and `|` to the right, so a right-nested chain prints without parentheses and
/// reads back as the same tree. The parts are moved, not cloned: a chain a hundred thousand
/// deep would be quadratic in its length if the accumulated expression were cloned at every
/// step.
fn fold(parts: Vec<Expression>, operator: &str) -> Expression {
    let mut parts = parts.into_iter();
    let Some(mut result) = parts.next_back() else {
        return Expression::literal(if operator == "&" { "1" } else { "0" }, Span::new(0, 0));
    };
    while let Some(part) = parts.next_back() {
        result = Expression::infix(part, operator, result);
    }
    result
}

/// Whether `name` is an identifier a `.bnd` file holds for a node: it starts with a letter or
/// an underscore and continues with letters, digits and underscores, and it is not one of the
/// keywords of the grammar, which are matched in any case and are never identifiers.
fn is_valid_node_name(name: &str) -> bool {
    let mut characters = name.chars();
    let Some(first) = characters.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    if !characters.all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return false;
    }
    !matches!(
        name.to_ascii_lowercase().as_str(),
        "node" | "single_expression" | "not" | "and" | "or" | "xor"
    )
}

/// The name a rewriting proposes for an identifier the grammar cannot hold: every character it
/// cannot write becomes an underscore, and a name that starts with a digit gains an underscore.
/// A proposal that is still no identifier (a keyword, say) is refined by the rewriting machinery
/// with the suffixes `_2`, `_3`, …
fn propose_node_name(name: &str) -> String {
    let mut proposed: String = name
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || character == '_' {
                character
            } else {
                '_'
            }
        })
        .collect();
    if let Some(first) = proposed.chars().next()
        && !first.is_ascii_alphabetic()
        && first != '_'
    {
        let rest: String = proposed.chars().skip(1).collect();
        proposed = format!("_{rest}");
    }
    // A name that sanitises to a keyword of the grammar is still no identifier; an underscore
    // makes it one, and the rewriting machinery refines a collision with its `_2`, `_3`, …
    // suffixes.
    if !is_valid_node_name(&proposed) {
        proposed.push('_');
    }
    proposed
}
