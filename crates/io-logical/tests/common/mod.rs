//! Test utility: compares the update functions of two logical models and reports the first
//! difference.
//!
//! Each variable's update function is encoded as a set of Boolean decision diagrams (BDDs) over
//! the states of the model, using the standard encoding of multi-valued variables: a variable
//! with maximum level `m` becomes `m` state bits `x_b1` to `x_bm`, the value of the variable in
//! a state is its highest active bit, and the BDD for level `k` of the function holds in exactly
//! those states where the function selects a level of at least `k`. The two models are compared
//! variable by variable, in the order of the first model; the first variable whose functions
//! differ is localised to a single state, and the difference is classified as a missing
//! variable, a difference in the conditions, in the level of a term, or in the default level.
//!
//! The comparison is a test utility, not part of the library: it enumerates all `2^n` state
//! combinations, so it is meant for small models, and it refuses models whose update function
//! is unknown or whose conditions call uninterpreted functions, because neither has a Boolean
//! encoding.
//!
//! Each integration test binary includes this module with `mod common;`; not every binary uses
//! every item, hence the `dead_code` allowance.

// Each test binary uses only part of this module.
#![allow(dead_code)]

use std::collections::HashMap;
use std::fmt;

use biodivine_lib_bdd::{Bdd, BddValuation, BddVariable, BddVariableSet, BddVariableSetBuilder};
use biodivine_lib_io_logical::{
    ComparisonOperator, Condition, Level, LogicalModel, Term, UpdateFunction, VariableName,
};

/// The largest number of state bits the helper enumerates. The helper is a test utility for
/// small models; larger encodings would make it exponential without bound.
const MAX_STATE_BITS: u32 = 20;

/// Why two models could not be compared at all: an unknown update function, a call of an
/// uninterpreted function, a condition that names no variable, or an encoding too large to
/// enumerate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompareError {
    message: String,
}

impl CompareError {
    /// What prevented the comparison.
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for CompareError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for CompareError {}

/// The kind of the first difference between two models.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DifferenceKind {
    /// One model has a variable that the other does not.
    MissingVariable,
    /// The conditions of the two update functions differ (or the maximum levels do).
    UpdateFunction,
    /// The conditions agree, but a term selects a different level.
    TermLevel,
    /// The conditions and the term levels agree, but the default level differs.
    DefaultLevel,
}

/// The first difference between two models, localised as far as the models allow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Difference {
    /// What kind of difference it is.
    pub kind: DifferenceKind,
    /// The variable the difference is about.
    pub variable: String,
    /// A sentence that explains the difference, naming the variable, the state and the levels
    /// each model selects.
    pub message: String,
    /// The state that witnesses the difference, as (variable, level) pairs in the order of the
    /// first model; `None` for a difference that no single state witnesses (a missing variable,
    /// differing maximum levels).
    pub state: Option<Vec<(String, u32)>>,
    /// The level the first model selects in the witness state, when there is one.
    pub first: Option<u32>,
    /// The level the second model selects in the witness state, when there is one.
    pub second: Option<u32>,
}

