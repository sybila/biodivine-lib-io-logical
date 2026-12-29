//! Tests that compare regulations with the update functions.

use super::encoded_regulations::{Effect, effects};
use super::random::Random;
use super::{at_least, call, function, model, name};
use crate::ComparisonOperator::GreaterOrEqual;
use crate::{
    Condition, Essentiality, Level, LevelExpression, LogicalModel, Regulation, Severity, Sign,
    UpdateFunction, ValidationIssue,
};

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
        regulation("x", Sign::Dual, Essentiality::Essential),
    ];
    assert_eq!(
        problems(&function, &regulations),
        [
            "the regulation of `y` by `a` is inessential, but it has an effect in the update function",
            "the regulation of `y` by `a` is negative, but its effect in the update function is positive",
            "the regulation of `y` by `b` is essential, but it has no effect in the update function",
            "the regulation of `y` by `x` is dual, but its effect in the update function is negative",
        ]
    );
}

#[test]
fn partially_specified_functions_can_have_problems() {
    let [a, b, x] = [at_least("a", 1), at_least("b", 1), at_least("x", 1)];
    let f = |argument: &Condition| call("f", std::slice::from_ref(argument));
    let check = |condition: Condition, sign, essentiality, expected: &[&str]| {
        let regulation = regulation("x", sign, essentiality);
        assert_eq!(problems(&[(1, condition)], &[regulation]), expected);
    };
    let [none, essential, inessential] = [
        Essentiality::Unrestricted,
        Essentiality::Essential,
        Essentiality::Inessential,
    ];
    let no_effect =
        "the regulation of `y` by `x` is essential, but it has no effect in the update function";
    let always = Condition::or([a.clone(), !a.clone(), f(&x)]);
    check(always, Sign::Unrestricted, essential, &[no_effect]);
    let other = Condition::and([a.clone(), f(&b)]);
    check(other, Sign::Unrestricted, essential, &[no_effect]);

    // Only the states without `a` depend on the function.
    let partial = Condition::or([
        Condition::and([a.clone(), !x.clone()]),
        Condition::and([!a.clone(), f(&b)]),
    ]);
    let effect =
        "the regulation of `y` by `x` is inessential, but it has an effect in the update function";
    let negative = "the regulation of `y` by `x` is positive, but its effect in the update \
         function is negative";
    check(partial.clone(), Sign::Unrestricted, inessential, &[effect]);
    check(partial, Sign::Positive, none, &[negative]);

    // Without an effect, every sign is correct. An essential regulator must have one.
    let depends = Condition::and([!x.clone(), f(&b)]);
    check(depends.clone(), Sign::Positive, none, &[]);
    check(depends, Sign::Positive, essential, &[negative]);

    // The function can increase or decrease with its argument, or not use it.
    for sign in [Sign::Positive, Sign::Negative, Sign::Unrestricted] {
        for essentiality in ESSENTIALITIES {
            check(Condition::and([a.clone(), f(&x)]), sign, essentiality, &[]);
        }
    }
}

#[test]
fn requirements_that_can_be_met_are_not_reported() {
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
        for ((source, target), effect) in effects(&model) {
            let function = model.find_variable(&target).unwrap().update_function();
            if format!("{function:?}").contains("Call") {
                continue;
            }
            count += 1;
            for (sign, essentiality) in requirements() {
                let regulation = Regulation::new(source.clone(), target.clone()).with_sign(sign);
                check(&model, &regulation.with_essentiality(essentiality), effect);
            }
        }
    }
    assert!(count > 100, "only {count} regulations were compared");
}

/// Replaces the calls of the Boolean functions `f1` and `f2` by the functions with the given tables.
/// Each bit of a table is the result for one combination of arguments.
fn define(condition: &Condition, tables: [u32; 2]) -> Condition {
    condition.map_comparisons(&|expression, operator, level| {
        let LevelExpression::Call { arguments, .. } = expression else {
            return Condition::comparison(expression.clone(), operator, level);
        };
        let arguments = arguments.iter().map(|it| {
            let argument = Condition::comparison(it.clone(), GreaterOrEqual, Level::ONE);
            define(&argument, tables)
        });
        let arguments: Vec<_> = arguments.collect();
        let table = tables[arguments.len() - 1];
        let rows = (0..1_u32 << arguments.len()).filter(|row| table >> row & 1 == 1);
        Condition::or(rows.map(|row| {
            let values = arguments.iter().enumerate();
            Condition::and(values.map(|(index, argument)| {
                if row >> index & 1 == 1 {
                    argument.clone()
                } else {
                    !argument.clone()
                }
            }))
        }))
    })
}

