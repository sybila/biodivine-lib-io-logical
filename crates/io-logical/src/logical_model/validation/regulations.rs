//! Finds regulations whose sign or essentiality does not agree with the update function.

use super::ValidationIssue;
use crate::logical_model::state_set::{Interrupted, StateSet, StateSetManager};
use crate::{Essentiality, Level, Regulation, Sign, UpdateFunction, VariableName};
use std::collections::BTreeMap;
use std::ops::ControlFlow;

/// How the selected level changes when the level of a regulator increases by one, in some states.
#[derive(Default, Clone, Copy)]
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

/// What is known about the effect of a regulator. When the update function uses no uninterpreted
/// functions, `certain` and `possible` are the same.
struct Effects {
    /// The effect for all possible uninterpreted functions.
    certain: Effect,
    /// The effect that some uninterpreted functions can have. It can include more than that, because
    /// the results of different calls of a function are not compared.
    possible: Effect,
    /// Whether there is an effect for all possible uninterpreted functions. Its direction can still
    /// depend on them.
    is_certain: bool,
}

impl Effects {
    /// Whether no uninterpreted functions meet the requirement for the essentiality.
    fn contradict_essentiality(&self, essentiality: Essentiality) -> bool {
        match essentiality {
            Essentiality::Essential => self.possible.sign().is_none(),
            Essentiality::Inessential => self.is_certain,
            Essentiality::Unrestricted => false,
        }
    }

    /// A sign that the regulator has instead of the required one, or `None` when some uninterpreted
    /// functions could meet the requirement.
    fn contradict_sign(&self, sign: Sign, essentiality: Essentiality) -> Option<Sign> {
        // Every sign is correct when there is no effect.
        let has_effect = self.is_certain || essentiality == Essentiality::Essential;
        let is_missing = match sign {
            Sign::Positive => !self.possible.increases,
            Sign::Negative => !self.possible.decreases,
            Sign::Dual => !self.possible.increases || !self.possible.decreases,
            Sign::Unrestricted => false,
        };
        let is_wrong = match sign {
            Sign::Positive => self.certain.decreases,
            Sign::Negative => self.certain.increases,
            Sign::Dual | Sign::Unrestricted => false,
        };
        let found = self.certain.sign().or(self.possible.sign());
        found.filter(|_| is_wrong || (has_effect && is_missing))
    }
}

/// Compares the regulations of one target with its update function. `used_states` are the states in
/// which each term is used.
///
/// A problem is only reported when no uninterpreted functions meet the requirement: otherwise, the
/// regulation restricts which functions are possible. Regulations that use something that is not in
/// the model are left out.
pub(super) fn validate_regulations(
    regulations: &[&Regulation],
    function: &UpdateFunction,
    used_states: &[StateSet],
    manager: &mut StateSetManager<'_>,
    issues: &mut Vec<ValidationIssue>,
) -> Result<(), Interrupted> {
    let selected = find_selected(function, used_states, manager)?;
    for regulation in regulations {
        let Some(max_level) = manager.max_level(regulation.source()) else {
            continue;
        };
        let effects = find_effects(&selected, regulation.source(), max_level, manager)?;
        let (sign, essentiality) = (regulation.sign(), regulation.essentiality());
        if effects.contradict_essentiality(essentiality) {
            issues.push(ValidationIssue::IncorrectEssentiality {
                source_name: regulation.source().clone(),
                target: regulation.target().clone(),
                is_essential: essentiality == Essentiality::Essential,
            });
        }
        if let Some(found) = effects.contradict_sign(sign, essentiality) {
            issues.push(ValidationIssue::IncorrectSign {
                source_name: regulation.source().clone(),
                target: regulation.target().clone(),
                expected: sign,
                found,
            });
        }
    }
    Ok(())
}

/// Whether some simple functions in place of the uninterpreted ones meet the requirements of all
/// regulations of one target. If not, it is still possible that other functions do.
///
/// The manager must be new.
pub(super) fn can_be_met(
    regulations: &[&Regulation],
    function: &UpdateFunction,
    manager: &mut StateSetManager<'_>,
) -> Result<bool, Interrupted> {
    manager.use_simple_functions(function)?;
    let mut used_states = Vec::new();
    let mut covered = StateSet::empty();
    for term in function.terms() {
        let holds = manager.satisfying(term.condition())?;
        used_states.push(manager.difference(&holds, &covered)?);
        covered = manager.union(&covered, &holds)?;
    }
    let selected = find_selected(function, &used_states, manager)?;
    let mut possible = StateSet::full();
    for regulation in regulations {
        let source = regulation.source();
        let Some(max_level) = manager.max_level(source) else {
            continue;
        };
        let [mut increases, mut decreases] = [StateSet::empty(), StateSet::empty()];
        for_each_increase(
            &selected,
            source,
            max_level,
            manager,
            |manager, before, after| {
                let increase = manager.difference(after, before)?;
                increases = manager.union(&increases, &increase)?;
                let decrease = manager.difference(before, after)?;
                decreases = manager.union(&decreases, &decrease)?;
                Ok(ControlFlow::Continue(()))
            },
        )?;
        let increases = manager.for_any_state(&increases)?;
        let decreases = manager.for_any_state(&decreases)?;
        let has_effect = manager.union(&increases, &decreases)?;
        let has_sign = match regulation.sign() {
            Sign::Positive => decreases.complement(),
            Sign::Negative => increases.complement(),
            Sign::Dual => {
                let is_dual = manager.intersection(&increases, &decreases)?;
                manager.union(&is_dual, &has_effect.complement())?
            }
            Sign::Unrestricted => StateSet::full(),
        };
        let has_essentiality = match regulation.essentiality() {
            Essentiality::Essential => has_effect,
            Essentiality::Inessential => has_effect.complement(),
            Essentiality::Unrestricted => StateSet::full(),
        };
        possible = manager.intersection(&possible, &has_sign)?;
        possible = manager.intersection(&possible, &has_essentiality)?;
        if possible.is_empty() {
            return Ok(false);
        }
    }
    Ok(true)
}

