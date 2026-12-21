//! The multi-valued-to-Boolean encoding: how a model whose variables have levels above `1`
//! becomes a Boolean model, as every Boolean format requires it.
//!
//! [`LogicalModel::boolean_encoding`] replaces every variable `x` with maximum level `m` (above
//! `1`) by `m` Boolean variables `x_b1` to `x_bm`, one per level. The value of `x` in a state is
//! its **highest active bit**, so the comparison `x >= k` becomes `x_bk | ... | x_bm`, and the
//! encoding assumes the *unary* pattern: in a valid state all bits below the highest active one
//! are set as well.
//!
//! ```text
//! (0,0,0) => 0
//! (1,0,0) => 1
//! (1,1,0) => 2
//! (1,1,1) => 3
//! (0,1,0) => "2-like" (but can update to `(1,1,0)`)
//! ```
//!
//! # The encoding moves one level at a time
//!
//! With `t_k` the condition under which the update function of `x` selects a level of at least
//! `k`, bit `k` updates to `(t_k & x_b(k-1)) | x_b(k+1)`, leaving out the bits that do not exist
//! (`x_b0` and `x_b(m+1)`). The two neighbours do the work: a bit can only turn on when the bit
//! below it is on, and stays on while the bit above it is on. From a valid state this moves the
//! variable **one level per step** toward the level the function selects — from level `0` to
//! level `3` takes three steps — never the selected level itself. The documentation of every
//! conversion that applies the encoding says so.
//!
//! # The conditions `t_k` are computed over masked terms
//!
//! `t_k` is the disjunction of the conditions of the terms that select a level of at least `k`,
//! **each conjoined with the negation of every earlier term's condition**, plus — when the
//! default level is at least `k` — the condition that no term matches at all. The masking is
//! what makes the disjunction correct: the first matching term wins, so a state where an earlier
//! lower-level term holds never selects the level of a later one. A plain disjunction of the
//! conditions of all terms at level `>= k` would be wrong: for the function `[0: A, 3: B]` it
//! would let `A` alone select levels `1`, `2` and `3`. (The BMA library's encoding disjoins its
//! term conditions directly; that is correct only because BMA conditions are mutually
//! exclusive. Masking is correct for every ordered list of terms.)
//!
//! Comparisons inside the conditions are rewritten for the bits: `x >= k` becomes
//! `x_bk | ... | x_bm` (true for `k <= 0`, false above the maximum level), and the other
//! operators follow (`x < k` is the negation, `x == k` the conjunction of `x >= k` and the
//! negation of `x >= k + 1`, and so on). Calls of uninterpreted functions pass through
//! unchanged, with their arguments masked like everything else — masking is sound whatever a
//! call means.
//!
//! # What the encoding carries over, and what it replaces
//!
//! - A **Boolean variable** (maximum level `1`) is kept as it is, name and function alike.
//! - A variable whose update function is **unknown** — an input, or partially specified —
//!   becomes bits that each keep their own value: an input's level never changes on its own,
//!   and neither does a bit's.
//! - The **initial level** `v` of a variable becomes the unary initial pattern of its bits:
//!   bits `1..=v` start at level `1`, the rest at level `0`. Nothing is dropped silently; a
//!   target format that cannot write an initial level reports it per bit.
//! - The **default level** is absorbed into the conditions `t_k` (the "no term matches"
//!   alternative), so a default above `0` simply makes the low bits rise on their own.
//! - **Regulations are dropped**: the encoding represents the variables as bits, and a
//!   regulation between multi-valued variables has no counterpart among them. The converters
//!   report every dropped regulation.
//! - Display names, positions and per-variable annotations are not carried over to the bits;
//!   the converters report the metadata the target cannot write, as always.
//!
//! # Names
//!
//! The bits of `x` are named `x_b1` to `x_bm`. A name another variable already holds — a
//! Boolean variable `x_b1`, say — is skipped for that bit: the candidates `x_b1_2`, `x_b1_3`, …
//! are tried in order until one is free, so the result is injective and deterministic. Whether
//! a name is *valid* for a particular format is the format's own business: the converters run
//! their renaming machinery over the encoded model, so a bit name a format cannot write is
//! rewritten injectively and reported like any other name.
//!
//! ```
//! use biodivine_lib_io_logical::{
//!     ComparisonOperator, Condition, Level, LogicalModel, Term, UpdateFunction, Variable,
//!     VariableName,
//! };
//!
//! // `x` has the levels 0, 1, 2 and rises to 2 exactly when `a` is on.
//! let a = VariableName::new("a").unwrap();
//! let x = VariableName::new("x").unwrap();
//! let mut model = LogicalModel::new();
//! model.add_variable(Variable::new(a.clone())).unwrap();
//! let mut x_variable = Variable::new(x.clone());
//! x_variable.set_max_level(Level::new(2)).unwrap();
//! model.add_variable(x_variable).unwrap();
//! model
//!     .set_update_function(
//!         &x,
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
//! let encoded = model.boolean_encoding();
//! let names: Vec<&str> = encoded
//!     .variables()
//!     .iter()
//!     .map(|variable| variable.identifier().as_str())
//!     .collect();
//! // `x` became two Boolean variables, each with the maximum level 1.
//! assert_eq!(names, ["a", "x_b1", "x_b2"]);
//! for variable in encoded.variables() {
//!     assert_eq!(variable.max_level(), Level::new(1));
//! }
//! ```

