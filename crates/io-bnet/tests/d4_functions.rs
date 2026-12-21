//! Defect D4: the functions `all`, `any`, `maj`, `sumgt` and `sumlt` are supported.

use biodivine_lib_io_bnet::BnetModel;

fn parse(input: &str) -> BnetModel {
    BnetModel::parse(input).expect("valid input").into_value()
}

#[test]
fn test_d4_all_five_functions_parse_print_and_round_trip() {
    let model = parse(
        "targets, factors\n\
         A, all(B, C, D)\n\
         B, any(C, D)\n\
         C, maj(A, B, D)\n\
         D, sumgt(A, B, C, E, 2)\n\
         E, sumlt(A, B, 1)\n",
    );
    assert_eq!(model.rules().count(), 5);
    let text = model.to_string();
    for expected in [
        "A, all(B, C, D)",
        "B, any(C, D)",
        "C, maj(A, B, D)",
        "D, sumgt(A, B, C, E, 2)",
        "E, sumlt(A, B, 1)",
    ] {
        assert!(text.contains(expected), "missing {expected:?} in\n{text}");
    }
    assert_eq!(parse(&text), model);
}

#[test]
fn test_d4_functions_nest_and_mix_with_operators() {
    let model = parse("targets, factors\nA, !any(B, maj(C, D)) | sumgt(E, F, G, 1)\n");
    let text = model.to_string();
    assert_eq!(
        text.lines().nth(1),
        Some("A, !any(B, maj(C, D)) | sumgt(E, F, G, 1)")
    );
    assert_eq!(parse(&text), model);
}

#[test]
fn test_d4_other_calls_are_rejected() {
    let error = BnetModel::parse("targets, factors\nA, foo(B, C)\n").unwrap_err();
    assert_eq!(error.diagnostics().len(), 1);
    assert_eq!(error.diagnostics()[0].code(), "invalid-function");
    assert_eq!(error.diagnostics()[0].position().to_string(), "2:7");

    // `sumgt` and `sumlt` need an integer threshold as their last argument.
    let error = BnetModel::parse("targets, factors\nA, sumgt(B, C)\n").unwrap_err();
    assert_eq!(error.diagnostics()[0].code(), "invalid-function");
    let error = BnetModel::parse("targets, factors\nA, sumlt(B, C)\n").unwrap_err();
    assert_eq!(error.diagnostics()[0].code(), "invalid-function");

    // An empty call has no argument at all.
    let error = BnetModel::parse("targets, factors\nA, any()\n").unwrap_err();
    assert_eq!(error.diagnostics()[0].code(), "invalid-function");
}
