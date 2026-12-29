//! Tests of the problems that are reported for invalid files.

use crate::{BndModel, Diagnostic, ParseError, RunConfigModel};

/// The codes and positions of all diagnostics.
fn describe(error: ParseError) -> Vec<String> {
    let describe = |d: &Diagnostic| format!("{} {}", d.code(), d.position());
    error.diagnostics().iter().map(describe).collect()
}

fn network_problems(text: &str) -> Vec<String> {
    describe(BndModel::parse(text).expect_err("invalid"))
}

fn config_problems(text: &str) -> Vec<String> {
    describe(RunConfigModel::parse(text).expect_err("invalid"))
}

#[test]
fn one_invalid_declaration_of_a_network_is_reported() {
    for (text, expected) in [
        ("node", "unexpected-end-of-input 1:5"),
        ("node A", "unexpected-end-of-input 1:7"),
        ("node A {", "unexpected-end-of-input 1:9"),
        ("node A { a = 1; ", "unexpected-end-of-input 1:17"),
        ("node and { }", "unexpected-token 1:6"),
        ("node 1A { }", "unexpected-token 1:6"),
        ("node A ; { }", "unexpected-token 1:8"),
        ("node A { a 1; }", "unexpected-token 1:12"),
        ("node A { a = 1 }", "unexpected-token 1:16"),
        ("node A { a = ; }", "unexpected-end-of-input 1:14"),
        ("node A { a = \"x\" 1; }", "unexpected-token 1:18"),
        ("node A { a = 1 \"x\"; }", "unexpected-character 1:16"),
        ("node A { a = B C; }", "unexpected-token 1:16"),
        ("node A { a = B # C\n; }", "unexpected-character 1:16"),
        ("node A { a = (B; }", "expected-closing-parenthesis 1:14"),
        ("node A { a = node; }", "unexpected-token 1:14"),
        ("node A { a = $ B; }", "unexpected-token 1:16"),
        ("node A { a = @not; }", "unexpected-token 1:14"),
        ("node A { a = $f(1); }", "unexpected-token 1:14"),
        ("node A { a = \"x; }", "unterminated-string 1:14"),
        ("A : B /* C", "unterminated-comment 1:7"),
        ("A B", "unexpected-token 1:3"),
        ("A : B, C", "unexpected-token 1:6"),
        ("A : B : C;", "unexpected-token 1:7"),
        ("é", "unexpected-token 1:1"),
        ("}", "unexpected-token 1:1"),
        // MaBoSS uses this declaration only to read an expression without a file.
        ("SINGLE_EXPRESSION A;", "unexpected-token 1:1"),
    ] {
        let problems = network_problems(text);
        assert_eq!(
            problems.first().map(String::as_str),
            Some(expected),
            "{text}"
        );
    }
}

#[test]
fn one_invalid_declaration_of_a_config_is_reported() {
    for (text, expected) in [
        ("$ a = 1;", "unexpected-token 1:2"),
        ("$1 = 1;", "unexpected-token 1:2"),
        ("$a 1;", "unexpected-token 1:4"),
        ("$a = 1", "unexpected-end-of-input 1:7"),
        ("$a = 1 $b;", "unexpected-token 1:8"),
        ("a = B;", "unexpected-token 1:5"),
        ("a = @b;", "unexpected-token 1:5"),
        ("a = $b & $c;", "unexpected-character 1:8"),
        ("a = 1 <= 2;", "unexpected-character 1:8"),
        ("a = \"x\";", "unexpected-character 1:5"),
        ("a 1;", "unexpected-token 1:3"),
        ("# a", "unexpected-token 1:1"),
        ("true = 1;", "unexpected-token 1:1"),
        ("A. = 1;", "unexpected-token 1:4"),
        ("A.a 1;", "unexpected-token 1:5"),
        ("A.a = 1: 2, 3;", "unexpected-token 1:13"),
        ("A.a = 1: ;", "unexpected-end-of-input 1:10"),
        ("A.a = TRUE: 1;", "unexpected-token 1:11"),
        ("[].istate = 1 [0];", "unexpected-token 1:2"),
        ("[A B].istate = 1 [0];", "unexpected-token 1:4"),
        ("[A] istate = 1 [0];", "unexpected-token 1:5"),
        ("[A].state = 1 [0];", "unexpected-token 1:5"),
        ("[A].istate 1 [0];", "unexpected-token 1:12"),
        ("[A].istate = ;", "unexpected-token 1:14"),
        ("[A].istate = 1;", "unexpected-token 1:14"),
        ("[A].istate = 1 [];", "unexpected-end-of-input 1:17"),
        ("[A].istate = [0];", "unexpected-end-of-input 1:14"),
        ("[A].istate = 1 [0]", "unexpected-end-of-input 1:19"),
    ] {
        let problems = config_problems(text);
        assert_eq!(
            problems.first().map(String::as_str),
            Some(expected),
            "{text}"
        );
    }
}

#[test]
fn problems_of_the_whole_file_are_reported() {
    let text = "/* é */ A : B &\n;\nnode B { a = 1 +; b = 2; c = %; d }\nnode C D { a = 1; }\n\
                wrong { a = 1; }\nE : (;\nnode F { 1 }";
    let expected = [
        "unexpected-end-of-input 2:1",
        "unexpected-end-of-input 3:17",
        "unexpected-character 3:30",
        "unexpected-token 3:35",
        "unexpected-token 4:8",
        "unexpected-token 5:7",
        "expected-closing-parenthesis 6:5",
        "unexpected-token 7:10",
    ];
    let problems = network_problems(text);
    assert_eq!(problems, expected);
    assert_eq!(network_problems(&text.replace('\n', "\r\n")), expected);

    let text = "$a = ;\n$b = 1;\nA.schedule = 1: B, 2, 3: 1;\n[A].istate = 1 [, B], 1;\nc d;\n";
    let expected = [
        "unexpected-end-of-input 1:6",
        "unexpected-token 3:17",
        "unexpected-token 3:20",
        "unexpected-end-of-input 4:17",
        "unexpected-token 4:19",
        "unexpected-token 4:23",
        "unexpected-token 5:3",
    ];
    assert_eq!(config_problems(text), expected);
}

#[test]
fn a_population_model_has_only_problems_that_say_so() {
    let text = "node A { a = #cell(B); b = ? }\nDIVISION { rate = 1; }\ndeath { rate = 2; }";
    let expected = [
        "population-model 1:14",
        "population-model 2:1",
        "population-model 3:1",
    ];
    assert_eq!(network_problems(text), expected);
    let text = "[A].pop_istate = 1 [{[0]:1}];\ncustom_pop_output = 1;\n$a = #cell(A -- B);";
    let expected = [
        "population-model 1:5",
        "population-model 2:1",
        "population-model 3:6",
    ];
    assert_eq!(config_problems(text), expected);
    // Without a block, the words are names.
    assert!(BndModel::parse("DIVISION : death").is_ok());
}

#[test]
fn deep_expressions_are_rejected_without_a_stack_overflow() {
    let deep = "!".repeat(100_000);
    let expected = "expression-too-deep";
    assert!(network_problems(&format!("A : {deep}B"))[0].starts_with(expected));
    assert!(config_problems(&format!("a = {deep}1;"))[0].starts_with(expected));
    assert!(BndModel::parse(&"node A {".repeat(10_000)).is_err());
    assert!(
        BndModel::parse(&format!(
            "A : {}B{}",
            "(".repeat(100_000),
            ")".repeat(100_000)
        ))
        .is_ok()
    );
}
