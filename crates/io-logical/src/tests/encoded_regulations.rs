//! Tests of the regulations in the Boolean encoding.

use super::random::Random;
use super::{State, model, name, selected, states};
use crate::{Essentiality, Level, LogicalModel, Regulation, Sign, VariableName};
use std::collections::BTreeMap;

/// How the next level of a variable changes when the level of another one increases by one.
#[derive(Default, Clone, Copy)]
pub(super) struct Effect {
    pub(super) increases: bool,
    pub(super) decreases: bool,
}

impl Effect {
    /// The strongest requirements that this effect meets.
    fn describe(self, regulation: Regulation) -> Regulation {
        let (sign, essentiality) = match (self.increases, self.decreases) {
            (true, true) => (Sign::Dual, Essentiality::Essential),
            (true, false) => (Sign::Positive, Essentiality::Essential),
            (false, true) => (Sign::Negative, Essentiality::Essential),
            (false, false) => (Sign::Negative, Essentiality::Inessential),
        };
        regulation.with_sign(sign).with_essentiality(essentiality)
    }

    pub(super) fn meets(self, regulation: &Regulation) -> bool {
        let is_essential = self.increases || self.decreases;
        let sign = match regulation.sign() {
            Sign::Positive => !self.decreases,
            Sign::Negative => !self.increases,
            Sign::Dual => !is_essential || (self.increases && self.decreases),
            Sign::Unrestricted => true,
        };
        sign && match regulation.essentiality() {
            Essentiality::Essential => is_essential,
            Essentiality::Inessential => !is_essential,
            Essentiality::Unrestricted => true,
        }
    }
}

/// The effect of increasing each source from the level before the threshold, for each target.
pub(super) fn effects(
    model: &LogicalModel,
) -> BTreeMap<(VariableName, VariableName, Level), Effect> {
    let variables = model.variables();
    let states = states(model);
    let next = states.iter().map(|state| {
        let next = variables.iter().map(|it| selected(it, state));
        (state, next.collect::<Vec<_>>())
    });
    let next: BTreeMap<&State, Vec<Level>> = next.collect();
    let mut result = BTreeMap::new();
    for (state, low) in &next {
        for source in variables {
            let level = Level::new(state[source.name()].value() + 1);
            let mut increased = (*state).clone();
            increased.insert(source.name().clone(), level);
            let Some(high) = next.get(&increased) else {
                continue;
            };
            for ((target, low), high) in variables.iter().zip(low).zip(high) {
                let key = (source.name().clone(), target.name().clone(), level);
                let effect: &mut Effect = result.entry(key).or_default();
                effect.increases |= low < high;
                effect.decreases |= low > high;
            }
        }
    }
    result
}

/// Checks that the new regulations are correct when the original ones are. Returns how many have
/// some requirement.
fn check_regulations(model: &LogicalModel) -> usize {
    let encoded = model.boolean_encoding();
    let mut count = 0;
    for ((source, target, _), effect) in effects(&encoded) {
        if encoded.find_variable(&target).unwrap().is_input() {
            continue;
        }
        let mut regulations = encoded.regulations().iter();
        let regulation = regulations.find(|it| *it.source() == source && *it.target() == target);
        match regulation {
            Some(regulation) => {
                assert!(effect.meets(regulation), "{regulation:?} in {model:#?}");
                let plain = Regulation::new(source, target);
                count += usize::from(*regulation != plain);
            }
            None => assert!(
                !effect.increases && !effect.decreases,
                "{source} -> {target} is missing in {model:#?}"
            ),
        }
    }
    count
}

#[test]
fn regulations_are_correct_for_the_new_variables() {
    let mut count = 0;
    for seed in 0..150 {
        let model = Random::new(seed).model();
        let effects = effects(&model);
        let is_input = |target| model.find_variable(target).unwrap().is_input();

        let mut with_thresholds = model.clone();
        let mut merged: BTreeMap<_, Effect> = BTreeMap::new();
        for ((source, target, threshold), effect) in &effects {
            if is_input(target) {
                continue;
            }
            let regulation = Regulation::new(source.clone(), target.clone());
            let regulation = effect.describe(regulation.with_threshold(*threshold));
            with_thresholds.add_regulation(regulation).unwrap();
            let merged = merged.entry((source, target)).or_default();
            merged.increases |= effect.increases;
            merged.decreases |= effect.decreases;
        }
        let mut without_thresholds = model.clone();
        for ((source, target), effect) in merged {
            let regulation = Regulation::new(source.clone(), target.clone());
            let regulation = effect.describe(regulation);
            without_thresholds.add_regulation(regulation).unwrap();
        }
        count += check_regulations(&with_thresholds);
        count += check_regulations(&without_thresholds);
    }
    assert!(count > 1000, "only {count} regulations have a requirement");
}

#[test]
fn regulations_between_boolean_variables_are_not_changed() {
    let mut model = model(&[("a", 1, None), ("b", 1, None), ("x", 2, None)]);
    let regulation = Regulation::new(name("a"), name("b"))
        .with_sign(Sign::Dual)
        .with_essentiality(Essentiality::Essential)
        .with_threshold(Level::ONE);
    model.add_regulation(regulation.clone()).unwrap();
    assert_eq!(model.boolean_encoding().regulations()[0], regulation);
}

#[test]
fn the_levels_of_an_input_regulate_each_other() {
    let mut model = model(&[("a", 1, None), ("x", 2, None)]);
    model.turn_unknown_constants_into_inputs();
    let encoded = model.boolean_encoding();
    let positive = |source: &str, target: &str| {
        Regulation::new(name(source), name(target))
            .with_sign(Sign::Positive)
            .with_essentiality(Essentiality::Essential)
    };
    let expected = [("x_b1", "x_b1"), ("x_b1", "x_b2"), ("x_b2", "x_b2")];
    let expected = expected.map(|(source, target)| positive(source, target));
    assert_eq!(encoded.regulations(), expected);
}

#[test]
fn only_the_levels_up_to_a_threshold_are_regulators() {
    let mut model = model(&[("b", 1, None), ("x", 3, None)]);
    let regulation = Regulation::new(name("x"), name("b")).with_threshold(Level::new(2));
    model.add_regulation(regulation).unwrap();
    let encoded = model.boolean_encoding();
    let regulations = encoded.regulations().iter();
    let sources = regulations.filter(|it| *it.target() == name("b"));
    let sources: Vec<_> = sources.map(Regulation::source).collect();
    assert_eq!(sources, [&name("x_b1"), &name("x_b2")]);
}
