use super::random::Random;
use super::{at_least, call, equal, evaluate, function, model, selected, states};
use crate::{Condition, Term, Variable};

#[test]
fn the_behavior_is_the_same_and_terms_do_not_overlap() {
    for seed in 0..500 {
        let original = Random::new(seed).model();
        let mut disjoint = original.clone();
        disjoint.make_terms_disjoint().unwrap();
        for state in states(&original) {
            for (before, after) in original.variables().iter().zip(disjoint.variables()) {
                assert_eq!(selected(before, &state), selected(after, &state));
                let terms = after
                    .update_function()
                    .into_iter()
                    .flat_map(|it| it.terms());
                let holds = |term: &&Term| evaluate(term.condition(), &state);
                assert!(terms.filter(holds).count() <= 1);
            }
        }
    }
}

#[test]
fn only_the_necessary_negations_are_added() {
    let disjoint = |terms: &[(u32, Condition)]| {
        let mut model = model(&[("x", 2, None), ("y", 2, Some(function(terms, 0)))]);
        model.make_terms_disjoint().unwrap();
        let function = model.variables().iter().find_map(Variable::update_function);
        let conditions = function
            .unwrap()
            .terms()
            .iter()
            .map(|it| it.condition().clone());
        conditions.collect::<Vec<_>>()
    };
    let [zero, one, two] = [equal("x", 0), equal("x", 1), equal("x", 2)];
    assert_eq!(
        disjoint(&[(1, zero.clone()), (2, one.clone())]),
        [zero.clone(), one]
    );
    let high = at_least("x", 1);
    assert_eq!(
        disjoint(&[(1, zero.clone()), (1, two.clone()), (2, high.clone())]),
        [zero.clone(), two.clone(), Condition::and([high, !two])]
    );
    // The value of an uninterpreted function is not known.
    let unknown = call("f", &[]);
    assert_eq!(
        disjoint(&[(1, zero.clone()), (2, unknown.clone())]),
        [zero.clone(), Condition::and([unknown, !zero])]
    );
}

#[test]
fn terms_that_are_never_used_are_removed() {
    let [low, high] = [at_least("x", 1), at_least("x", 2)];
    let terms = [(1, low.clone()), (2, high), (2, Condition::True)];
    let mut model = model(&[("x", 2, None), ("y", 2, Some(function(&terms, 0)))]);
    model.make_terms_disjoint().unwrap();
    let rest = Condition::and([Condition::True, !low.clone()]);
    let expected = function(&[(1, low), (2, rest)], 0);
    assert_eq!(model.variables()[1].update_function(), Some(&expected));
}

#[test]
fn all_terms_are_changed_when_the_analysis_is_too_large() {
    let [zero, one] = [equal("x", 0), equal("x", 1)];
    let y = function(&[(1, zero.clone()), (2, one.clone())], 0);
    let mut model = model(&[("x", 2, None), ("y", 2, Some(y))]);
    model.make_terms_disjoint_with_limit(1).unwrap();
    let expected = function(&[(1, zero.clone()), (2, Condition::and([one, !zero]))], 0);
    assert_eq!(model.variables()[1].update_function(), Some(&expected));
}
