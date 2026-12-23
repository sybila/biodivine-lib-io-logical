//! The regulations between the Boolean variables of the encoded model.

use super::names::Names;
use crate::{
    Essentiality, LevelExpression, LogicalModel, Regulation, Sign, Variable, VariableName,
};
use std::collections::{HashMap, HashSet};

/// All regulations with the same source and target.
struct Pair<'a> {
    source: &'a VariableName,
    target: &'a VariableName,
    regulations: Vec<&'a Regulation>,
}

/// Creates the regulations of the encoded model. `model` has a regulated variable without an update
/// function only if it is not replaced.
pub(super) fn encode_regulations(model: &LogicalModel, names: &Names<'_>) -> Vec<Regulation> {
    let mut result = Vec::new();
    let mut complete = HashSet::new();
    for pair in find_pairs(model) {
        if pair.source == pair.target {
            complete.insert(pair.source);
        }
        encode_pair(&pair, names, &mut result);
    }
    for variable in model.variables() {
        if names.variables.contains_key(variable.name()) && !complete.contains(variable.name()) {
            encode_own_levels(variable, names, &mut result);
        }
    }
    result
}

/// The regulations of the model, in the order of the first one with each source and target.
fn find_pairs(model: &LogicalModel) -> Vec<Pair<'_>> {
    let mut pairs: Vec<Pair<'_>> = Vec::new();
    let mut positions = HashMap::new();
    for regulation in model.regulations() {
        let (source, target) = (regulation.source(), regulation.target());
        let position = *positions.entry((source, target)).or_insert(pairs.len());
        if position == pairs.len() {
            pairs.push(Pair {
                source,
                target,
                regulations: Vec::new(),
            });
        }
        pairs[position].regulations.push(regulation);
    }
    pairs
}

fn encode_pair(pair: &Pair<'_>, names: &Names<'_>, result: &mut Vec<Regulation>) {
    let bits = |name| names.variables.get(name).map(Vec::as_slice);
    let (sources, targets) = match (bits(pair.source), bits(pair.target)) {
        (None, None) => {
            // The regulations are between Boolean variables, so they have the same meaning.
            result.extend(pair.regulations.iter().copied().cloned());
            return;
        }
        (sources, targets) => (
            sources.unwrap_or(std::slice::from_ref(pair.source)),
            targets.unwrap_or(std::slice::from_ref(pair.target)),
        ),
    };
    let is_essential = |it: &&Regulation| it.essentiality() == Essentiality::Essential;
    let is_essential = targets.len() == 1 && pair.regulations.iter().any(is_essential);
    for (target_index, target) in targets.iter().enumerate() {
        for (source_index, source) in sources.iter().enumerate() {
            // The new variable for the level `k` decides if the level of the source is below `k`, or
            // `k` or any higher one. So the regulations with a lower threshold have no effect.
            let is_relevant = |it: &&&Regulation| {
                it.effective_threshold().is_none_or(|threshold| {
                    usize::try_from(threshold.value()).is_ok_and(|it| it > source_index)
                })
            };
            let relevant = pair.regulations.iter().filter(is_relevant);
            let relevant: Vec<&Regulation> = relevant.copied().collect();
            let is_own = pair.source == pair.target
                && uses_own_level(source_index, target_index, targets.len());
            if relevant.is_empty() && !is_own {
                continue;
            }
            let (mut sign, mut essentiality) = merge(&relevant);
            if is_own {
                // The new variable also depends on the source because of the encoding.
                sign = match essentiality {
                    Essentiality::Inessential => Sign::Positive,
                    _ if relevant.is_empty() || sign == Sign::Positive => Sign::Positive,
                    _ => Sign::Unrestricted,
                };
                essentiality = Essentiality::Unrestricted;
            } else if is_essential && source_index == 0 {
                // The function is the same for the level 0 and all others if it does not depend on
                // the first variable. It would then be constant.
                essentiality = Essentiality::Essential;
            }
            let regulation = Regulation::new(source.clone(), target.clone());
            result.push(regulation.with_sign(sign).with_essentiality(essentiality));
        }
    }
}

/// What several regulations say together about one of the new variables of their source.
fn merge(regulations: &[&Regulation]) -> (Sign, Essentiality) {
    let is_inessential = |it: &&&Regulation| it.essentiality() == Essentiality::Inessential;
    let all_inessential = regulations.iter().all(|it| is_inessential(&it));
    let mut signs = regulations
        .iter()
        .filter(|it| all_inessential || !is_inessential(it))
        .map(|it| it.sign());
    let sign = signs.next().unwrap_or_default();
    // A dual effect of all levels together can be a different one for each new variable.
    let sign = if sign == Sign::Dual || signs.any(|it| it != sign) {
        Sign::Unrestricted
    } else {
        sign
    };
    let essentiality = if all_inessential && !regulations.is_empty() {
        Essentiality::Inessential
    } else {
        Essentiality::Unrestricted
    };
    (sign, essentiality)
}

/// Whether the update function of one of the new variables uses another one of the same original
/// variable only because of the encoding. `count` is the number of new variables.
fn uses_own_level(source_index: usize, target_index: usize, count: usize) -> bool {
    let keeps_level = target_index + 1 < count;
    source_index < target_index || (keeps_level && source_index <= target_index + 1)
}

/// Creates the regulations between the new variables of a variable that has no regulation of its
/// own level.
fn encode_own_levels(variable: &Variable, names: &Names<'_>, result: &mut Vec<Regulation>) {
    let bits = &names.variables[variable.name()];
    let mut uses_itself = false;
    if let Some(function) = variable.update_function() {
        for term in function.terms() {
            term.condition().visit(&mut |it| {
                uses_itself |= matches!(it, LevelExpression::Variable(it) if it == variable.name());
            });
        }
    }
    for (target_index, target) in bits.iter().enumerate() {
        for (source_index, source) in bits.iter().enumerate() {
            let regulation = Regulation::new(source.clone(), target.clone());
            let regulation = if variable.update_function().is_none() {
                // The functions of an input keep its level.
                if source_index > target_index {
                    continue;
                }
                let regulation = regulation.with_sign(Sign::Positive);
                regulation.with_essentiality(Essentiality::Essential)
            } else if !uses_own_level(source_index, target_index, bits.len()) {
                continue;
            } else if uses_itself {
                // Nothing is known about the effect, because the regulation is missing.
                regulation
            } else {
                regulation.with_sign(Sign::Positive)
            };
            result.push(regulation);
        }
    }
}
