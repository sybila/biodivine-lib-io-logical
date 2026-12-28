use super::random::Random;
use super::{at_least, call, equal, evaluate, function, function_name, model, name, states};
use crate::ComparisonOperator::GreaterOrEqual;
use crate::{
    Condition, Essentiality, Level, LevelExpression, LogicalModel, Regulation, Severity, Sign,
    UpdateFunction, ValidationIssue,
};

/// The messages of all problems of the model.
fn problems(model: &LogicalModel) -> Vec<String> {
    let issues = model.validate().expect("not cancelled");
    issues.iter().map(ToString::to_string).collect()
}

/// The codes of the problems of a variable `y` with the given terms. The model also has the Boolean
/// variables `a` and `b`, and the variable `x` with three levels.
fn term_codes(terms: &[(u32, Condition)]) -> Vec<&'static str> {
    let y = Some(function(terms, 0));
    let model = model(&[("a", 1, None), ("b", 1, None), ("x", 2, None), ("y", 2, y)]);
    let issues = model.validate().expect("not cancelled");
    for issue in &issues {
        assert_eq!(issue.variable(), &name("y"));
        assert_eq!(issue.severity(), Severity::Warning);
    }
    issues.iter().map(ValidationIssue::code).collect()
}

#[test]
fn a_correct_model_has_no_problems() {
    let y = function(&[(2, at_least("x", 1)), (1, equal("x", 0))], 0);
    let mut model = model(&[("x", 1, None), ("y", 2, Some(y))]);
    let regulation = Regulation::new(name("x"), name("y")).with_threshold(Level::ONE);
    model.add_regulation(regulation).unwrap();
    assert_eq!(model.validate(), Ok(vec![]));
}

#[test]
fn missing_variables_are_reported() {
    let y = function(
        &[
            (1, Condition::or([at_least("u", 1), !at_least("v", 1)])),
            (0, call("f", &[at_least("u", 1)])),
        ],
        0,
    );
    let mut model = model(&[("x", 1, None), ("y", 1, Some(y))]);
    let regulation = Regulation::new(name("x"), name("y"));
    model.add_regulation(regulation).unwrap();
    // This makes the regulation invalid, and creates a second variable `y`.
    *model.find_variable_mut(&name("x")).unwrap() = crate::Variable::new(name("y"));
    assert_eq!(
        problems(&model),
        [
            "there is more than one variable `y`",
            "the update function of `y` uses `u`, which is not in the model",
            "the update function of `y` uses `v`, which is not in the model",
            "the regulation of `y` by `x` uses a variable that is not in the model",
        ]
    );
    for issue in model.validate().unwrap() {
        assert_eq!(issue.severity(), Severity::Error);
        assert_eq!(issue.variable(), &name("y"));
    }
}

#[test]
fn a_threshold_can_become_too_high() {
    let mut model = model(&[("x", 2, None), ("y", 1, None)]);
    let regulation = Regulation::new(name("x"), name("y")).with_threshold(Level::new(2));
    model.add_regulation(regulation).unwrap();
    let variable = model.find_variable_mut(&name("x")).unwrap();
    variable.set_max_level(Level::ONE).unwrap();
    assert_eq!(
        problems(&model),
        ["the regulation of `y` by `x` has the threshold 2, but the maximum level of `x` is 1"]
    );
    assert_eq!(model.validate().unwrap()[0].code(), "threshold-too-high");
}

#[test]
fn terms_are_compared() {
    let [a, b] = [at_least("a", 1), at_least("b", 1)];
    let conflict = "conflicting-terms";
    let unreachable = "unreachable-term";
    assert_eq!(term_codes(&[(1, a.clone()), (2, b.clone())]), [conflict]);
    assert!(term_codes(&[(1, a.clone()), (1, b.clone())]).is_empty());
    assert!(term_codes(&[(1, a.clone()), (2, !a.clone())]).is_empty());
    assert_eq!(term_codes(&[(1, a.clone()), (1, a.clone())]), [unreachable]);
    assert_eq!(term_codes(&[(1, Condition::False)]), [unreachable]);
    assert_eq!(term_codes(&[(1, at_least("x", 3))]), [unreachable]);
    // The last term is covered by the first two together.
    let either = Condition::or([a.clone(), b.clone()]);
    assert_eq!(term_codes(&[(1, a), (1, b), (1, either)]), [unreachable]);
}