/// Compares the update functions of two models as BDDs and reports the first difference.
///
/// `Ok(None)` means the functions agree in every state; `Ok(Some(difference))` localises the
/// first difference; `Err` says the models cannot be compared (see [`CompareError`]).
pub fn first_difference(
    first: &LogicalModel,
    second: &LogicalModel,
) -> Result<Option<Difference>, CompareError> {
    // The two models must have the same variables, by name.
    for variable in first.variables() {
        if second.find_variable(variable.identifier()).is_none() {
            return Ok(Some(missing_variable(variable.identifier(), false)));
        }
    }
    for variable in second.variables() {
        if first.find_variable(variable.identifier()).is_none() {
            return Ok(Some(missing_variable(variable.identifier(), true)));
        }
    }

    // The maximum levels must agree, or the encoding does not exist.
    for variable in first.variables() {
        let other = second
            .find_variable(variable.identifier())
            .expect("checked above");
        if variable.max_level() != other.max_level() {
            return Ok(Some(Difference {
                kind: DifferenceKind::UpdateFunction,
                variable: variable.identifier().to_string(),
                message: format!(
                    "the maximum level of `{}` differs: {} in the first model, {} in the second",
                    variable.identifier(),
                    variable.max_level(),
                    other.max_level()
                ),
                state: None,
                first: None,
                second: None,
            }));
        }
    }

    // Neither model may have an update function the encoding cannot express: an unknown
    // update function is fine only for an input, which the encoding reads as the identity
    // function, and conditions may not call uninterpreted functions.
    for model in [first, second] {
        for variable in model.variables() {
            match variable.update_function() {
                UpdateFunction::Specified { terms, .. } => {
                    for term in terms {
                        check_condition(term.condition(), model)?;
                    }
                }
                UpdateFunction::Unknown if model.is_input(variable.identifier()) => {}
                UpdateFunction::Unknown => {
                    return Err(CompareError {
                        message: format!(
                            "the update function of `{}` is unknown and the variable is not an \
                             input, so it has no BDD",
                            variable.identifier()
                        ),
                    });
                }
            }
        }
    }

    // The encoding: one state bit per (variable, level >= 1), named after the position of the
    // variable in the first model, so both models share one variable set.
    let total_bits: u32 = first
        .variables()
        .iter()
        .map(|v| v.max_level().value())
        .sum();
    if total_bits > MAX_STATE_BITS {
        return Err(CompareError {
            message: format!(
                "the encoding has {total_bits} state bits; the helper enumerates all 2^{total_bits} \
                 states and is meant for small models"
            ),
        });
    }
    let mut builder = BddVariableSetBuilder::new();
    let mut bits: Vec<Vec<BddVariable>> = Vec::new();
    for (index, variable) in first.variables().iter().enumerate() {
        let mut variable_bits = Vec::new();
        for k in 1..=variable.max_level().value() {
            variable_bits.push(builder.make_variable(&format!("v{index}_b{k}")));
        }
        bits.push(variable_bits);
    }
    let variables = builder.build();
    let bit_index: HashMap<String, usize> = first
        .variables()
        .iter()
        .enumerate()
        .map(|(index, variable)| (variable.identifier().to_string(), index))
        .collect();

    // The "selected level >= k" BDDs of every variable in both models; a variable whose
    // function is unknown in both models has no BDDs and agrees by definition.
    let mut first_bdds: Vec<Vec<Bdd>> = Vec::new();
    let mut second_bdds: Vec<Vec<Bdd>> = Vec::new();
    for (index, variable) in first.variables().iter().enumerate() {
        let name = variable.identifier();
        let other_function = second
            .find_variable(name)
            .expect("checked above")
            .update_function();
        if variable.update_function().is_unknown() && other_function.is_unknown() {
            first_bdds.push(Vec::new());
            second_bdds.push(Vec::new());
            continue;
        }
        first_bdds.push(level_bdds(
            first,
            variable.update_function(),
            name,
            &bits[index],
            &bits,
            &bit_index,
            &variables,
        )?);
        let other = second
            .find_variable(name)
            .expect("checked above")
            .update_function()
            .clone();
        second_bdds.push(level_bdds(
            second,
            &other,
            name,
            &bits[index],
            &bits,
            &bit_index,
            &variables,
        )?);
    }

    // Compare variable by variable; the first one whose functions differ is localised.
    for (index, variable) in first.variables().iter().enumerate() {
        if first_bdds[index].is_empty() {
            continue; // unknown in both models: it agrees by definition
        }
        let same = (0..bits[index].len()).all(|k| first_bdds[index][k] == second_bdds[index][k]);
        if same {
            continue;
        }
        // The BDDs differ, so some state witnesses it; find the first in the fixed order.
        for mask in 0..(1u64 << total_bits) {
            let mut valuation = BddValuation::all_false(variables.num_vars());
            for (position, bit) in bits.iter().flatten().enumerate() {
                valuation.set_value(*bit, (mask >> position) & 1 == 1);
            }
            let first_level = selected_level(&first_bdds[index], &valuation);
            let second_level = selected_level(&second_bdds[index], &valuation);
            if first_level != second_level {
                let state = state_levels(first, &bits, mask);
                let difference = classify(
                    first,
                    second,
                    variable.identifier(),
                    first_level,
                    second_level,
                    &state,
                )?;
                return Ok(Some(difference));
            }
        }
        // Unreachable: differing BDDs over the same variables differ in some state.
        return Err(CompareError {
            message: format!(
                "the update function of `{}` differs, but no state witnesses it",
                variable.identifier()
            ),
        });
    }
    Ok(None)
}

