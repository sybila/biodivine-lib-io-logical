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

/// The effect of increasing each source by one level, for each target.
pub(super) fn effects(model: &LogicalModel) -> BTreeMap<(VariableName, VariableName), Effect> {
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
                let key = (source.name().clone(), target.name().clone());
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
    for ((source, target), effect) in effects(&encoded) {
        if encoded.find_variable(&target).unwrap().is_input() {
            continue;
        }
        match encoded.find_regulation(&source, &target) {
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
        let mut model = Random::new(seed).model();
        for ((source, target), effect) in effects(&model) {
            if model.find_variable(&target).unwrap().is_input() {
                continue;
            }
            let regulation = effect.describe(Regulation::new(source, target));
            model.add_regulation(regulation).unwrap();
        }
        count += check_regulations(&model);
    }
    assert!(count > 1000, "only {count} regulations have a requirement");
}

#[test]
fn regulations_between_boolean_variables_are_not_changed() {
    let mut model = model(&[("a", 1, None), ("b", 1, None), ("x", 2, None)]);
    let regulation = Regulation::new(name("a"), name("b"))
        .with_sign(Sign::Dual)
        .with_essentiality(Essentiality::Essential);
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