#[test]
fn messages_describe_the_terms() {
    let y = function(&[(1, at_least("x", 1)), (2, at_least("x", 2))], 0);
    let z = function(&[(1, Condition::True), (0, Condition::True)], 0);
    let model = model(&[("x", 2, None), ("y", 2, Some(y)), ("z", 1, Some(z))]);
    assert_eq!(
        problems(&model),
        [
            "term 2 of `y` is never used",
            "terms 1 and 2 of `y` have different levels, but both hold when `x` = 2",
            "term 2 of `z` is never used",
            "terms 1 and 2 of `z` have different levels, but both hold in every state",
        ]
    );
}

#[test]
fn calls_have_to_agree_with_the_declarations() {
    let [a, b] = [at_least("a", 1), at_least("b", 1)];
    let nested = call("f", &[call("g", &[]), a.clone()]);
    let first = Condition::or([nested, call("f", std::slice::from_ref(&a)), call("g", &[])]);
    let second = Condition::and([call("f", &[a]), call("h", &[b])]);
    let [first, second] = [first, second].map(|it| Some(UpdateFunction::boolean(it)));
    let mut model = model(&[("a", 1, first), ("b", 1, second)]);
    assert_eq!(model.functions().len(), 3);
    model.remove_function(&function_name("g"));
    assert_eq!(
        problems(&model),
        [
            "the update function of `a` uses the function `g`, which is not declared",
            "the update function of `a` uses the function `f` with the wrong number of arguments \
             (1 instead of 2)",
            "the update function of `b` uses the function `f` with the wrong number of arguments \
             (1 instead of 2)",
        ]
    );
    let issues = model.validate().unwrap();
    let codes = issues.iter().map(ValidationIssue::code);
    let expected = [
        "unknown-function",
        "wrong-argument-count",
        "wrong-argument-count",
    ];
    assert_eq!(codes.collect::<Vec<_>>(), expected);
    assert!(issues.iter().all(|it| it.severity() == Severity::Error));
}

#[test]
fn arguments_have_a_highest_level() {
    let compare = |expression| Condition::comparison(expression, GreaterOrEqual, Level::ONE);
    let call = |first: LevelExpression, second: LevelExpression| {
        LevelExpression::call(function_name("m"), [first, second])
    };
    let variable = |name: &str| LevelExpression::from(super::name(name));
    // The function `m` has three levels, and its second argument is Boolean.
    let valid = call(call(variable("x"), variable("a")), at_least("y", 2).into());
    let first = call(variable("y"), variable("a"));
    let second = call(variable("a"), valid.clone());
    let function = Condition::and([valid, first, second].map(compare));
    let model = model(&[
        ("a", 1, Some(UpdateFunction::boolean(function))),
        ("x", 2, None),
        ("y", 3, None),
    ]);
    assert_eq!(
        problems(&model),
        [
            "the update function of `a` uses the function `m` with a level up to 3 as argument 1, \
             but the declaration allows only 2",
            "the update function of `a` uses the function `m` with a level up to 2 as argument 2, \
             but the declaration allows only 1",
        ]
    );
    assert_eq!(
        model.validate().unwrap()[0].code(),
        "argument-level-too-high"
    );
}

#[test]
fn a_function_has_one_result_for_the_same_arguments() {
    let call = LevelExpression::call(function_name("m"), [name("x").into(), name("a").into()]);
    let function = UpdateFunction::from_expression(call, Level::new(2)).unwrap();
    let model = model(&[("a", 1, None), ("x", 2, Some(function))]);
    assert_eq!(problems(&model), [""; 0]);
}

