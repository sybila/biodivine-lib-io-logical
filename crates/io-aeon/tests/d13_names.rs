//! Defect D13: the reference reader had two definitions of a name — `[A-Za-z0-9_]+` for
//! variables and regulation endpoints, but Unicode alphanumerics plus `{` and `}` inside
//! functions — so `a{1} -> b` was invalid while `$a: a{1}` was not. This crate has **one**
//! definition: a name is a non-empty sequence of Unicode letters and numbers, `_`, `{` and `}`,
//! and the same rule applies everywhere. Text that is not a name under this rule gets the code
//! `invalid-name` where a name is expected, and the line diagnostics where the structure fails.

use biodivine_lib_io_aeon::AeonModel;

/// The names the old reader accepted only inside functions are valid everywhere now.
#[test]
fn test_d13_braces_and_non_ascii_names_are_valid_everywhere() {
    let model = AeonModel::parse(
        "a{1} -> b\n\
         β -> γ\n\
         $a{1}: a{1} & f(b{2})\n\
         $β: β | !γ\n",
    )
    .expect("valid: the one name rule covers braces and non-ASCII letters");
    assert!(model.warnings().is_empty());

    let names: Vec<_> = model.value().variables().map(|v| v.as_str()).collect();
    assert_eq!(names, ["a{1}", "b", "β", "γ"]);

    // And the model round-trips with those names.
    let printed = model.value().to_string();
    let again = AeonModel::parse(&printed)
        .expect("still valid")
        .into_value();
    assert_eq!(again, model.into_value());
}

/// Text that is not a name under the one rule is reported where a name is expected.
#[test]
fn test_d13_text_outside_the_name_rule_is_a_diagnostic() {
    // A dot where the arrow should be: the text tried to continue the name.
    let error = AeonModel::parse("a.b -> c\n").unwrap_err();
    assert_eq!(error.diagnostics()[0].code(), "invalid-name");
    assert!(
        error.diagnostics()[0]
            .message()
            .contains("not part of the .aeon name grammar")
    );

    // A dot where the colon of a function should be.
    let error = AeonModel::parse("$a.b: c\n").unwrap_err();
    assert_eq!(error.diagnostics()[0].code(), "invalid-name");

    // A minus inside a name position: the line fails structurally, with the grammar in the
    // message.
    let error = AeonModel::parse("a-b -> c\n").unwrap_err();
    assert!(
        error
            .diagnostics()
            .iter()
            .any(|d| d.code() == "invalid-regulation" && d.message().contains("sign")),
        "codes: {:?}",
        error
            .diagnostics()
            .iter()
            .map(|d| d.code())
            .collect::<Vec<_>>()
    );

    // A space is never part of a name.
    let error = AeonModel::parse("a b -> c\n").unwrap_err();
    assert!(
        error
            .diagnostics()
            .iter()
            .any(|d| d.code() == "invalid-regulation")
    );
}

/// Digits may start a name (the reference reader allowed `123` as a variable); only the exact
/// constant spellings are refused, and those are defect D12's diagnostic.
#[test]
fn test_d13_names_may_start_with_digits() {
    let model = AeonModel::parse("123 -> 456\n$123: 456 & !123\n").expect("valid");
    let names: Vec<_> = model.value().variables().map(|v| v.as_str()).collect();
    assert_eq!(names, ["123", "456"]);
}
