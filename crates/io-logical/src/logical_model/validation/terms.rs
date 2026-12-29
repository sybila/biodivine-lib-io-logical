//! Finds terms that are in conflict with an earlier one, and terms that are never used.

use super::ValidationIssue;
use crate::logical_model::state_set::{Interrupted, StateSet, StateSetManager};
use crate::{Level, UpdateFunction, VariableName};
use std::collections::BTreeMap;

/// Adds the problems of the terms to `issues`. Returns the states in which each term is used: it
/// holds, but the earlier ones do not.
pub(super) fn validate_terms(
    variable: &VariableName,
    function: &UpdateFunction,
    manager: &mut StateSetManager<'_>,
    issues: &mut Vec<ValidationIssue>,
) -> Result<Vec<StateSet>, Interrupted> {
    let terms = function.terms();
    let mut states: Vec<StateSet> = Vec::new();
    let mut used_states = Vec::new();
    // The states in which some of the earlier terms hold, all together and for each level.
    let mut covered = StateSet::empty();
    let mut by_level: BTreeMap<Level, StateSet> = BTreeMap::new();
    for (index, term) in terms.iter().enumerate() {
        let holds = manager.satisfying(term.condition())?;
        let used = manager.difference(&holds, &covered)?;
        if used.is_empty() {
            issues.push(ValidationIssue::UnreachableTerm {
                variable: variable.clone(),
                term: index,
            });
        }

        // Most terms are not in a conflict, so it is not necessary to compare all pairs.
        let mut conflicting_levels = Vec::new();
        for (level, others) in &by_level {
            if *level != term.level() && !manager.are_disjoint(&holds, others)? {
                conflicting_levels.push(*level);
            }
        }
        let mut not_decidable = false;
        for (first, earlier) in terms[..index].iter().enumerate() {
            if !conflicting_levels.contains(&earlier.level()) {
                continue;
            }
            let both = manager.intersection(&holds, &states[first])?;
            if both.is_empty() {
                continue;
            }
            match manager.find_state(&both)? {
                Some(state) => issues.push(ValidationIssue::ConflictingTerms {
                    variable: variable.clone(),
                    first,
                    second: index,
                    state,
                }),
                None => not_decidable = true,
            }
        }
        if not_decidable {
            issues.push(ValidationIssue::NotDecidable {
                variable: variable.clone(),
                term: index,
            });
        }

        if !used.is_empty() {
            covered = manager.union(&covered, &used)?;
        }
        let same_level = match by_level.get(&term.level()) {
            Some(others) => manager.union(others, &holds)?,
            None => holds.clone(),
        };
        by_level.insert(term.level(), same_level);
        states.push(holds);
        used_states.push(used);
    }
    Ok(used_states)
}
