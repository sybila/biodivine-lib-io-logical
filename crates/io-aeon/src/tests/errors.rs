//! Tests of the problems that are reported for invalid files.

use crate::{AeonModel, Diagnostic};

/// The codes and positions of all diagnostics of an invalid file.
fn problems(input: &str) -> Vec<String> {
    let error = AeonModel::parse(input).expect_err("invalid");
    let describe = |d: &Diagnostic| format!("{} {}", d.code(), d.position());
    error.diagnostics().iter().map(describe).collect()
}

#[test]
fn problems_of_all_lines_are_reported() {
    let input = "a -> b\nnot a regulation\n$c: a & & b\nd -> \n$e: (a\n$1: f(\nc -| d\n";
    let expected = [
        "invalid-regulation 2:1",
        "unexpected-token 3:9",
        "invalid-name 4:5",
        "expected-closing-parenthesis 5:5",
        "constant-name 6:2",
        "expected-closing-parenthesis 6:6",
    ];
    assert_eq!(problems(input), expected);
    assert_eq!(problems(&input.replace('\n', "\r\n")), expected);
    assert_eq!(problems(&input.replace('\n', "\r")), expected);
}

#[test]
fn single_lines_are_checked() {
    for (line, expected) in [
        ("a", &["invalid-regulation 1:1"][..]),
        ("  a => b", &["invalid-regulation 1:3"]),
        ("a - > b", &["invalid-regulation 1:4"]),
        ("a-b -> c", &["invalid-regulation 1:3"]),
        ("a -", &["invalid-regulation 1:4"]),
        ("a -é b", &["invalid-regulation 1:4"]),
        ("a -> ? b", &["invalid-name 1:6"]),
        ("a ->?? b", &["invalid-name 1:6"]),
        ("a -> b c", &["invalid-name 1:6"]),
        ("a -> b # x", &["invalid-name 1:6"]),
        ("a.b -> é.c", &["invalid-name 1:1", "invalid-name 1:8"]),
        ("-> b", &["invalid-name 1:1"]),
        ("$a", &["invalid-function 1:1"]),
        ("$a b & c", &["invalid-function 1:1"]),
        ("$: b", &["invalid-name 1:2"]),
        ("$ a.b: c", &["invalid-name 1:3"]),
        ("$a:", &["unexpected-end-of-input 1:4"]),
        ("$é: é | %", &["unexpected-character 1:9"]),
        ("$a: b # x", &["unexpected-character 1:7"]),
        ("$a: b = c", &["unexpected-character 1:7"]),
        ("$a: f(b,)", &["unexpected-token 1:9"]),
        ("$a: (b)(c)", &["unexpected-token 1:8"]),
    ] {
        assert_eq!(problems(line), expected, "{line}");
    }
}

#[test]
fn constants_are_not_names() {
    for name in ["0", "1", "true", "false", "True", "False"] {
        assert_eq!(problems(&format!("{name} -> a")), ["constant-name 1:1"]);
        assert_eq!(problems(&format!("a -> {name}")), ["constant-name 1:6"]);
        assert_eq!(problems(&format!("${name}: a")), ["constant-name 1:2"]);
        assert_eq!(
            problems(&format!("$a: b & {name}(b)")),
            ["constant-name 1:9"]
        );
    }
}

#[test]
fn duplicate_lines_are_rejected() {
    assert_eq!(
        problems("a -> b\nb -> a\na -|? b\n$a: b\n$a: f(b)\n$b: f(a, b)\n"),
        ["duplicate-regulation 3:1", "duplicate-function 5:1"]
    );
}

#[test]
fn variables_cannot_be_called() {
    for (input, expected) in [
        ("a -> b\n$b: a & a()", &["variable-function-clash 2:9"][..]),
        // The order of the lines does not matter.
        ("$b: a(b) & a(b)\na -> b", &["variable-function-clash 2:1"]),
        ("$b: f(c)\nf -> f", &["variable-function-clash 2:1"]),
        ("$b: f(c)\n$f: 1", &["variable-function-clash 2:1"]),
        ("$f: f(a)", &["variable-function-clash 1:5"]),
        (
            "$c: a(1) & b(1)\na -> b",
            &["variable-function-clash 2:1", "variable-function-clash 2:1"],
        ),
    ] {
        assert_eq!(problems(input), expected, "{input}");
    }
}

#[test]
fn the_arity_of_a_function_is_the_same_everywhere() {
    for (input, expected) in [
        ("$a: p & p(a)", &["inconsistent-function-arity 1:9"][..]),
        ("$a: p(a) & p", &["inconsistent-function-arity 1:12"]),
        ("$a: p(p(a, a))", &["inconsistent-function-arity 1:7"]),
        (
            "$a: p(a)\n$b: p(a, b)",
            &["inconsistent-function-arity 2:5"],
        ),
        // One problem for each name, and not for each use.
        (
            "$a: p(a)\n$b: p & p() & p(a, b) | q | q(a) | q(b)",
            &[
                "inconsistent-function-arity 2:5",
                "inconsistent-function-arity 2:29",
            ],
        ),
    ] {
        assert_eq!(problems(input), expected, "{input}");
    }
}

#[test]
fn deep_expressions_are_rejected() {
    for text in ["!".repeat(100_000) + "a", "a ^ ".repeat(100_000) + "a"] {
        let problems = problems(&format!("$a: {text}"));
        assert_eq!(problems.len(), 1);
        assert!(problems[0].starts_with("expression-too-deep"));
    }
}