fn missing_variable(name: &VariableName, in_first: bool) -> Difference {
    let message = if in_first {
        format!("the first model has no variable `{name}`")
    } else {
        format!("the second model has no variable `{name}`")
    };
    Difference {
        kind: DifferenceKind::MissingVariable,
        variable: name.to_string(),
        message,
        state: None,
        first: None,
        second: None,
    }
}

/// The state levels a state mask gives the variables, in the order of `model`.
fn state_levels(model: &LogicalModel, bits: &[Vec<BddVariable>], mask: u64) -> Vec<(String, u32)> {
    let mut levels = Vec::new();
    let mut position = 0;
    for (index, variable) in model.variables().iter().enumerate() {
        let mut level = 0;
        for k in 1..=bits[index].len() {
            if (mask >> position) & 1 == 1 {
                level = u32::try_from(k).expect("the number of bits fits a level");
            }
            position += 1;
        }
        levels.push((variable.identifier().to_string(), level));
    }
    levels
}

/// The highest level whose BDD holds; `0` when none does.
fn selected_level(bdds: &[Bdd], valuation: &BddValuation) -> u32 {
    let mut level = 0;
    for (k, bdd) in bdds.iter().enumerate() {
        if bdd.eval_in(valuation) {
            level = u32::try_from(k + 1).expect("the number of bits fits a level");
        }
    }
    level
}

/// The BDD that holds in exactly the states where `function` selects a level of at least `k`,
/// for `k = 1..=maximum level`, over the given state bits. An input — an unknown update
/// function with no regulators — is encoded as the identity function: its level never changes.
fn level_bdds(
    model: &LogicalModel,
    function: &UpdateFunction,
    name: &VariableName,
    variable_bits: &[BddVariable],
    all_bits: &[Vec<BddVariable>],
    bit_index: &HashMap<String, usize>,
    variables: &BddVariableSet,
) -> Result<Vec<Bdd>, CompareError> {
    let UpdateFunction::Specified { terms, .. } = function else {
        if model.is_input(name) {
            return Ok(variable_bits
                .iter()
                .map(|bit| variables.mk_literal(*bit, true))
                .collect());
        }
        return Err(CompareError {
            message: format!(
                "the update function of `{name}` is unknown and the variable is not an input, \
                 so it has no BDD"
            ),
        });
    };
    // The condition of every term, as a BDD.
    let mut conditions = Vec::with_capacity(terms.len());
    for term in terms {
        conditions.push(condition_bdd(
            term.condition(),
            all_bits,
            bit_index,
            variables,
        )?);
    }
    let maximum = u32::try_from(variable_bits.len()).expect("the bits fit a level");
    let default = function.default_level().expect("the function is specified");
    let mut bdds = Vec::with_capacity(variable_bits.len());
    for k in 1..=maximum {
        // selected >= k  iff  some term at level >= k matches and no earlier term matches,
        // or no term matches at all and the default level is at least k
        let mut selected_ge_k = variables.mk_false();
        let mut earlier_matches = variables.mk_false();
        for (index, term) in terms.iter().enumerate() {
            if term.level().value() >= k {
                let matches_with_no_earlier = conditions[index].and(&earlier_matches.not());
                selected_ge_k = selected_ge_k.or(&matches_with_no_earlier);
            }
            earlier_matches = earlier_matches.or(&conditions[index]);
        }
        if default.value() >= k {
            let no_term_matches = earlier_matches.not();
            selected_ge_k = selected_ge_k.or(&no_term_matches);
        }
        bdds.push(selected_ge_k);
    }
    Ok(bdds)
}