#[test]
fn uninterpreted_functions_are_not_guessed() {
    let [a, f] = [at_least("a", 1), call("f", &[at_least("b", 1)])];
    assert!(term_codes(&[(1, f.clone())]).is_empty());
    assert_eq!(
        term_codes(&[(1, a.clone()), (2, f.clone())]),
        ["not-decidable"]
    );
    // Here, the value of the function does not matter.
    let without_a = Condition::and([f, !a.clone()]);
    assert_eq!(term_codes(&[(1, a), (1, without_a.clone())]), [""; 0]);
    let conflict = [(1, equal("x", 0)), (2, without_a)];
    assert_eq!(term_codes(&conflict), ["not-decidable"]);
    let y = Some(function(&conflict, 0));
    let model = model(&[("a", 1, None), ("b", 1, None), ("x", 2, None), ("y", 2, y)]);
    let message = "whether term 2 of `y` is compatible with the others depends on an \
                   uninterpreted function";
    assert_eq!(problems(&model), [message]);
}

/// A model with a function that depends on all combinations of the given number of variables.
fn parity(count: usize) -> LogicalModel {
    let names: Vec<String> = (0..count).map(|index| format!("x{index}")).collect();
    let xor = |a: Condition, b: Condition| {
        let first = Condition::and([a.clone(), !b.clone()]);
        Condition::or([first, Condition::and([!a, b])])
    };
    let odd = names
        .iter()
        .map(|name| at_least(name, 1))
        .reduce(xor)
        .unwrap();
    let mut variables: Vec<_> = names.iter().map(|name| (name.as_str(), 1, None)).collect();
    let even = !odd.clone();
    variables.push(("y", 2, Some(function(&[(1, odd), (2, even)], 0))));
    model(&variables)
}

#[test]
fn large_analyses_are_limited() {
    let model = parity(6);
    assert!(problems(&model).is_empty());
    let issues = model.validate_with_limit(100).unwrap();
    let message = "the update function of `y` is too large to find all of its problems";
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].to_string(), message);
    assert_eq!(issues[0].code(), "analysis-too-large");
    assert_eq!(issues[0].variable(), &name("y"));
    assert_eq!(issues[0].severity(), Severity::Warning);
}

#[test]
fn the_default_limit_stops_a_function_that_grows_exponentially() {
    let names: Vec<String> = (0..60).map(|index| format!("x{index}")).collect();
    let mut variables: Vec<_> = names.iter().map(|name| (name.as_str(), 1, None)).collect();
    // The first term gives an order of variables that is not good for the second one.
    let all = Condition::and(names.iter().map(|it| at_least(it, 1)));
    let (first, second) = names.split_at(30);
    let pairs = first.iter().zip(second);
    let pairs = pairs.map(|(a, b)| Condition::and([at_least(a, 1), at_least(b, 1)]));
    let y = function(&[(1, all), (1, Condition::or(pairs))], 0);
    variables.push(("y", 1, Some(y)));
    let model = model(&variables);
    let issues = model.validate().unwrap();
    let codes: Vec<_> = issues.iter().map(ValidationIssue::code).collect();
    assert_eq!(codes, ["analysis-too-large"]);
}

#[test]
fn functions_with_many_variables_are_analyzed() {
    let names: Vec<String> = (0..2_000).map(|index| format!("x{index}")).collect();
    let mut variables: Vec<_> = names.iter().map(|name| (name.as_str(), 1, None)).collect();
    // The first term does not hold only when all variables are inactive.
    let any = Condition::or(names.iter().map(|it| at_least(it, 1)));
    let y = function(&[(1, any.clone()), (0, Condition::True), (0, !any)], 0);
    variables.push(("y", 1, Some(y)));
    assert_eq!(
        problems(&model(&variables)),
        [
            "terms 1 and 2 of `y` have different levels, but both hold when `x0` = 1",
            "term 3 of `y` is never used",
        ]
    );
}

