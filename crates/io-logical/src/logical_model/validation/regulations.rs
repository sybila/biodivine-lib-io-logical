//! Finds regulations whose sign or essentiality does not agree with the update function.

use super::ValidationIssue;
use crate::logical_model::state_set::{Interrupted, MaxLevels, StateSet, StateSets};
use crate::{Essentiality, Level, Regulation, Sign, UpdateFunction, VariableName};
use std::collections::BTreeMap;

/// How the selected level changes when the level of a regulator increases by one, in some states.
#[derive(Default)]
struct Effect {
    increases: bool,
    decreases: bool,
}

impl Effect {
    /// The sign that agrees with this effect, or `None` when there is no effect.
    fn sign(&self) -> Option<Sign> {
        match (self.increases, self.decreases) {
            (true, true) => Some(Sign::Dual),
            (true, false) => Some(Sign::Positive),
            (false, true) => Some(Sign::Negative),
            (false, false) => None,
        }
    }
}

/// Compares the regulations of one target with its update function. `used_states` are the states in
/// which each term is used.
///
/// Regulations that use something that is not in the model are left out.
pub(super) fn validate_regulations(
    regulations: &[&Regulation],
    function: &UpdateFunction,
    used_states: &[StateSet],
    max_levels: &MaxLevels<'_>,
    sets: &mut StateSets<'_>,
    issues: &mut Vec<ValidationIssue>,
) -> Result<(), Interrupted> {
    let has_requirement = |it: &&&Regulation| {
        it.sign() != Sign::Unrestricted || it.essentiality() != Essentiality::Unrestricted
    };
    let mut regulations = regulations.iter().filter(has_requirement).peekable();
    // When a function is not fully known, a regulation restricts which functions are possible.
    if regulations.peek().is_none() || sets.has_unknown() {
        return Ok(());
    }
    let selected = find_selected(function, used_states, sets)?;
    for regulation in regulations {
        let threshold = regulation.effective_threshold();
        let Some(max_level) = max_levels.of_variable(regulation.source()) else {
            continue;
        };
        if threshold.is_some_and(|it| it > max_level) {
            continue;
        }
        let steps = match threshold {
            Some(threshold) => vec![threshold],
            None => max_level.up_from_one().collect(),
        };
        let found = find_effect(&selected, regulation.source(), &steps, sets)?.sign();
        let source_name = || regulation.source().clone();
        let target = || regulation.target().clone();
        let is_essential = match regulation.essentiality() {
            Essentiality::Essential => true,
            Essentiality::Inessential => false,
            Essentiality::Unrestricted => found.is_some(),
        };
        if is_essential != found.is_some() {
            issues.push(ValidationIssue::IncorrectEssentiality {
                source_name: source_name(),
                target: target(),
                threshold: regulation.threshold(),
                is_essential,
            });
        }
        // Every sign is correct when there is no effect.
        if let Some(found) = found
            && regulation.sign() != Sign::Unrestricted
            && regulation.sign() != found
        {
            issues.push(ValidationIssue::IncorrectSign {
                source_name: source_name(),
                target: target(),
                threshold: regulation.threshold(),
                expected: regulation.sign(),
                found,
            });
        }
    }
    Ok(())
}

/// For each level that the function selects, except for the lowest one, the states in which it
/// selects this level or a higher one.
fn find_selected(
    function: &UpdateFunction,
    used_states: &[StateSet],
    sets: &mut StateSets<'_>,
) -> Result<Vec<StateSet>, Interrupted> {
    let mut by_level: BTreeMap<Level, StateSet> = BTreeMap::new();
    let mut covered = sets.empty();
    for (term, used) in function.terms().iter().zip(used_states) {
        if used.is_empty() {
            continue;
        }
        covered = sets.union(&covered, used)?;
        let same_level = match by_level.get(&term.level()) {
            Some(others) => sets.union(others, used)?,
            None => used.clone(),
        };
        by_level.insert(term.level(), same_level);
    }
    let default = sets.complement(&covered)?;
    let default = match by_level.get(&function.default_level()) {
        Some(others) => sets.union(others, &default)?,
        None => default,
    };
    by_level.insert(function.default_level(), default);

    let mut result: Vec<StateSet> = Vec::new();
    for states in by_level.values().skip(1).rev() {
        let states = match result.last() {
            Some(higher) => sets.union(higher, states)?,
            None => states.clone(),
        };
        result.push(states);
    }
    Ok(result)
}

/// The effect of increasing the level of `source` by one, to one of the given levels.
fn find_effect(
    selected: &[StateSet],
    source: &VariableName,
    levels: &[Level],
    sets: &mut StateSets<'_>,
) -> Result<Effect, Interrupted> {
    let mut effect = Effect::default();
    for states in selected {
        for level in levels {
            let previous = Level::new(level.value() - 1);
            let before = sets.with_level(states, source, previous)?;
            let after = sets.with_level(states, source, *level)?;
            effect.increases = effect.increases || !sets.is_subset(&after, &before)?;
            effect.decreases = effect.decreases || !sets.is_subset(&before, &after)?;
            if effect.increases && effect.decreases {
                return Ok(effect);
            }
        }
    }
    Ok(effect)
}
