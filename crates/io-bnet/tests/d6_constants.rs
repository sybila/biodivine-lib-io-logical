//! Defect D6: constants are exported as `0` or `1`, never as `(a | !a)`.

use biodivine_lib_io_bnet::BnetModel;

fn parse(input: &str) -> BnetModel {
    BnetModel::parse(input).expect("valid input").into_value()
}

#[test]
fn test_d6_constants_are_written_as_zero_and_one() {
    let model = parse("targets, factors\nA, 1\nB, 0\nC, !A | B\n");
    let text = model.to_string();
    assert!(text.contains("A, 1\n"), "constant 1 missing in\n{text}");
    assert!(text.contains("B, 0\n"), "constant 0 missing in\n{text}");
    // The old export wrote `(a | !a)`; the new one never builds such a function.
    assert!(!text.contains("(A | !A)"));
    assert!(!text.contains("(B | !B)"));
    assert_eq!(parse(&text), model);
}

#[test]
fn test_d6_an_expression_that_is_a_constant_stays_a_constant() {
    // A function that happens to be constant is still written as the constant it is.
    let model = parse("targets, factors\nA, A | !A\n");
    // The model keeps the function as written (3.3: only redundant parentheses and equivalent
    // spellings may be lost); `A | !A` is not redundant parentheses, so it stays:
    assert!(model.to_string().contains("A, A | !A"));
    // But a literal constant is never turned into anything else:
    let model = parse("targets, factors\nA, 1\n");
    assert_eq!(model.to_string(), "targets, factors\nA, 1\n");
}

#[test]
fn test_d6_other_constants_are_rejected() {
    let error = BnetModel::parse("targets, factors\nA, 2\n").unwrap_err();
    assert_eq!(error.diagnostics().len(), 1);
    assert_eq!(error.diagnostics()[0].code(), "invalid-constant");
    assert_eq!(error.diagnostics()[0].position().to_string(), "2:4");

    // Inside a call too.
    let error = BnetModel::parse("targets, factors\nA, all(B, 3)\n").unwrap_err();
    assert_eq!(error.diagnostics()[0].code(), "invalid-constant");

    // But the threshold of `sumgt` is an integer of the grammar, not a constant.
    let model = parse("targets, factors\nA, sumgt(B, C, 7)\n");
    assert!(model.to_string().contains("sumgt(B, C, 7)"));
}
