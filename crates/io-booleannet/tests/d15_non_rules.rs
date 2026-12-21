//! Defect D15: BooleanNet lines that are not rules produce diagnostics, not silence.
//!
//! The older readers of the format skipped every line they did not recognise as an update rule,
//! so a file full of prose parsed as an (almost) empty model. This crate reports every such line
//! with its position, and reports them all together.

use biodivine_lib_io_booleannet::BooleannetModel;

#[test]
fn test_d15_lines_that_are_not_rules_are_diagnosed() {
    // The three shapes of the defect report, each on its own line.
    let input = "this is not a rule\nB* A\nC = = maybe\n";
    let error = BooleannetModel::parse(input).expect_err("not a model");
    let diagnostics = error.diagnostics();
    assert_eq!(
        diagnostics.len(),
        3,
        "every bad line is reported: {diagnostics:?}"
    );
    assert_eq!(diagnostics[0].code(), "invalid-statement");
    assert_eq!(diagnostics[1].code(), "invalid-statement");
    // `C = = maybe` reaches the initial-value parser, which reports the stray `=`.
    assert_eq!(diagnostics[2].code(), "invalid-initial-value");
    // The positions are exact: each diagnostic points at the offending token.
    let expected = [(1, 6), (2, 2), (3, 5)]; // (`is`, the `*` of `B* A`, the second `=`)
    for (diagnostic, (line, column)) in diagnostics.iter().zip(expected) {
        assert_eq!(diagnostic.position().line(), line, "{diagnostic:?}");
        assert_eq!(diagnostic.position().column(), column, "{diagnostic:?}");
    }
}

#[test]
fn test_d15_recovery_reports_every_bad_line_together() {
    // Bad lines around good ones: the good lines do not hide the bad ones, and the parse
    // continues after every bad line.
    let input = "A* = B\nthis is not a rule\nB* = C\nB* A\nE = False\nC = = maybe\n";
    let error = BooleannetModel::parse(input).expect_err("not a model");
    assert_eq!(error.diagnostics().len(), 3);
    let lines: Vec<usize> = error
        .diagnostics()
        .iter()
        .map(|d| d.position().line())
        .collect();
    assert_eq!(lines, [2, 4, 6]);
}

#[test]
fn test_d15_other_shapes_that_are_not_statements() {
    // A bare name.
    let error = BooleannetModel::parse("A\n").expect_err("not a model");
    assert_eq!(error.first().code(), "invalid-statement");
    // A reserved word as a name.
    let error = BooleannetModel::parse("True* = A\n").expect_err("not a model");
    assert_eq!(error.first().code(), "invalid-statement");
    assert!(error.first().message().contains("reserved"));
    // A rank label alone.
    let error = BooleannetModel::parse("5:\n").expect_err("not a model");
    assert_eq!(error.first().code(), "invalid-statement");
    // An update marker without its `=`.
    let error = BooleannetModel::parse("A* B\n").expect_err("not a model");
    assert_eq!(error.first().code(), "invalid-statement");
    // A name followed by a name.
    let error = BooleannetModel::parse("A B\n").expect_err("not a model");
    assert_eq!(error.first().code(), "invalid-statement");
}

#[test]
fn test_d15_columns_point_at_the_offending_token() {
    // In `B* A` the missing `=` is reported at the update marker `*`, the second character.
    let error = BooleannetModel::parse("B* A\n").expect_err("not a model");
    let diagnostic = error.first();
    assert_eq!(diagnostic.position().line(), 1);
    assert_eq!(diagnostic.position().column(), 2);
    assert_eq!(diagnostic.span().start(), 1);
    // In `C = = maybe` the initial-value parser reports the second `=`, the fifth character.
    let error = BooleannetModel::parse("C = = maybe\n").expect_err("not a model");
    let diagnostic = error.first();
    assert_eq!(diagnostic.position().line(), 1);
    assert_eq!(diagnostic.position().column(), 5);
}