/// The BDD of one condition.
fn condition_bdd(
    condition: &Condition,
    all_bits: &[Vec<BddVariable>],
    bit_index: &HashMap<String, usize>,
    variables: &BddVariableSet,
) -> Result<Bdd, CompareError> {
    match condition {
        Condition::True => Ok(variables.mk_true()),
        Condition::False => Ok(variables.mk_false()),
        Condition::Comparison {
            variable,
            operator,
            level,
        } => {
            // The states where the *referenced* variable's level is at least `k`.
            let referenced = *bit_index
                .get(variable.as_str())
                .ok_or_else(|| CompareError {
                    message: format!(
                        "the condition refers to `{variable}`, which the model does not have"
                    ),
                })?;
            let referenced_bits = &all_bits[referenced];
            let maximum = u32::try_from(referenced_bits.len()).expect("the bits fit a level");
            let at_least = |k: Level| -> Bdd {
                if k.value() == 0 {
                    variables.mk_true()
                } else if k.value() > maximum {
                    variables.mk_false()
                } else {
                    let index = usize::try_from(k.value() - 1).expect("a level fits an index");
                    variables.mk_literal(referenced_bits[index], true)
                }
            };
            let next = level.checked_next();
            Ok(match operator {
                ComparisonOperator::Less => at_least(*level).not(),
                ComparisonOperator::LessOrEqual => match next {
                    Some(next) => at_least(next).not(),
                    None => variables.mk_true(),
                },
                ComparisonOperator::Equal => match next {
                    Some(next) => at_least(*level).and(&at_least(next).not()),
                    None => at_least(*level),
                },
                ComparisonOperator::GreaterOrEqual => at_least(*level),
                ComparisonOperator::Greater => match next {
                    Some(next) => at_least(next),
                    None => variables.mk_false(),
                },
            })
        }
        Condition::And(conditions) => {
            let mut folded = variables.mk_true();
            for condition in conditions {
                folded = folded.and(&condition_bdd(condition, all_bits, bit_index, variables)?);
            }
            Ok(folded)
        }
        Condition::Or(conditions) => {
            let mut folded = variables.mk_false();
            for condition in conditions {
                folded = folded.or(&condition_bdd(condition, all_bits, bit_index, variables)?);
            }
            Ok(folded)
        }
        Condition::Not(inner) => Ok(condition_bdd(inner, all_bits, bit_index, variables)?.not()),
        Condition::Call { function, .. } => Err(CompareError {
            message: format!(
                "the condition calls the uninterpreted function `{function}`, which has no \
                 Boolean encoding"
            ),
        }),
    }
}

/// Checks that a condition names only variables the model has and calls no uninterpreted
/// function.
fn check_condition(condition: &Condition, model: &LogicalModel) -> Result<(), CompareError> {
    match condition {
        Condition::True | Condition::False => Ok(()),
        Condition::Comparison { variable, .. } => {
            if model.find_variable(variable).is_none() {
                return Err(CompareError {
                    message: format!(
                        "the condition refers to `{variable}`, which the model does not have"
                    ),
                });
            }
            Ok(())
        }
        Condition::And(conditions) | Condition::Or(conditions) => conditions
            .iter()
            .try_for_each(|condition| check_condition(condition, model)),
        Condition::Not(inner) => check_condition(inner, model),
        Condition::Call { function, .. } => Err(CompareError {
            message: format!(
                "the condition calls the uninterpreted function `{function}`, which has no \
                 Boolean encoding"
            ),
        }),
    }
}

