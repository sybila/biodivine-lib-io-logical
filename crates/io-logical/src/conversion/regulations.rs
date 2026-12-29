use crate::conversion::log::Log;
use crate::{Essentiality, LogicalModel, Regulation, Sign, VariableName};
use std::collections::{HashMap, HashSet};

/// Merges the regulations with the same source and target, at the position of the first one. Formats can
/// have several of them, but the common model cannot. The result has the annotations of all.
///
/// The sign of a positive and a negative regulation together is [`Sign::Dual`].
pub(crate) fn merge_regulations(regulations: &[Regulation], log: &mut Log) -> Vec<Regulation> {
    let mut result: Vec<Regulation> = Vec::new();
    let mut positions = HashMap::new();
    let mut merged = HashSet::new();
    for regulation in regulations {
        let pair = (regulation.source(), regulation.target());
        let position = *positions.entry(pair).or_insert(result.len());
        let Some(first) = result.get_mut(position) else {
            result.push(regulation.clone());
            continue;
        };
        *first = first
            .clone()
            .with_sign(merge_signs(first.sign(), regulation.sign()));
        let essentiality = merge_essentiality(first.essentiality(), regulation.essentiality());
        *first = first.clone().with_essentiality(essentiality);
        let merged_annotations = first.annotations_mut();
        let annotations = regulation.annotations().clone();
        merged_annotations.links.extend(annotations.links);
        merged_annotations.notes.extend(annotations.notes);
        merged_annotations.properties.extend(annotations.properties);
        if merged.insert(pair) {
            let source = regulation.source();
            let message = format!("several regulations by `{source}` are one regulation");
            log.report("regulations-merged", Some(regulation.target()), message);
        }
    }
    result
}

/// The sign of two regulations together.
pub(crate) fn merge_signs(first: Sign, second: Sign) -> Sign {
    match (first, second) {
        (Sign::Unrestricted, _) | (_, Sign::Unrestricted) => Sign::Unrestricted,
        _ if first == second => first,
        _ => Sign::Dual,
    }
}

/// The essentiality of two regulations together.
fn merge_essentiality(first: Essentiality, second: Essentiality) -> Essentiality {
    match (first, second) {
        _ if first == second => first,
        (Essentiality::Essential, _) | (_, Essentiality::Essential) => Essentiality::Essential,
        _ => Essentiality::Unrestricted,
    }
}

/// Adds a regulation for each variable that is used in an update function without one.
pub(crate) fn add_missing_regulations(
    model: &LogicalModel,
    mut regulations: Vec<Regulation>,
    log: &mut Log,
) -> Vec<Regulation> {
    let mut known: HashSet<(VariableName, VariableName)> = HashSet::new();
    for regulation in &regulations {
        known.insert((regulation.source().clone(), regulation.target().clone()));
    }
    for variable in model.variables() {
        let mut used = Vec::new();
        for term in variable
            .update_function()
            .into_iter()
            .flat_map(|it| it.terms())
        {
            term.condition().find_variables(&mut used);
        }
        let mut sources = Vec::new();
        for source in used {
            if known.insert((source.clone(), variable.name().clone())) {
                sources.push(format!("`{source}`"));
                regulations.push(Regulation::new(source.clone(), variable.name().clone()));
            }
        }
        if !sources.is_empty() {
            let sources = sources.join(", ");
            let message = format!("the update function uses {sources} without a regulation");
            log.report("regulations-added", Some(variable.name()), message);
        }
    }
    regulations
}