#[test]
fn functions_with_many_levels_are_analyzed() {
    let mut model = model(&[("x", 100, None)]);
    model.turn_unknown_constants_into_inputs();
    let regulation = Regulation::new(name("x"), name("x"));
    let regulation = regulation.with_sign(Sign::Positive);
    let regulation = regulation.with_essentiality(Essentiality::Essential);
    model.add_regulation(regulation).unwrap();
    assert_eq!(problems(&model), [""; 0]);
}

#[test]
fn all_problems_of_a_regulation_are_reported() {
    let mut model = model(&[("x", 2, None), ("y", 1, None)]);
    let regulation = Regulation::new(name("x"), name("y")).with_threshold(Level::new(2));
    model.add_regulation(regulation).unwrap();
    let variable = model.find_variable_mut(&name("x")).unwrap();
    variable.set_max_level(Level::ONE).unwrap();
    *model.find_variable_mut(&name("y")).unwrap() = crate::Variable::new(name("z"));
    let issues = model.validate().unwrap();
    let codes: Vec<_> = issues.iter().map(ValidationIssue::code).collect();
    assert_eq!(codes, ["unknown-variable", "threshold-too-high"]);
}

#[test]
fn validation_can_be_cancelled() {
    let y = function(&[(1, Condition::True), (0, Condition::True)], 0);
    let model = model(&[("y", 1, Some(y))]);
    let trigger = cancel_this::CancelAtomic::new();
    trigger.cancel();
    let result = cancel_this::on_trigger(trigger.clone(), || model.validate());
    assert!(result.is_err());
    let result = cancel_this::on_trigger(trigger, || model.clone().make_terms_disjoint());
    assert!(result.is_err());
}

#[test]
fn the_analysis_agrees_with_all_states() {
    for seed in 0..500 {
        let model = Random::new(seed).model();
        let issues = model.validate().unwrap();
        let states = states(&model);
        for variable in model.variables() {
            let Some(function) = variable.update_function() else {
                continue;
            };
            let holds = |term: usize, state| evaluate(function.terms()[term].condition(), state);
            let is_used = |term: usize| {
                let used = |state| holds(term, state) && !(0..term).any(|it| holds(it, state));
                states.iter().any(used)
            };
            let mine = issues.iter().filter(|it| it.variable() == variable.name());
            for issue in mine {
                match issue {
                    ValidationIssue::UnreachableTerm { term, .. } => assert!(!is_used(*term)),
                    ValidationIssue::ConflictingTerms {
                        first,
                        second,
                        state,
                        ..
                    } => {
                        let is_same = |it: &&super::State| {
                            state.iter().all(|(name, level)| it[name] == *level)
                        };
                        for state in states.iter().filter(is_same) {
                            assert!(holds(*first, state) && holds(*second, state));
                        }
                    }
                    ValidationIssue::NotDecidable { .. } => {}
                    other => panic!("unexpected {other}"),
                }
            }
            // A problem is always found when no uninterpreted function is involved.
            let has_call = format!("{function:?}").contains("Call");
            for term in 0..function.terms().len() {
                let expected = ValidationIssue::UnreachableTerm {
                    variable: variable.name().clone(),
                    term,
                };
                assert!(has_call || is_used(term) || issues.contains(&expected));
                for first in 0..term {
                    let levels = [first, term].map(|it| function.terms()[it].level());
                    let both = states.iter().any(|it| holds(first, it) && holds(term, it));
                    let is_reported = issues.iter().any(|it| {
                        matches!(it, ValidationIssue::ConflictingTerms { variable: name, first: a, second: b, .. }
                            if name == variable.name() && (*a, *b) == (first, term))
                    });
                    let is_conflict = both && levels[0] != levels[1];
                    assert!(has_call || is_reported == is_conflict);
                }
            }
        }
    }
}
