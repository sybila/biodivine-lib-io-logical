//! Every problem of a file is reported with its position, and parsing recovers at the next
//! line, so one input yields all diagnostics together.

use biodivine_lib_io_bnet::BnetModel;

#[test]
fn one_input_yields_all_diagnostics_with_line_and_column() {
    let input = "targets, factors\n\
                 A, B &\n\
                 broken line\n\
                 C, (D\n\
                 E, F\n";
    let error = BnetModel::parse(input).unwrap_err();
    let found: Vec<_> = error
        .diagnostics()
        .iter()
        .map(|d| (d.code().to_owned(), d.position().to_string()))
        .collect();
    // The incomplete function of line 2 (the shared expression layer reports it),
    assert!(
        found
            .iter()
            .any(|(code, pos)| code == "unexpected-end-of-input" && pos == "2:7"),
        "{found:?}"
    );
    // the line without a comma,
    assert!(
        found
            .iter()
            .any(|(code, pos)| code == "invalid-rule" && pos == "3:1"),
        "{found:?}"
    );
    // and the unclosed parenthesis of line 4,
    assert!(
        found
            .iter()
            .any(|(code, pos)| code == "expected-closing-parenthesis" && pos == "4:4"),
        "{found:?}"
    );
    // together, not just the first.
    assert!(error.diagnostics().len() >= 3, "{found:?}");
    // Line 5 is fine and does not add a diagnostic.
}

#[test]
fn positions_are_exact_for_crlf_and_multibyte_text() {
    // A CRLF file: positions and spans refer to the prepared text.
    let error = BnetModel::parse("targets, factors\r\nA, B &\r\nbroken\r\n").unwrap_err();
    let codes: Vec<_> = error
        .diagnostics()
        .iter()
        .map(|d| (d.code().to_owned(), d.position().to_string()))
        .collect();
    assert!(
        codes
            .iter()
            .any(|(code, pos)| code == "invalid-rule" && pos == "3:1"),
        "{codes:?}"
    );
    // Multi-byte characters count as one column each.
    let error = BnetModel::parse("targets, factors\nA, B | \u{e9}x\n").unwrap_err();
    assert_eq!(error.diagnostics()[0].code(), "unexpected-character");
    // `|` is at column 4... the offending character `é` is at column 9 (A=1? no: `B | é`
    // starts at column 4: B=4, space=5, |=6, space=7, é=8).
    assert_eq!(error.diagnostics()[0].position().column(), 8);
}

#[test]
fn an_empty_target_or_function_is_reported() {
    let error = BnetModel::parse("targets, factors\n, B\nA, \n").unwrap_err();
    let codes: Vec<_> = error
        .diagnostics()
        .iter()
        .map(|d| d.code().to_owned())
        .collect();
    assert_eq!(codes, vec!["invalid-rule", "invalid-rule"]);
}

#[test]
fn too_many_columns_are_reported() {
    let error = BnetModel::parse("targets, factors\nA, B, 0.5, extra\n").unwrap_err();
    assert_eq!(error.diagnostics()[0].code(), "invalid-rule");
    assert!(error.diagnostics()[0].message().contains("three"));
}
