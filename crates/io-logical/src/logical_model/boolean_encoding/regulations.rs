//! The regulations between the Boolean variables of the encoded model.

use super::names::Names;
use crate::{Essentiality, LevelExpression, LogicalModel, Regulation, Sign, Variable};
use std::collections::HashSet;

/// Creates the regulations of the encoded model.
pub(super) fn encode_regulations(model: &LogicalModel, names: &Names<'_>) -> Vec<Regulation> {
    let mut result = Vec::new();
    let mut complete = HashSet::new();
    for regulation in model.regulations() {
        if regulation.source() == regulation.target() {
            complete.insert(regulation.source());
        }
        encode_regulation(regulation, names, &mut result);
    }
    for variable in model.variables() {
        if names.variables.contains_key(variable.name()) && !complete.contains(variable.name()) {
            encode_own_levels(variable, names, &mut result);
        }
    }
    result
}

fn encode_regulation(regulation: &Regulation, names: &Names<'_>, result: &mut Vec<Regulation>) {
    let (source, target) = (regulation.source(), regulation.target());
    let bits = |name| names.variables.get(name).map(Vec::as_slice);
    let (sources, targets) = match (bits(source), bits(target)) {
        (None, None) => {
            // Both variables are Boolean, so the regulation has the same meaning.
            result.push(regulation.clone());
            return;
        }
        (sources, targets) => (
            sources.unwrap_or(std::slice::from_ref(source)),
            targets.unwrap_or(std::slice::from_ref(target)),
        ),
    };
    let is_inessential = regulation.essentiality() == Essentiality::Inessential;
    let is_essential = regulation.essentiality() == Essentiality::Essential;
    // A dual effect of all levels together can be a different one for each new variable.
    let sign = match regulation.sign() {
        Sign::Dual => Sign::Unrestricted,
        sign => sign,
    };
    for (target_index, new_target) in targets.iter().enumerate() {
        for (source_index, new_source) in sources.iter().enumerate() {
            let is_own =
                source == target && uses_own_level(source_index, target_index, targets.len());
            let (sign, essentiality) = if is_own {
                // The new variable also depends on the source because of the encoding, which is a
                // positive effect.
                let is_positive = is_inessential || sign == Sign::Positive;
                let sign = if is_positive {
                    Sign::Positive
                } else {
                    Sign::Unrestricted
                };
                (sign, Essentiality::Unrestricted)
            } else if is_inessential {
                (sign, Essentiality::Inessential)
            } else if is_essential && targets.len() == 1 && source_index == 0 {
                // The function is the same for the level 0 and all others if it does not depend on
                // the first variable. It would then be constant.
                (sign, Essentiality::Essential)
            } else {
                (sign, Essentiality::Unrestricted)
            };
            let regulation = Regulation::new(new_source.clone(), new_target.clone());
            result.push(regulation.with_sign(sign).with_essentiality(essentiality));
        }
    }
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
    let is_input = variable.is_input();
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
            let regulation = if is_input {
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
