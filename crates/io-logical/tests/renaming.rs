//! Injective rewriting of names a target cannot express. The groundwork cases: a model that
//! contains both `1` and `_1`, plus names that are invalid in many targets, renames without
//! collision (D7, D8).

use biodivine_lib_io_logical::{
    ComparisonOperator, Condition, Level, LogicalModel, Regulation, Term, UpdateFunction, Variable,
    VariableName,
};

fn name(text: &str) -> VariableName {
    VariableName::new(text).unwrap()
}

/// A validity rule like the ones file formats use: an ASCII letter or underscore first, then
/// letters, digits and underscores.
fn is_valid(target_name: &str) -> bool {
    let mut chars = target_name.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// A proposal rule like the ones file formats use: keep the characters the target can write,
/// replace every other character with an underscore, and make sure the result does not start
/// with a digit.
fn propose(target_name: &str) -> String {
    let mut cleaned: String = target_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() || cleaned.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        cleaned.insert(0, '_');
    }
    cleaned
}

fn model_with_hard_names() -> LogicalModel {
    // `1` is invalid and proposes `_1`, which the model already contains as a valid name (D8:
    // the renaming must not collide). `β` and `a{1}` are invalid in many targets (D7: the
    // result must be valid, not merely prefixed).
    let mut model = LogicalModel::new();
    for identifier in ["1", "_1", "β", "a{1}", "ok"] {
        model.add_variable(Variable::new(name(identifier))).unwrap();
    }
    // A condition and a regulation that reference the hard names, so the rewrite has to
    // update references too.
    model
        .find_variable_mut(&name("ok"))
        .unwrap()
        .set_max_level(Level::new(1))
        .unwrap();
    model
        .set_update_function(
            &name("ok"),
            UpdateFunction::Specified {
                terms: vec![Term::new(
                    Level::new(1),
                    Condition::comparison(
                        name("1"),
                        ComparisonOperator::GreaterOrEqual,
                        Level::new(1),
                    ),
                )],
                default_level: Level::new(0),
            },
        )
        .unwrap();
    model
        .add_regulation(Regulation::new(name("β"), name("a{1}")))
        .unwrap();
    model
}

#[test]
fn test_d7_d8_names_rename_injectively_without_collision() {
    let model = model_with_hard_names();
    let rewriting = model
        .rename_invalid_names(is_valid, propose)
        .expect("a valid name exists for every variable");

    // Every name of the result is valid.
    for variable in rewriting.model().variables() {
        assert!(
            is_valid(variable.identifier().as_str()),
            "{:?} is not valid",
            variable.identifier()
        );
    }

    // The mapping is injective and complete: the three invalid names changed, `ok` and `_1`
    // did not, and no two names coincide.
    let mapping: Vec<(String, String)> = rewriting
        .mapping()
        .iter()
        .map(|c| (c.source().to_string(), c.target().to_string()))
        .collect();
    assert_eq!(mapping.len(), 3);
    let to: Vec<&str> = rewriting
        .model()
        .variables()
        .iter()
        .map(|v| v.identifier().as_str())
        .collect();
    let mut sorted = to.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(
        sorted.len(),
        to.len(),
        "the result is not injective: {to:?}"
    );

    // `1` proposed `_1`, which is taken, so it gets a numbered candidate instead; `β` and
    // `a{1}` are rewritten to valid names (D7: not merely prefixed with `_`).
    let renamed = rewriting
        .mapping()
        .iter()
        .find(|c| c.source().as_str() == "1")
        .expect("`1` was renamed");
    assert_ne!(renamed.target().as_str(), "_1");
    assert!(is_valid(renamed.target().as_str()));
    assert!(
        rewriting
            .mapping()
            .iter()
            .any(|c| c.source().as_str() == "β" && is_valid(c.target().as_str()))
    );
    assert!(
        rewriting
            .mapping()
            .iter()
            .any(|c| c.source().as_str() == "a{1}" && is_valid(c.target().as_str()))
    );

    // The mapping is in the report, one `renamed` entry per changed name, naming the variable.
    assert_eq!(rewriting.report().entries().len(), 3);
    for entry in rewriting.report().entries() {
        assert_eq!(entry.code(), "renamed");
        let variable = entry.variable().expect("the entry names the variable");
        assert!(mapping.iter().any(|(from, _)| from == variable.as_str()));
    }

    // References were rewritten too: the condition and the regulation now use the new names.
    let ok = rewriting.model().find_variable(&name("ok")).unwrap();
    let terms = ok.update_function().terms().unwrap();
    let renamed_one = renamed.target();
    assert!(matches!(
        &terms[0].condition(),
        Condition::Comparison { variable, .. } if variable == renamed_one
    ));
    assert!(
        rewriting
            .model()
            .regulations()
            .iter()
            .all(|r| is_valid(r.source().as_str()) && is_valid(r.target().as_str()))
    );
}

#[test]
fn a_model_without_invalid_names_is_returned_unchanged() {
    let mut model = LogicalModel::new();
    model.add_variable(Variable::new(name("ok"))).unwrap();
    let rewriting = model.rename_invalid_names(is_valid, propose).unwrap();
    assert!(rewriting.mapping().is_empty());
    assert!(rewriting.report().is_empty());
    assert_eq!(rewriting.model(), &model);
}

#[test]
fn a_proposal_that_is_itself_invalid_is_an_error() {
    let mut model = LogicalModel::new();
    model.add_variable(Variable::new(name("a b"))).unwrap();
    let error = model
        .rename_invalid_names(is_valid, |name| format!("_{name}"))
        .unwrap_err();
    assert!(matches!(
        error,
        biodivine_lib_io_logical::RenamingError::ProposedNameInvalid { .. }
    ));
}

#[test]
fn two_names_proposing_the_same_candidate_do_not_collide() {
    // `a b` and `a-b` both propose `a_b`; the second one must get a numbered candidate.
    let mut model = LogicalModel::new();
    model.add_variable(Variable::new(name("a b"))).unwrap();
    model.add_variable(Variable::new(name("a-b"))).unwrap();
    let rewriting = model.rename_invalid_names(is_valid, propose).unwrap();
    let to: Vec<&str> = rewriting
        .model()
        .variables()
        .iter()
        .map(|v| v.identifier().as_str())
        .collect();
    assert_eq!(to, ["a_b", "a_b_2"]);
}