use std::collections::HashMap;
use std::collections::HashSet;

use crate::condition::{ComparisonOperator, Condition};
// Used only by the converters, which exist only when at least one Boolean format feature is on.
#[cfg(any(feature = "aeon", feature = "bnet", feature = "booleannet"))]
use crate::conversion::{Dynamics, ReportEntry};
use crate::logical_model::LogicalModel;
use crate::name::{Level, VariableName};
use crate::update::{Term, UpdateFunction};
use crate::variable::Variable;

/// Whether a variable breaks the Boolean shape a Boolean format needs: a maximum level, a term
/// level or a default level above `1`. (The setters keep term and default levels within the
/// maximum, so through the public API only the maximum level can break it; the check is total
/// for every model value.)
fn violates_boolean(variable: &Variable) -> bool {
    if variable.max_level() > Level::new(1) {
        return true;
    }
    if let UpdateFunction::Specified {
        terms,
        default_level,
    } = variable.update_function()
    {
        if *default_level > Level::new(1) {
            return true;
        }
        return terms.iter().any(|term| term.level() > Level::new(1));
    }
    false
}

impl LogicalModel {
    /// The Boolean encoding of the model: every variable with a maximum level above `1` becomes
    /// one Boolean variable per level, and everything else stays.
    ///
    /// This is the encoding of the module documentation, in one sentence: variable `x` with
    /// maximum level `m` becomes the Boolean variables `x_b1` to `x_bm`, a state's value of `x`
    /// is its highest active bit, and the encoded dynamics **moves one level at a time** toward
    /// the level each update function selects — a different dynamics from the original one,
    /// which is why the converters apply it only when the options allow a change of dynamics.
    ///
    /// The result keeps the order of the variables (each multi-valued variable's bits stand
    /// where it stood) and drops every regulation, as the module documentation explains.
    pub fn boolean_encoding(&self) -> LogicalModel {
        encode(self).0
    }
}

/// One multi-valued variable, planned: its name, its maximum level and the names of its bits,
/// lowest first.
struct BitPlan {
    name: VariableName,
    maximum: u32,
    bits: Vec<VariableName>,
}

