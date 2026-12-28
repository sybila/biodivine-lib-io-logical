//! Tests that compare regulations with the update functions.

use super::encoded_regulations::{Effect, effects};
use super::random::Random;
use super::{at_least, call, function, model, name};
use crate::{
    Condition, Essentiality, Level, LogicalModel, Regulation, Severity, Sign, ValidationIssue,
    VariableName,
};
use std::collections::BTreeMap;

const SIGNS: [Sign; 4] = [
    Sign::Positive,
    Sign::Negative,
    Sign::Dual,
    Sign::Unrestricted,
];

const ESSENTIALITIES: [Essentiality; 3] = [
    Essentiality::Essential,
    Essentiality::Inessential,
    Essentiality::Unrestricted,
];

/// The problems of regulations of the variable `y`.
fn problems(terms: &[(u32, Condition)], regulations: &[Regulation]) -> Vec<String> {
    let y = Some(function(terms, 0));
    let mut model = model(&[("a", 1, None), ("b", 1, None), ("x", 2, None), ("y", 2, y)]);
    for regulation in regulations {
        model.add_regulation(regulation.clone()).unwrap();
    }
    let issues = model.validate().unwrap();
    for issue in &issues {
        assert_eq!(issue.variable(), &name("y"));
        assert_eq!(issue.severity(), Severity::Warning);
    }
    issues.iter().map(ToString::to_string).collect()
}

fn regulation(source: &str, sign: Sign, essentiality: Essentiality) -> Regulation {
    let regulation = Regulation::new(name(source), name("y"));
    regulation.with_sign(sign).with_essentiality(essentiality)
}

#[test]
fn messages_describe_the_problem() {
    let function = [(1, Condition::and([at_least("a", 1), !at_least("x", 2)]))];
    let regulations = [
        regulation("a", Sign::Negative, Essentiality::Inessential),
        regulation("b", Sign::Dual, Essentiality::Essential),
        regulation("x", Sign::Dual, Essentiality::Essential).with_threshold(Level::ONE),
        regulation("x", Sign::Dual, Essentiality::Essential).with_threshold(Level::new(2)),
    ];
    assert_eq!(
        problems(&function, &regulations),
        [
            "the regulation of `y` by `a` is inessential, but it has an effect in the update function",
            "the regulation of `y` by `a` is negative, but its effect in the update function is positive",
            "the regulation of `y` by `b` is essential, but it has no effect in the update function",
            "the regulation of `y` by `x` with the threshold 1 is essential, but it has no effect in the \
             update function",
            "the regulation of `y` by `x` with the threshold 2 is dual, but its effect in the update \
             function is negative",
        ]
    );
}

#[test]
fn functions_that_are_not_known_have_no_problems() {
    let all = [regulation("a", Sign::Negative, Essentiality::Inessential)];
    let partial = Condition::and([at_least("a", 1), call("f", &[at_least("b", 1)])]);
    assert_eq!(problems(&[(1, partial)], &all), [""; 0]);
    let mut model = model(&[("a", 1, None), ("y", 1, None)]);
    model.add_regulation(all[0].clone()).unwrap();
    assert_eq!(model.validate(), Ok(vec![]));
}

/// Checks that a problem is reported exactly when the regulation does not have the given effect.
fn check(model: &LogicalModel, regulation: &Regulation, effect: Effect) {
    let mut model = model.clone();
    model.add_regulation(regulation.clone()).unwrap();
    let issues = model.validate().unwrap();
    let codes: Vec<&str> = issues
        .iter()
        .filter(|it| it.variable() == regulation.target())
        .map(ValidationIssue::code)
        .filter(|it| it.starts_with("incorrect"))
        .collect();
    assert_eq!(
        codes.is_empty(),
        effect.meets(regulation),
        "{codes:?} for {regulation:?} in {model:#?}"
    );
}

#[test]
fn the_result_agrees_with_all_states() {
    let mut count = 0;
    for seed in 0..60 {
        let model = Random::new(seed).model();
        let mut merged: BTreeMap<(VariableName, VariableName), Effect> = BTreeMap::new();
        for ((source, target, threshold), effect) in effects(&model) {
            let function = model.find_variable(&target).unwrap().update_function();
            if format!("{function:?}").contains("Call") {
                continue;
            }
            count += 1;
            let merged = merged.entry((source.clone(), target.clone())).or_default();
            merged.increases |= effect.increases;
            merged.decreases |= effect.decreases;
            for (sign, essentiality) in requirements() {
                let regulation = Regulation::new(source.clone(), target.clone());
                let regulation = regulation.with_threshold(threshold).with_sign(sign);
                check(&model, &regulation.with_essentiality(essentiality), effect);
            }
        }
        for ((source, target), effect) in merged {
            for (sign, essentiality) in requirements() {
                let regulation = Regulation::new(source.clone(), target.clone()).with_sign(sign);
                check(&model, &regulation.with_essentiality(essentiality), effect);
            }
        }
    }
    assert!(count > 100, "only {count} regulations were compared");
}

fn requirements() -> impl Iterator<Item = (Sign, Essentiality)> {
    SIGNS
        .into_iter()
        .flat_map(|sign| ESSENTIALITIES.map(|it| (sign, it)))
}