/// Classifies the difference witnessed by one state.
fn classify(
    first: &LogicalModel,
    second: &LogicalModel,
    name: &VariableName,
    first_level: u32,
    second_level: u32,
    state: &[(String, u32)],
) -> Result<Difference, CompareError> {
    let state_text = state
        .iter()
        .map(|(variable, level)| format!("{variable} = {level}"))
        .collect::<Vec<_>>()
        .join(", ");
    let levels: HashMap<String, u32> = state.iter().cloned().collect();

    let first_terms = specified_terms(first, name);
    let second_terms = specified_terms(second, name);
    let (kind, detail) = match (&first_terms, &second_terms) {
        (Some(terms_a), Some(terms_b)) => {
            let conditions_agree = terms_a.len() == terms_b.len()
                && terms_a
                    .iter()
                    .zip(terms_b.iter())
                    .all(|(a, b)| a.condition() == b.condition());
            if !conditions_agree {
                (
                    DifferenceKind::UpdateFunction,
                    "the conditions differ".to_owned(),
                )
            } else {
                let default_a = default_level(first, name);
                let default_b = default_level(second, name);
                let matches_a = first_matching(terms_a, &levels)?;
                let matches_b = first_matching(terms_b, &levels)?;
                match (matches_a, matches_b) {
                    (None, None) => (
                        DifferenceKind::DefaultLevel,
                        format!(
                            "no term matches and the default levels differ ({default_a:?} and \
                             {default_b:?})"
                        ),
                    ),
                    (Some(index), Some(_)) => {
                        let level_a = terms_a[index].level().value();
                        let level_b = terms_b[index].level().value();
                        (
                            DifferenceKind::TermLevel,
                            format!(
                                "the term at position {index} selects level {level_a} in the \
                                 first model and level {level_b} in the second"
                            ),
                        )
                    }
                    // Impossible when the conditions agree: the first matching term is then
                    // the same in both models.
                    _ => (
                        DifferenceKind::UpdateFunction,
                        "the conditions differ".to_owned(),
                    ),
                }
            }
        }
        _ => {
            // One model leaves the variable unspecified (an input) and the other gives it an
            // update function: a real difference, not an incomparable one.
            let detail = if first_terms.is_none() {
                format!(
                    "the first model leaves `{name}` unspecified (an input) and the second gives \
                     it an update function"
                )
            } else {
                format!(
                    "the first model gives `{name}` an update function and the second leaves it \
                     unspecified (an input)"
                )
            };
            (DifferenceKind::UpdateFunction, detail)
        }
    };

    Ok(Difference {
        kind,
        variable: name.to_string(),
        message: format!(
            "the update function of `{name}` differs: in the state {{{state_text}}} the first \
             model selects level {first_level} and the second selects level {second_level}, \
             because {detail}"
        ),
        state: Some(state.to_vec()),
        first: Some(first_level),
        second: Some(second_level),
    })
}

/// The default level of the update function of `name`.
fn default_level(model: &LogicalModel, name: &VariableName) -> Option<u32> {
    model
        .find_variable(name)?
        .update_function()
        .default_level()
        .map(Level::value)
}

/// The terms of the update function of `name`, when it is specified.
fn specified_terms(model: &LogicalModel, name: &VariableName) -> Option<Vec<Term>> {
    model
        .find_variable(name)?
        .update_function()
        .terms()
        .map(<[Term]>::to_vec)
}

/// The position of the first term whose condition holds in the state.
fn first_matching(
    terms: &[Term],
    levels: &HashMap<String, u32>,
) -> Result<Option<usize>, CompareError> {
    for (index, term) in terms.iter().enumerate() {
        if evaluate(term.condition(), levels)? {
            return Ok(Some(index));
        }
    }
    Ok(None)
}

/// Evaluates a condition in a state whose variable levels are known. Only conditions without
/// uninterpreted calls reach here; the comparison rejects those before.
fn evaluate(condition: &Condition, levels: &HashMap<String, u32>) -> Result<bool, CompareError> {
    match condition {
        Condition::True => Ok(true),
        Condition::False => Ok(false),
        Condition::Comparison {
            variable,
            operator,
            level,
        } => {
            let value = *levels.get(variable.as_str()).ok_or_else(|| CompareError {
                message: format!(
                    "the condition refers to `{variable}`, which the model does not have"
                ),
            })?;
            let bound = level.value();
            Ok(match operator {
                ComparisonOperator::Less => value < bound,
                ComparisonOperator::LessOrEqual => value <= bound,
                ComparisonOperator::Equal => value == bound,
                ComparisonOperator::GreaterOrEqual => value >= bound,
                ComparisonOperator::Greater => value > bound,
            })
        }
        Condition::And(conditions) => {
            for condition in conditions {
                if !evaluate(condition, levels)? {
                    return Ok(false);
                }
            }
            Ok(true)
        }
        Condition::Or(conditions) => {
            for condition in conditions {
                if evaluate(condition, levels)? {
                    return Ok(true);
                }
            }
            Ok(false)
        }
        Condition::Not(inner) => Ok(!evaluate(inner, levels)?),
        Condition::Call { .. } => Err(CompareError {
            message: "the condition calls an uninterpreted function".to_owned(),
        }),
    }
}

/// Compares the update functions of two models as BDDs, symbolically, and returns the first
/// variable whose functions differ.
///
/// `Ok(None)` means every update function agrees in every state; `Ok(Some(name))` names the first
/// variable (in the order of `first`) whose "selected level ≥ k" BDDs differ; `Err` says the
/// models cannot be compared (an unknown-but-not-input function, a call of an uninterpreted
/// function, an unknown name, or differing maximum levels).
///
/// Unlike [`first_difference`] this does not enumerate states, so it handles models of any size;
/// the cost is the BDD construction alone. The condition walk is recursive, so a caller comparing
/// models with very deep conditions should run it on a thread with a large stack.
pub fn functions_equal(
    first: &LogicalModel,
    second: &LogicalModel,
) -> Result<Option<String>, CompareError> {
    functions_equal_impl(first, second, false)
}