/// The encoding itself: the encoded model and, for every multi-valued variable in model order,
/// its plan.
fn encode(model: &LogicalModel) -> (LogicalModel, Vec<BitPlan>) {
    // Every name that stays, so a generated bit name never collides with it.
    let mut taken: HashSet<String> = HashSet::new();
    for variable in model.variables() {
        if !violates_boolean(variable) {
            taken.insert(variable.identifier().as_str().to_owned());
        }
    }

    // One plan per multi-valued variable, in model order.
    let mut plans: Vec<BitPlan> = Vec::new();
    for variable in model.variables() {
        if !violates_boolean(variable) {
            continue;
        }
        let maximum = variable.max_level().value();
        let base = variable.identifier().as_str();
        let mut bits: Vec<VariableName> = Vec::new();
        for level in 1..=maximum {
            let mut chosen = None;
            for attempt in 1u64.. {
                let text = if attempt == 1 {
                    format!("{base}_b{level}")
                } else {
                    format!("{base}_b{level}_{attempt}")
                };
                if let Ok(name) = VariableName::new(text)
                    && !taken.contains(name.as_str())
                {
                    chosen = Some(name);
                    break;
                }
            }
            // The only way out of the candidate loop is a free name; the candidates are
            // infinite and `taken` is finite, so one is always found.
            let name = chosen.expect("a free candidate name always exists");
            taken.insert(name.as_str().to_owned());
            bits.push(name);
        }
        plans.push(BitPlan {
            name: variable.identifier().clone(),
            maximum,
            bits,
        });
    }

    // A lookup of the plans by variable name, for the comparison expansion. The map is a
    // lookup only; nothing iterates it, so no order depends on it.
    let plans_by_name: HashMap<&str, &BitPlan> = plans
        .iter()
        .map(|plan| (plan.name.as_str(), plan))
        .collect();

    let mut encoded: Vec<Variable> = Vec::new();
    for variable in model.variables() {
        if !violates_boolean(variable) {
            // A Boolean variable survives the encoding with its function — but a condition that
            // names a multi-valued variable is read through the bits of that variable: the
            // encoded model holds the bits, and not the variable.
            let mut kept = variable.clone();
            if let UpdateFunction::Specified {
                terms,
                default_level,
            } = kept.update_function()
            {
                let mut expand = expand_comparison(&plans_by_name);
                let terms: Vec<Term> = terms
                    .iter()
                    .map(|term| {
                        Term::new(
                            term.level(),
                            term.condition().encode_comparisons(&mut expand),
                        )
                    })
                    .collect();
                let _ = kept.set_update_function(UpdateFunction::Specified {
                    terms,
                    default_level: *default_level,
                });
            }
            encoded.push(kept);
            continue;
        }
        let Some(plan) = plans_by_name.get(variable.identifier().as_str()) else {
            // Unreachable: every multi-valued variable has a plan.
            continue;
        };
        let expressions = bit_expressions(variable, plan, &plans_by_name);
        let initial = variable.initial_level().map(|level| level.value());
        for (index, expression) in expressions.into_iter().enumerate() {
            let level = u32::try_from(index + 1).unwrap_or(u32::MAX);
            let mut bit = Variable::new(plan.bits[index].clone());
            if let Some(initial) = initial {
                // The unary initial pattern: bits 1..=v start on, the rest off.
                let start = if level <= initial {
                    Level::new(1)
                } else {
                    Level::new(0)
                };
                // 0 and 1 never exceed the maximum level of a Boolean variable.
                let _ = bit.set_initial_level(start);
            }
            // A single term at level 1 with default 0 never exceeds the maximum level.
            let _ = bit.set_update_function(UpdateFunction::Specified {
                terms: vec![Term::new(Level::new(1), expression)],
                default_level: Level::new(0),
            });
            encoded.push(bit);
        }
    }

    let mut out = LogicalModel::new();
    // The annotations of the model are not dynamics: they carry over unchanged, even though the
    // regulations (which are not preserved by the encoding) do not.
    out.set_annotations(model.annotations().clone());
    // Every name in `encoded` is unique by construction: kept names are unique in the source
    // model, and every generated bit name was checked against the taken names.
    out.push_variables(encoded);
    (out, plans)
}

/// The update expressions of the bits of one multi-valued variable, lowest bit first:
/// `(t_k & x_b(k-1)) | x_b(k+1)`, leaving out the bits that do not exist. A variable whose
/// update function is unknown gets its bits unchanged (each keeps its own value), because an
/// input's level never changes on its own.
/// The condition "bit `level` of `owner` is on", for a 1-based bit.
fn bit_on(owner: &BitPlan, level: u32) -> Condition {
    match owner
        .bits
        .get(usize::try_from(level.wrapping_sub(1)).unwrap_or(usize::MAX))
    {
        Some(name) => Condition::comparison(
            name.clone(),
            ComparisonOperator::GreaterOrEqual,
            Level::new(1),
        ),
        None => Condition::False,
    }
}

/// One comparison of the model, read through the bits of the multi-valued variable it names:
/// `x >= threshold` becomes the disjunction of the bits from `threshold` up (true for a
/// threshold at or below 0, false above the maximum level), and the other operators follow.
/// A comparison of a Boolean variable, or of a name no variable defines, is kept as it is.
///
/// Every condition the encoding writes goes through this expansion — the conditions of the bits
/// of a multi-valued variable and the conditions of a Boolean variable that survives the
/// encoding — so that no condition of the encoded model names a variable the encoding removed.
fn expand_comparison<'a>(
    plans_by_name: &'a HashMap<&'a str, &'a BitPlan>,
) -> impl Fn(&VariableName, ComparisonOperator, Level) -> Option<Condition> + 'a {
    move |name: &VariableName, operator: ComparisonOperator, level: Level| {
        let owner = plans_by_name.get(name.as_str())?;
        let maximum_u64 = u64::from(owner.maximum);
        let at_least = |threshold: u64| -> Condition {
            if threshold == 0 {
                return Condition::True;
            }
            if threshold > maximum_u64 {
                return Condition::False;
            }
            let from = usize::try_from(threshold).unwrap_or(usize::MAX);
            let parts: Vec<Condition> = (from..=owner.bits.len())
                .map(|level| {
                    let level_u32 = u32::try_from(level).unwrap_or(u32::MAX);
                    bit_on(owner, level_u32)
                })
                .collect();
            Condition::or(parts)
        };
        let compared = u64::from(level.value());
        Some(match operator {
            ComparisonOperator::GreaterOrEqual => at_least(compared),
            ComparisonOperator::Greater => at_least(compared + 1),
            ComparisonOperator::LessOrEqual => !at_least(compared + 1),
            ComparisonOperator::Less => !at_least(compared),
            ComparisonOperator::Equal => {
                Condition::and(vec![at_least(compared), !at_least(compared + 1)])
            }
        })
    }
}

