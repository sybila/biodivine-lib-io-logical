//! Validation of a logical model: one test per problem class, each naming the affected
//! variable. The level-out-of-range class is tested in the unit tests of the `validation`
//! module, because the model's setters refuse such a model and a test-only constructor is the
//! one way to build it.

use biodivine_lib_io_logical::{
    AnalysisOptions, ComparisonOperator, Condition, Level, LogicalModel, Term, UpdateFunction,
    ValidationIssue, Variable, VariableName,
};

fn name(text: &str) -> VariableName {
    VariableName::new(text).unwrap()
}

/// A model with the Boolean variables `a` and `b` and the given update function for `b`.
fn model_with_b(a: &str, b: &str, max_b: u32, terms: Vec<Term>, default: u32) -> LogicalModel {
    let mut model = LogicalModel::new();
    model.add_variable(Variable::new(name(a))).unwrap();
    let mut b_variable = Variable::new(name(b));
    b_variable.set_max_level(Level::new(max_b)).unwrap();
    model.add_variable(b_variable).unwrap();
    model
        .set_update_function(
            &name(b),
            UpdateFunction::Specified {
                terms,
                default_level: Level::new(default),
            },
        )
        .unwrap();
    model
}

fn ge(variable: &str, level: u32) -> Condition {
    Condition::comparison(
        name(variable),
        ComparisonOperator::GreaterOrEqual,
        Level::new(level),
    )
}

#[test]
fn test_unknown_name_in_a_condition_names_the_affected_variable() {
    // The condition of `b`'s first term refers to `ghost`, which no variable defines.
    let model = model_with_b(
        "a",
        "b",
        1,
        vec![
            Term::new(Level::new(1), ge("ghost", 1)),
            Term::new(Level::new(0), ge("a", 1)),
        ],
        0,
    );
    let report = model.validate();
    let unknown: Vec<_> = report
        .issues()
        .iter()
        .filter(|issue| issue.code() == ValidationIssue::CODE_UNKNOWN_VARIABLE)
        .collect();
    assert_eq!(unknown.len(), 1, "{report}");
    assert_eq!(unknown[0].variable(), Some(&name("b")));
    assert!(
        unknown[0].message().contains("ghost"),
        "{}",
        unknown[0].message()
    );
    // The analysis of the terms involving the unknown name is not performed on a guess; the
    // unknown name is the whole report for this model (the remaining term is reachable and the
    // pair is not decidable, which is reported through the unknown name, not separately).
}

#[test]
fn test_conflicting_terms_name_the_affected_variable() {
    // Both terms can hold at `a = 1, b = 1` but select levels 1 and 0.
    let model = model_with_b(
        "a",
        "b",
        1,
        vec![
            Term::new(Level::new(1), ge("a", 1)),
            Term::new(Level::new(0), ge("b", 1)),
        ],
        0,
    );
    let report = model.validate();
    let conflicts: Vec<_> = report
        .issues()
        .iter()
        .filter(|issue| issue.code() == ValidationIssue::CODE_CONFLICTING_TERMS)
        .collect();
    assert_eq!(conflicts.len(), 1, "{report}");
    assert_eq!(conflicts[0].variable(), Some(&name("b")));
    let message = conflicts[0].message();
    assert!(message.contains("terms 1 and 2"), "{message}");
    // The witness state is part of the message, so the user can see the overlap.
    assert!(message.contains("\"a\" = 1"), "{message}");
}

#[test]
fn test_terms_with_equal_levels_are_not_a_conflict() {
    // The terms overlap at `a = 1, b = 1`, but they select the same level, so whichever wins
    // the outcome is the same: no conflict.
    let model = model_with_b(
        "a",
        "b",
        1,
        vec![
            Term::new(Level::new(1), ge("a", 1)),
            Term::new(Level::new(1), ge("b", 1)),
        ],
        0,
    );
    let report = model.validate();
    assert!(
        report
            .issues()
            .iter()
            .all(|issue| issue.code() != ValidationIssue::CODE_CONFLICTING_TERMS),
        "{report}"
    );
}

#[test]
fn test_unreachable_term_names_the_affected_variable() {
    // Term 2's condition implies term 1's condition, so term 2 never selects: term 1 always
    // wins first. Both terms select level 2, so there is no conflict, only unreachability.
    let model = model_with_b(
        "a",
        "b",
        2,
        vec![
            Term::new(Level::new(2), ge("a", 1)),
            Term::new(Level::new(2), Condition::And(vec![ge("a", 1), ge("b", 1)])),
        ],
        0,
    );
    let report = model.validate();
    let unreachable: Vec<_> = report
        .issues()
        .iter()
        .filter(|issue| issue.code() == ValidationIssue::CODE_UNREACHABLE_TERM)
        .collect();
    assert_eq!(unreachable.len(), 1, "{report}");
    assert_eq!(unreachable[0].variable(), Some(&name("b")));
    assert!(
        unreachable[0].message().contains("term 2"),
        "{}",
        unreachable[0].message()
    );
    assert!(
        report
            .issues()
            .iter()
            .all(|issue| issue.code() != ValidationIssue::CODE_CONFLICTING_TERMS),
        "{report}"
    );
}