/// Compares the update functions of two models as BDDs, as [`functions_equal`] does, and treats
/// a variable whose function is unknown in **both** models as agreeing: neither model defines a
/// dynamics for it, and there is no function table to compare. A variable that is unknown in one
/// model and specified in the other is still an error — the two sides disagree about whether the
/// variable has dynamics at all.
///
/// The GINsim corpus comparison needs this: a variable the `.ginml` graph gives no rule has no
/// function to read, and the model the conversion writes keeps it without one, so both sides of
/// a round trip hold it unknown — and the comparison is about the functions that do exist.
pub fn functions_equal_agreed_unknowns(
    first: &LogicalModel,
    second: &LogicalModel,
) -> Result<Option<String>, CompareError> {
    functions_equal_impl(first, second, true)
}

fn functions_equal_impl(
    first: &LogicalModel,
    second: &LogicalModel,
    allow_agreed_unknowns: bool,
) -> Result<Option<String>, CompareError> {
    // The two models must have the same variables, by name.
    for variable in first.variables() {
        if second.find_variable(variable.identifier()).is_none() {
            return Ok(Some(variable.identifier().to_string()));
        }
    }
    for variable in second.variables() {
        if first.find_variable(variable.identifier()).is_none() {
            return Ok(Some(variable.identifier().to_string()));
        }
    }

    // The maximum levels must agree, or the encoding does not exist.
    for variable in first.variables() {
        let other = second
            .find_variable(variable.identifier())
            .expect("checked above");
        if variable.max_level() != other.max_level() {
            return Ok(Some(variable.identifier().to_string()));
        }
    }

    // Neither model may have a function the encoding cannot express — except, when the caller
    // allows it, a function that is unknown in both models, which agrees by definition.
    for (model, other) in [(first, second), (second, first)] {
        for variable in model.variables() {
            match variable.update_function() {
                UpdateFunction::Specified { terms, .. } => {
                    for term in terms {
                        check_condition(term.condition(), model)?;
                    }
                }
                UpdateFunction::Unknown if model.is_input(variable.identifier()) => {}
                UpdateFunction::Unknown => {
                    let agreed = allow_agreed_unknowns
                        && other
                            .find_variable(variable.identifier())
                            .is_some_and(|v| v.update_function().is_unknown());
                    if !agreed {
                        return Err(CompareError {
                            message: format!(
                                "the update function of `{}` is unknown and the variable is not \
                                 an input, so it has no BDD",
                                variable.identifier()
                            ),
                        });
                    }
                }
            }
        }
    }

    // One state bit per (variable, level >= 1), named after the position in `first`, so both
    // models share one variable set.
    let mut builder = BddVariableSetBuilder::new();
    let mut bits: Vec<Vec<BddVariable>> = Vec::new();
    for (index, variable) in first.variables().iter().enumerate() {
        let mut variable_bits = Vec::new();
        for k in 1..=variable.max_level().value() {
            variable_bits.push(builder.make_variable(&format!("v{index}_b{k}")));
        }
        bits.push(variable_bits);
    }
    let variables = builder.build();
    let bit_index: HashMap<String, usize> = first
        .variables()
        .iter()
        .enumerate()
        .map(|(index, variable)| (variable.identifier().to_string(), index))
        .collect();

    for (index, variable) in first.variables().iter().enumerate() {
        let name = variable.identifier();
        let first_bdds = level_bdds(
            first,
            variable.update_function(),
            name,
            &bits[index],
            &bits,
            &bit_index,
            &variables,
        )?;
        let other = second
            .find_variable(name)
            .expect("checked above")
            .update_function()
            .clone();
        let second_bdds = level_bdds(
            second,
            &other,
            name,
            &bits[index],
            &bits,
            &bit_index,
            &variables,
        )?;
        let same = (0..bits[index].len()).all(|k| first_bdds[k] == second_bdds[k]);
        if !same {
            return Ok(Some(name.to_string()));
        }
    }
    Ok(None)
}