fn bit_expressions(
    variable: &Variable,
    plan: &BitPlan,
    plans_by_name: &HashMap<&str, &BitPlan>,
) -> Vec<Condition> {
    let maximum = plan.maximum;
    let mut expand = expand_comparison(plans_by_name);

    match variable.update_function() {
        UpdateFunction::Unknown => (1..=maximum).map(|level| bit_on(plan, level)).collect(),
        UpdateFunction::Specified {
            terms,
            default_level,
        } => {
            // Each term's condition conjoined with the negation of every earlier term's: the
            // first matching term wins, so only a term unmasked by an earlier one can select.
            // The whole masked condition is rewritten for the bits at once, negations and all.
            let mut masks: Vec<Condition> = Vec::with_capacity(terms.len());
            let mut earlier = Condition::False;
            for term in terms {
                let mask = Condition::and(vec![term.condition().clone(), !earlier.clone()]);
                masks.push(mask.encode_comparisons(&mut expand));
                earlier = Condition::or(vec![earlier, term.condition().clone()]);
            }
            let no_term = Condition::Not(Box::new(earlier)).encode_comparisons(&mut expand);

            (1..=maximum)
                .map(|level| {
                    // t_level: the condition under which the function selects a level of at
                    // least `level`.
                    let mut alternatives: Vec<Condition> = Vec::new();
                    for (index, term) in terms.iter().enumerate() {
                        if term.level().value() >= level {
                            alternatives.push(masks[index].clone());
                        }
                    }
                    if default_level.value() >= level {
                        alternatives.push(no_term.clone());
                    }
                    let mut expression = Condition::or(alternatives);
                    if level > 1 {
                        // The bit below: the bit can only turn on when it is on.
                        expression = Condition::and(vec![expression, bit_on(plan, level - 1)]);
                    }
                    if level < maximum {
                        // The bit above: the bit stays on while it is on.
                        expression = Condition::or(vec![expression, bit_on(plan, level + 1)]);
                    }
                    expression
                })
                .collect()
        }
    }
}

/// The multi-valued step of a Boolean target conversion, shared by the three converters:
///
/// - no multi-valued variable: the model as it is, with no entries;
/// - [`Dynamics::Forbid`] (the default): one entry per offending variable built by
///   `multi_level_error`, as errors — the model is returned unchanged, for the caller to fail
///   on;
/// - [`Dynamics::Allow`]: the [`boolean_encoding`](LogicalModel::boolean_encoding) of the model,
///   one `boolean-encoding` report entry per encoded variable and one `regulation-dropped` entry
///   per dropped regulation.
///
/// Returns (the model to convert, report entries, error entries).
#[cfg(any(feature = "aeon", feature = "bnet", feature = "booleannet"))]
pub(crate) fn booleanize(
    model: &LogicalModel,
    dynamics: Dynamics,
    multi_level_error: impl Fn(&VariableName) -> ReportEntry,
) -> (LogicalModel, Vec<ReportEntry>, Vec<ReportEntry>) {
    let offenders: Vec<&Variable> = model
        .variables()
        .iter()
        .filter(|variable| violates_boolean(variable))
        .collect();
    if offenders.is_empty() {
        return (model.clone(), Vec::new(), Vec::new());
    }
    match dynamics {
        Dynamics::Forbid => (
            model.clone(),
            Vec::new(),
            offenders
                .iter()
                .map(|variable| multi_level_error(variable.identifier()))
                .collect(),
        ),
        Dynamics::Allow => {
            let (encoded, plans) = encode(model);
            let mut report = Vec::new();
            for plan in &plans {
                let list = plan
                    .bits
                    .iter()
                    .map(|bit| format!("`{bit}`"))
                    .collect::<Vec<String>>()
                    .join(", ");
                report.push(ReportEntry::new(
                    "boolean-encoding",
                    Some(plan.name.clone()),
                    format!(
                        "the variable `{}` has levels above 1; the Boolean encoding replaces it \
                         with the Boolean variables {list}, whose joint state moves the \
                         variable one level at a time",
                        plan.name
                    ),
                ));
            }
            for regulation in model.regulations() {
                report.push(ReportEntry::new(
                    "regulation-dropped",
                    Some(regulation.source().clone()),
                    format!(
                        "the regulation `{} -> {}` is dropped: the Boolean encoding represents \
                         the variables as Boolean bits, and the regulation has no counterpart \
                         among them",
                        regulation.source(),
                        regulation.target()
                    ),
                ));
            }
            (encoded, report, Vec::new())
        }
    }
}
