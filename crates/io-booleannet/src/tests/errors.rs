//! Tests of the problems that are reported for invalid files.

use crate::BooleannetModel;

/// The codes and positions of all diagnostics of an invalid file.
fn problems(input: &str) -> Vec<String> {
    let error = BooleannetModel::parse(input).expect_err("invalid");
    let describe = |d: &crate::Diagnostic| format!("{} {}", d.code(), d.position());
    error.diagnostics().iter().map(describe).collect()
}

/// Checks the problems of files with one line. The positions are only columns.
fn check(cases: &[(&str, &[&str])]) {
    for (line, expected) in cases {
        let expected: Vec<_> = expected.iter().map(|e| e.replace(' ', " 1:")).collect();
        assert_eq!(problems(line), expected, "{line}");
    }
}

#[test]
fn problems_of_all_lines_are_reported() {
    let input = "A* = B\nthis is not a rule\nB* = 1 and\n# x\nB* A\nC = = maybe\nA = True\n";
    let expected = [
        "invalid-statement 2:1",
        "unexpected-end-of-input 3:11",
        "invalid-statement 5:1",
        "invalid-name 6:5",
        "invalid-initial-value 6:7",
    ];
    assert_eq!(problems(input), expected);
    assert_eq!(problems(&input.replace('\n', "\r\n")), expected);
    assert_eq!(problems(&input.replace('\n', "\r")), expected);
}

#[test]
fn other_lines_are_not_ignored() {
    check(&[
        ("  A", &["invalid-statement 3"]),
        ("A B", &["invalid-statement 1"]),
        ("5:", &["invalid-statement 1"]),
        ("5: # x", &["invalid-statement 1"]),
        ("A, B and C", &["invalid-statement 1"]),
        ("*", &["invalid-statement 1"]),
    ]);
}

#[test]
fn names_are_checked() {
    check(&[
        ("True* = A", &["invalid-name 1"]),
        ("and = True", &["invalid-name 1"]),
        ("true* = A", &["invalid-name 1"]),
        ("A = AND = True", &["invalid-name 5"]),
        (
            "A = B C = not = True",
            &["invalid-name 5", "invalid-name 11"],
        ),
        ("1A* = B", &["invalid-name 1"]),
        ("A.1* = B", &["invalid-name 1"]),
        ("é* = β", &["invalid-name 1", "unexpected-character 6"]),
        ("A** = B", &["invalid-name 1"]),
        ("* = B", &["invalid-name 1"]),
        ("= True", &["invalid-name 1"]),
        ("5 : A* = B", &["invalid-name 1"]),
        (": A* = B", &["invalid-name 1"]),
        ("1: 2: A* = B", &["invalid-name 4"]),
        // A chain cannot contain a rule.
        ("A = B* = True", &["invalid-name 5"]),
    ]);
}

#[test]
fn ranks_are_checked() {
    check(&[
        ("18446744073709551616: A* = B", &["invalid-rank 1"]),
        ("5: A = True", &["invalid-statement 1"]),
        (
            "5: A = B",
            &["invalid-statement 1", "invalid-initial-value 8"],
        ),
    ]);
}

#[test]
fn initial_values_are_checked() {
    check(&[
        ("A = B", &["invalid-initial-value 5"]),
        ("A = B = 1", &["invalid-initial-value 9"]),
        ("A = not True", &["invalid-initial-value 5"]),
        ("A = True)", &["invalid-initial-value 5"]),
        ("A =", &["invalid-initial-value 4"]),
    ]);
}

#[test]
fn update_functions_are_checked() {
    check(&[
        ("A* = ", &["unexpected-end-of-input 5"]),
        ("A* = B not C", &["unexpected-token 8"]),
        ("A* = and B", &["unexpected-token 6"]),
        ("A* = B or # C", &["unexpected-end-of-input 10"]),
        ("A* = (B", &["expected-closing-parenthesis 6"]),
        ("A* = B)", &["unexpected-token 7"]),
        ("A* = f(B)", &["unexpected-token 7"]),
        (
            "A* = $B % C",
            &["unexpected-character 6", "unexpected-character 9"],
        ),
        (
            "A* = B* = C",
            &["unexpected-character 7", "unexpected-character 9"],
        ),
        // The warning about the number would only distract from the error.
        ("A* = 1 2", &["unexpected-token 8"]),
        ("A* = B & & C", &["unexpected-token 10"]),
    ]);
    let deep = format!("A* = {}B", "not ".repeat(100_000));
    let problems = problems(&deep);
    assert_eq!(problems.len(), 1);
    assert!(problems[0].starts_with("expression-too-deep"));
}

#[test]
fn triplets_have_their_own_code() {
    check(&[
        ("A* = (1, 2, 3)", &["plde-triplet 8"]),
        ("A* = B or (1.5, 2., 3)", &["plde-triplet 15"]),
        ("A = B = (1, 2, 3)", &["plde-triplet 11"]),
        ("1A = (1, 2, 3)", &["invalid-name 1", "plde-triplet 8"]),
    ]);
}