#[test]
fn problems_do_not_depend_on_uninterpreted_functions() {
    let variables = [("a", 1, None), ("b", 1, None), ("x", 2, None)];
    let with_function = |terms: &[(u32, Condition)]| {
        let y = ("y", 2, Some(function(terms, 0)));
        let mut model = model(&[variables.as_slice(), &[y]].concat());
        model.turn_unknown_constants_into_inputs();
        model
    };
    let [mut warnings, mut infos, mut needless_infos] = [0; 3];
    for seed in 0..40 {
        let mut random = Random::new(seed);
        let terms = [2, 1].map(|level| (level, random.partial_condition(3)));
        let partial = with_function(&terms);
        if partial.functions().is_empty() {
            continue;
        }
        let tables = (0..4).flat_map(|first| (0..16).map(move |second| [first, second]));
        let effects: Vec<_> = tables
            .map(|tables| {
                let terms = terms
                    .clone()
                    .map(|(level, it)| (level, define(&it, tables)));
                effects(&with_function(&terms))
            })
            .collect();
        let mut check = |regulations: &[Regulation]| {
            let mut model = partial.clone();
            for regulation in regulations {
                model.add_regulation(regulation.clone()).unwrap();
            }
            let is_possible = effects.iter().any(|effects| {
                let mut regulations = regulations.iter();
                regulations.all(|it| {
                    let key = (it.source().clone(), it.target().clone());
                    effects[&key].meets(it)
                })
            });
            let issues = model.validate().unwrap();
            let has_warning = issues.iter().any(|it| it.code().starts_with("incorrect"));
            let has_info = issues
                .iter()
                .any(|it| it.code() == "regulations-not-decidable");
            assert!(!has_warning || !is_possible, "{issues:?} in {model:#?}");
            assert!(has_warning || has_info || is_possible, "{model:#?}");
            assert!(!has_warning || !has_info, "{issues:?} in {model:#?}");
            warnings += usize::from(has_warning);
            infos += usize::from(has_info);
            needless_infos += usize::from(has_info && is_possible);
        };
        let requirements: Vec<_> = requirements().collect();
        for source in ["a", "b", "x"] {
            for (sign, essentiality) in &requirements {
                check(&[regulation(source, *sign, *essentiality)]);
            }
        }
        for _ in 0..20 {
            check(&["a", "b", "x"].map(|source| {
                let (sign, essentiality) = random.choose(&requirements);
                regulation(source, *sign, *essentiality)
            }));
        }
    }
    assert!(warnings > 100, "only {warnings} problems were found");
    // Most of the requirements that are not decided cannot be met.
    assert!(
        needless_infos * 4 < infos,
        "{needless_infos} of {infos} are possible"
    );
}

#[test]
fn some_requirements_are_not_decidable() {
    let codes = |condition: &Condition, regulations: &[Regulation]| {
        let y = Some(UpdateFunction::boolean(condition.clone()));
        let mut model = model(&[("a", 1, None), ("b", 1, None), ("x", 2, None), ("y", 1, y)]);
        for regulation in regulations {
            model.add_regulation(regulation.clone()).unwrap();
        }
        let issues = model.validate().unwrap();
        let severities = issues.iter().map(ValidationIssue::severity);
        assert!(severities.eq(issues.iter().map(|_| Severity::Info)));
        issues.iter().map(ToString::to_string).collect::<Vec<_>>()
    };
    let essential = |source, sign| regulation(source, sign, Essentiality::Essential);
    let message = "it is not known if the uninterpreted functions of `y` can agree with all of \
                   its regulations";

    // A function of one Boolean argument cannot have both effects.
    let f = call("f", &[at_least("a", 1)]);
    assert_eq!(codes(&f, &[essential("a", Sign::Dual)]), [message]);
    assert_eq!(codes(&f, &[essential("a", Sign::Negative)]), [""; 0]);
    // Each requirement can be met, but not both: `f` is constant when `b` has no effect.
    let both = Condition::and([at_least("a", 1), call("f", &[at_least("b", 1)])]);
    let inessential = |source| regulation(source, Sign::Unrestricted, Essentiality::Inessential);
    let together = [inessential("a"), essential("b", Sign::Positive)];
    assert_eq!(codes(&both, &together[..1]), [""; 0]);
    assert_eq!(codes(&both, &together[1..]), [""; 0]);
    assert_eq!(codes(&both, &together), [message]);
}

#[test]
fn regulations_without_requirements_are_always_met() {
    let names = ["a", "b", "x"];
    let calls = [[0, 1, 2], [1, 2, 0], [2, 0, 1]].map(|order| {
        let arguments = order.map(|index| at_least(names[index], 1));
        call("f", &arguments)
    });
    let y = calls.into_iter().reduce(Condition::xor).unwrap();
    let y = Some(UpdateFunction::boolean(y));
    let mut model = model(&[("a", 1, None), ("b", 1, None), ("x", 1, None), ("y", 1, y)]);
    let limits = [10, 100, 1_000, 10_000, 100_000];
    let codes = |model: &LogicalModel, limit| {
        let issues = model.validate_with_limit(limit).unwrap();
        issues.iter().map(ValidationIssue::code).collect::<Vec<_>>()
    };
    model
        .add_regulation(regulation(
            "a",
            Sign::Unrestricted,
            Essentiality::Unrestricted,
        ))
        .unwrap();
    let without = limits.map(|limit| codes(&model, limit));
    assert_eq!(without[0], ["analysis-too-large"]);
    assert!(!without.concat().contains(&"regulations-not-decidable"));
    // With a requirement, the search for a function needs more steps.
    model
        .add_regulation(regulation("b", Sign::Positive, Essentiality::Unrestricted))
        .unwrap();
    let with = limits.map(|limit| codes(&model, limit));
    assert!(with.concat().contains(&"regulations-not-decidable"));
    assert_eq!(with[4], [""; 0]);
}

#[test]
fn unknown_functions_of_many_regulators_are_decided() {
    let names: Vec<String> = (0..20).map(|index| format!("x{index}")).collect();
    let variables = names.iter().map(|name| (name.as_str(), 2, None));
    let mut model = model(&variables.chain([("y", 2, None)]).collect::<Vec<_>>());
    for (index, source) in names.iter().enumerate() {
        let sign = [Sign::Positive, Sign::Negative][index % 2];
        let regulation = regulation(source, sign, Essentiality::Essential);
        model.add_regulation(regulation).unwrap();
    }
    model.turn_unknown_functions_into_symbols();
    assert_eq!(model.validate(), Ok(vec![]));
}

fn requirements() -> impl Iterator<Item = (Sign, Essentiality)> {
    SIGNS
        .into_iter()
        .flat_map(|sign| ESSENTIALITIES.map(|it| (sign, it)))
}
