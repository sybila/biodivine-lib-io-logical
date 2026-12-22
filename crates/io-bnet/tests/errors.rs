//! Tests of the problems that are reported for invalid files.

use biodivine_lib_io_bnet::BnetModel;

/// The codes and positions of all diagnostics of an invalid file.
fn problems(input: &str) -> Vec<String> {
    let error = BnetModel::parse(input).expect_err("invalid");
    let describe = |d: &biodivine_lib_io_bnet::Diagnostic| format!("{} {}", d.code(), d.position());
    error.diagnostics().iter().map(describe).collect()
}

/// The problems of a file with a valid header and one other line, which is line 2.
fn line_problems(line: &str) -> Vec<String> {
    problems(&format!("targets, factors\n{line}\n"))
}

#[test]
fn the_header_is_required() {
    assert_eq!(problems(""), ["missing-header 1:1"]);
    assert_eq!(problems("# comment\n"), ["missing-header 2:1"]);
    // The line is also read as a rule, so its own problems are reported.
    assert_eq!(problems("A, B\nB, A\n"), ["missing-header 1:1"]);
    assert_eq!(
        problems("A, 2\nB\n"),
        [
            "missing-header 1:1",
            "invalid-constant 1:4",
            "invalid-rule 2:1"
        ]
    );
}

#[test]
fn an_unknown_header_is_not_a_rule() {
    for header in ["targets, foo", "targets", "targets, factors, foo"] {
        assert_eq!(
            problems(&format!("{header}\nA, B\n")),
            ["invalid-header 1:1"]
        );
    }
}

#[test]
fn problems_of_all_lines_are_reported() {
    let input = "targets, factors\nA, B &\nbroken line\nC, (D\nE, F\n1x, 2, 3\n";
    let expected = [
        "unexpected-end-of-input 2:7",
        "invalid-rule 3:1",
        "expected-closing-parenthesis 4:4",
        "invalid-name 6:1",
        "invalid-constant 6:5",
        "invalid-probability 6:8",
    ];
    assert_eq!(problems(input), expected);
    assert_eq!(problems(&input.replace('\n', "\r\n")), expected);
    assert_eq!(problems(&input.replace('\n', "\r")), expected);
}

#[test]
fn columns_are_checked() {
    assert_eq!(line_problems("A"), ["invalid-rule 2:1"]);
    assert_eq!(line_problems("  A, B, 0.5, C"), ["invalid-rule 2:3"]);
    assert_eq!(line_problems("A, "), ["unexpected-end-of-input 2:3"]);
    assert_eq!(line_problems(", B"), ["invalid-name 2:1"]);
    // The warning about the operator would only distract from the error.
    assert_eq!(line_problems("A, B =>"), ["unexpected-end-of-input 2:8"]);
}

#[test]
fn names_are_checked() {
    for name in ["1A", "A B", "A-B", "é", "(A)", "A.1"] {
        assert_eq!(line_problems(&format!("{name}, B")), ["invalid-name 2:1"]);
    }
    // Multi-byte characters are one column.
    assert_eq!(line_problems("A, B | é"), ["unexpected-character 2:8"]);
}

#[test]
fn probabilities_are_checked() {
    for probability in ["1.5", "-0.1", "half", "NaN", "inf", ""] {
        let problems = line_problems(&format!("A, B,{probability}"));
        assert_eq!(problems, ["invalid-probability 2:6"], "{probability}");
    }
}

#[test]
fn functions_and_constants_are_checked() {
    for function in [
        "foo(B, C)",
        "any()",
        "sumgt()",
        "sumgt(2)",
        "sumlt(B, C)",
        "ALL(B)",
    ] {
        let problems = line_problems(&format!("A, {function}"));
        assert_eq!(problems, ["invalid-function 2:4"], "{function}");
    }
    assert_eq!(line_problems("A, 2"), ["invalid-constant 2:4"]);
    assert_eq!(line_problems("A, all(B, 3)"), ["invalid-constant 2:11"]);
    assert_eq!(
        line_problems("A, foo(2) | sumgt(3, 3)"),
        [
            "invalid-function 2:4",
            "invalid-constant 2:8",
            "invalid-constant 2:19"
        ]
    );
}

#[test]
fn deep_expressions_are_rejected() {
    let function = "!".repeat(100_000) + "B";
    let problems = line_problems(&format!("A, {function}"));
    assert_eq!(problems.len(), 1);
    assert!(problems[0].starts_with("expression-too-deep"));
}

#[test]
fn temporal_syntax_has_its_own_code() {
    assert_eq!(line_problems("A[-1], B"), ["temporal-syntax 2:2"]);
    assert_eq!(
        line_problems("A, all[i=1..2](B, C)"),
        ["temporal-syntax 2:7"]
    );
    assert_eq!(
        line_problems("A, timelt(3) & timegt(1) | timeis(2)"),
        [
            "temporal-syntax 2:4",
            "temporal-syntax 2:16",
            "temporal-syntax 2:28"
        ]
    );
}
