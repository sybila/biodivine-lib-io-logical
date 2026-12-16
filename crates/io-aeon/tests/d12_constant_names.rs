//! Defect D12: a variable may be called `1` — or `0`, `true`, `false`, `True`, `False` — which
//! inside an update function is the constant, never the variable. The reference reader accepted
//! such a model with broken meaning (`$1: 1` gives the variable `1` the constant function
//! `true`); this crate reports every such name with the code `constant-name`.

use biodivine_lib_io_aeon::{AeonModel, VariableName};

fn codes(
    result: Result<biodivine_lib_io_aeon::Parsed<AeonModel>, biodivine_lib_io_aeon::ParseError>,
) -> Vec<String> {
    result
        .unwrap_err()
        .diagnostics()
        .iter()
        .map(|d| d.code().to_owned())
        .collect()
}

/// The reference reader accepted `$1: 1` (the variable `1` with the function `true`, which is
/// really the constant); the new parser rejects every constant spelling in a name position.
#[test]
fn test_d12_variable_named_one_is_a_diagnostic() {
    // The regulation declares the variable `1`.
    let error = AeonModel::parse("1 -> a\n$a: a\n").unwrap_err();
    let diagnostics = error.diagnostics();
    assert_eq!(diagnostics.len(), 1, "one diagnostic: {diagnostics:?}");
    assert_eq!(diagnostics[0].code(), "constant-name");
    assert!(diagnostics[0].message().contains('1'));
    // The position points at the offending name: line 1, column 1.
    assert_eq!(
        (
            diagnostics[0].position().line(),
            diagnostics[0].position().column()
        ),
        (1, 1)
    );

    // The function target `1`.
    assert!(codes(AeonModel::parse("$1: a\n$a: a\n")).contains(&"constant-name".to_owned()));

    // The target of a regulation.
    assert!(codes(AeonModel::parse("a -> 1\n")).contains(&"constant-name".to_owned()));

    // Every constant spelling, in every name position.
    for name in ["1", "0", "true", "false", "True", "False"] {
        let source = format!("{name} -> a\n");
        assert!(
            codes(AeonModel::parse(&source)).contains(&"constant-name".to_owned()),
            "the source `{name}` must be a diagnostic"
        );
        let target = format!("${name}: a\n");
        assert!(
            codes(AeonModel::parse(&target)).contains(&"constant-name".to_owned()),
            "the function target `{name}` must be a diagnostic"
        );
    }
}

/// A constant inside an update function is the constant, which is correct and needs no
/// diagnostic; a call of a constant name is a diagnostic.
#[test]
fn test_d12_constants_in_functions_are_fine_but_calls_are_not() {
    let parsed = AeonModel::parse("$a: 1 & !0 | true\n$a2: false\n").expect("valid");
    assert!(parsed.warnings().is_empty());
    // The constants survive printing as they were written.
    let model = parsed.into_value();
    assert_eq!(model.to_string(), "$a: 1 & !0 | true\n$a2: false\n",);

    // A call of a constant name.
    let error = AeonModel::parse("$a: 1(b)\n").unwrap_err();
    assert_eq!(error.diagnostics()[0].code(), "constant-name");
    assert!(error.diagnostics()[0].message().contains("called"));
}

/// The name type itself refuses the constant spellings.
#[test]
fn test_d12_variable_name_type_refuses_constants() {
    for name in ["1", "0", "true", "false", "True", "False"] {
        assert!(
            name.parse::<VariableName>().is_err(),
            "`{name}` must not be a name"
        );
    }
    // A name that merely contains a digit is fine.
    assert!("1a".parse::<VariableName>().is_ok());
    assert!("a1".parse::<VariableName>().is_ok());
}