/// The "selected level >= k" BDDs of two models over one shared set of state bits.
///
/// This is the encoding of [`functions_equal`], exposed so that a test can compare the models
/// under a constraint of its own (the unary-state constraint of the Boolean-encoding
/// comparison, for one): every variable of `first` gets its state bits `v{index}_b{k}`, and the
/// BDDs of both models are built over that one set, so a BDD of `first` and a BDD of `second`
/// for the same variable live in one Boolean algebra.
#[derive(Debug)]
pub struct SharedEncoding {
    /// The state variable set both models share.
    pub variables: BddVariableSet,
    /// The state bits of every variable of `first`, in its order, lowest level first.
    pub bits: Vec<Vec<BddVariable>>,
    /// The "selected level >= k" BDDs of every variable of `first`, in its order.
    pub first: Vec<Vec<Bdd>>,
    /// The "selected level >= k" BDDs of the variables of `second` that `first` names, in the
    /// order of `first`.
    pub second: Vec<Vec<Bdd>>,
}

/// Builds [`SharedEncoding`] for two models that hold the same variables by name and the same
/// maximum levels, refusing the update functions the encoding cannot express — an unknown
/// function that is not an input, a call of an uninterpreted function — exactly as
/// [`functions_equal`] does. An input (an unknown function with no regulators) is encoded as the
/// identity function, as there.
pub fn shared_level_bdds(
    first: &LogicalModel,
    second: &LogicalModel,
) -> Result<SharedEncoding, CompareError> {
    for variable in first.variables() {
        if second.find_variable(variable.identifier()).is_none() {
            return Err(CompareError {
                message: format!(
                    "the second model has no variable `{}`",
                    variable.identifier()
                ),
            });
        }
    }
    for variable in second.variables() {
        if first.find_variable(variable.identifier()).is_none() {
            return Err(CompareError {
                message: format!(
                    "the first model has no variable `{}`",
                    variable.identifier()
                ),
            });
        }
    }
    for variable in first.variables() {
        let other = second
            .find_variable(variable.identifier())
            .expect("checked above");
        if variable.max_level() != other.max_level() {
            return Err(CompareError {
                message: format!("the maximum level of `{}` differs", variable.identifier()),
            });
        }
    }
    for model in [first, second] {
        for variable in model.variables() {
            match variable.update_function() {
                UpdateFunction::Specified { terms, .. } => {
                    for term in terms {
                        check_condition(term.condition(), model)?;
                    }
                }
                UpdateFunction::Unknown if model.is_input(variable.identifier()) => {}
                UpdateFunction::Unknown => {
                    return Err(CompareError {
                        message: format!(
                            "the update function of `{}` is unknown and the variable is not an \
                             input, so it has no BDD",
                            variable.identifier()
                        ),
                    });
                }
            }
        }
    }

    let mut builder = BddVariableSetBuilder::new();
    let mut bits: Vec<Vec<BddVariable>> = Vec::new();
    for (index, variable) in first.variables().iter().enumerate() {
        let mut variable_bits = Vec::new();
        for k in 1..=variable.max_level().value() {
            variable_bits.push(builder.make_variable(&format!("v{index}_b{k}")));
        }
        bits.push(variable_bits);
    }
    let variables = builder.build();
    let bit_index: HashMap<String, usize> = first
        .variables()
        .iter()
        .enumerate()
        .map(|(index, variable)| (variable.identifier().to_string(), index))
        .collect();

    let mut first_bdds: Vec<Vec<Bdd>> = Vec::new();
    let mut second_bdds: Vec<Vec<Bdd>> = Vec::new();
    for (index, variable) in first.variables().iter().enumerate() {
        let name = variable.identifier();
        first_bdds.push(level_bdds(
            first,
            variable.update_function(),
            name,
            &bits[index],
            &bits,
            &bit_index,
            &variables,
        )?);
        let other = second
            .find_variable(name)
            .expect("checked above")
            .update_function()
            .clone();
        second_bdds.push(level_bdds(
            second,
            &other,
            name,
            &bits[index],
            &bits,
            &bit_index,
            &variables,
        )?);
    }

    Ok(SharedEncoding {
        variables,
        bits,
        first: first_bdds,
        second: second_bdds,
    })
}