#[test]
fn test_a_call_makes_the_analysis_not_decidable_and_names_the_variable() {
    // The second term's condition contains a call of an uninterpreted function: whether the
    // terms conflict, and whether the term is shadowed, cannot be decided from the model, and
    // the report says so instead of guessing.
    let model = model_with_b(
        "a",
        "b",
        1,
        vec![
            Term::new(Level::new(1), ge("a", 1)),
            Term::new(
                Level::new(0),
                Condition::call(
                    "f",
                    vec![Condition::comparison(
                        name("a"),
                        ComparisonOperator::Equal,
                        Level::new(0),
                    )],
                ),
            ),
        ],
        0,
    );
    let report = model.validate();
    let undecidable: Vec<_> = report
        .issues()
        .iter()
        .filter(|issue| issue.code() == ValidationIssue::CODE_NOT_DECIDABLE)
        .collect();
    assert_eq!(undecidable.len(), 1, "{report}");
    assert_eq!(undecidable[0].variable(), Some(&name("b")));
    assert!(
        undecidable[0].message().contains("term 2"),
        "{}",
        undecidable[0].message()
    );
    // Nothing is guessed: no conflict is reported for the pair the call blocks.
    assert!(
        report
            .issues()
            .iter()
            .all(|issue| issue.code() != ValidationIssue::CODE_CONFLICTING_TERMS),
        "{report}"
    );
}

#[test]
fn test_a_state_space_above_the_limit_is_reported_not_guessed() {
    // The overlap of the two terms ranges over 2 * 2 = 4 states; a limit below that makes the
    // analysis report itself as not performed.
    let model = model_with_b(
        "a",
        "b",
        1,
        vec![
            Term::new(Level::new(1), ge("a", 1)),
            Term::new(Level::new(0), ge("b", 1)),
        ],
        0,
    );
    let options = AnalysisOptions::new().with_state_space_limit(3);
    let report = model.validate_with_options(&options);
    let too_large: Vec<_> = report
        .issues()
        .iter()
        .filter(|issue| issue.code() == ValidationIssue::CODE_STATE_SPACE_TOO_LARGE)
        .collect();
    assert!(!too_large.is_empty(), "{report}");
    for issue in &too_large {
        assert_eq!(issue.variable(), Some(&name("b")));
        assert!(
            issue.message().contains("state_space_limit"),
            "{}",
            issue.message()
        );
    }
    // With the default limit the same model decides the overlap and reports the conflict.
    let full = model.validate();
    assert!(
        full.issues()
            .iter()
            .any(|issue| issue.code() == ValidationIssue::CODE_CONFLICTING_TERMS),
        "{full}"
    );
}

#[test]
fn test_a_clean_model_validates_empty_and_the_order_is_deterministic() {
    // Two variables, both with problems, in model order: the issues of the first variable come
    // before the issues of the second, and validating twice gives the same report.
    let mut model = LogicalModel::new();
    for variable in ["a", "b", "c"] {
        model.add_variable(Variable::new(name(variable))).unwrap();
    }
    // `b` conflicts; `c` refers to an unknown name.
    model
        .set_update_function(
            &name("b"),
            UpdateFunction::Specified {
                terms: vec![
                    Term::new(Level::new(1), ge("a", 1)),
                    Term::new(Level::new(0), ge("b", 1)),
                ],
                default_level: Level::new(0),
            },
        )
        .unwrap();
    model
        .set_update_function(
            &name("c"),
            UpdateFunction::Specified {
                terms: vec![Term::new(Level::new(1), ge("ghost", 1))],
                default_level: Level::new(0),
            },
        )
        .unwrap();

    let report = model.validate();
    assert_eq!(report, model.validate(), "validation must be deterministic");
    let variables: Vec<_> = report
        .issues()
        .iter()
        .map(|issue| issue.variable().unwrap().as_str().to_owned())
        .collect();
    assert_eq!(variables, vec!["b".to_owned(), "c".to_owned()], "{report}");
}

#[test]
fn test_an_input_only_model_validates_clean() {
    let mut model = LogicalModel::new();
    model.add_variable(Variable::new(name("a"))).unwrap();
    model.add_variable(Variable::new(name("b"))).unwrap();
    let report = model.validate();
    assert!(report.is_empty(), "{report}");
}