/// For each level that the function selects, except for the lowest one, the states in which it
/// selects this level or a higher one.
fn find_selected(
    function: &UpdateFunction,
    used_states: &[StateSet],
    manager: &mut StateSetManager<'_>,
) -> Result<Vec<StateSet>, Interrupted> {
    let mut by_level: BTreeMap<Level, StateSet> = BTreeMap::new();
    let mut covered = StateSet::empty();
    for (term, used) in function.terms().iter().zip(used_states) {
        if used.is_empty() {
            continue;
        }
        covered = manager.union(&covered, used)?;
        let same_level = match by_level.get(&term.level()) {
            Some(others) => manager.union(others, used)?,
            None => used.clone(),
        };
        by_level.insert(term.level(), same_level);
    }
    let default = covered.complement();
    let default = match by_level.get(&function.default_level()) {
        Some(others) => manager.union(others, &default)?,
        None => default,
    };
    by_level.insert(function.default_level(), default);

    let mut result: Vec<StateSet> = Vec::new();
    for states in by_level.values().skip(1).rev() {
        let states = match result.last() {
            Some(higher) => manager.union(higher, states)?,
            None => states.clone(),
        };
        result.push(states);
    }
    Ok(result)
}

/// Compares the function before and after the level of `source` increases by one, for all of its
/// levels up to `max_level`. `compare` gets the states in which one of the levels is selected.
fn for_each_increase<'a>(
    selected: &[StateSet],
    source: &VariableName,
    max_level: Level,
    manager: &mut StateSetManager<'a>,
    mut compare: impl FnMut(
        &mut StateSetManager<'a>,
        &StateSet,
        &StateSet,
    ) -> Result<ControlFlow<()>, Interrupted>,
) -> Result<(), Interrupted> {
    for states in selected {
        for level in max_level.up_from_one() {
            let before = manager.with_level(states, source, Level::new(level.value() - 1))?;
            let after = manager.with_level(states, source, level)?;
            if compare(manager, &before, &after)?.is_break() {
                return Ok(());
            }
        }
    }
    Ok(())
}

/// The effect of increasing the level of `source` by one. `max_level` is its maximum level.
fn find_effects(
    selected: &[StateSet],
    source: &VariableName,
    max_level: Level,
    manager: &mut StateSetManager<'_>,
) -> Result<Effects, Interrupted> {
    let is_known = !manager.has_unknown();
    // Another level of the source can change the results of the calls that use it, but not the others.
    let [changing, fixed] = manager.split_unknown(source);
    let mut possible = Effect::default();
    let [mut increases, mut decreases] = [StateSet::empty(), StateSet::empty()];
    for_each_increase(
        selected,
        source,
        max_level,
        manager,
        |manager, before, after| {
            let always_before = manager.for_all(before, &changing)?;
            let always_after = manager.for_all(after, &changing)?;
            let ever_before = manager.for_any(before, &changing)?;
            let ever_after = manager.for_any(after, &changing)?;
            possible.increases |= !manager.is_subset(&ever_after, &always_before)?;
            possible.decreases |= !manager.is_subset(&ever_before, &always_after)?;
            if !is_known {
                let increase = manager.difference(&always_after, &ever_before)?;
                increases = manager.union(&increases, &increase)?;
                let decrease = manager.difference(&always_before, &ever_after)?;
                decreases = manager.union(&decreases, &decrease)?;
            } else if possible.increases && possible.decreases {
                // Nothing else can be found.
                return Ok(ControlFlow::Break(()));
            }
            Ok(ControlFlow::Continue(()))
        },
    )?;
    if is_known {
        return Ok(Effects {
            certain: possible,
            possible,
            is_certain: possible.sign().is_some(),
        });
    }
    let changes = manager.union(&increases, &decreases)?;
    Ok(Effects {
        certain: Effect {
            increases: !manager.for_all(&increases, &fixed)?.is_empty(),
            decreases: !manager.for_all(&decreases, &fixed)?.is_empty(),
        },
        possible,
        is_certain: !manager.for_all(&changes, &fixed)?.is_empty(),
    })
}
