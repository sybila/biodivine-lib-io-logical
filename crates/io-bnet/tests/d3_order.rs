//! Defect D3: the order of variables in `.bnet` is kept.

use biodivine_lib_io_bnet::BnetModel;

fn parse(input: &str) -> BnetModel {
    BnetModel::parse(input).expect("valid input").into_value()
}

#[test]
fn test_d3_rules_and_variables_keep_the_file_order() {
    // Deliberately not alphabetical: a sorted or hash-ordered reading would give another answer.
    let model = parse("targets, factors\nzeta, eta\nalpha, zeta\nmid, alpha\neta, mid\n");
    let targets: Vec<_> = model.rules().map(|r| r.target().as_str()).collect();
    assert_eq!(targets, ["zeta", "alpha", "mid", "eta"]);
    let variables: Vec<_> = model.variables().map(|v| v.as_str()).collect();
    assert_eq!(variables, ["zeta", "alpha", "mid", "eta"]);
    // Printing keeps the order, and the re-parse gives the same model.
    let text = model.to_string();
    let lines: Vec<_> = text.lines().skip(1).collect();
    assert_eq!(lines[0], "zeta, eta");
    assert_eq!(lines[3], "eta, mid");
    assert_eq!(parse(&text), model);
}

#[test]
fn test_d3_a_repeated_target_keeps_both_rules_in_order() {
    let model = parse("targets, factors\nA, B\nA, C\nB, A\n");
    let rules: Vec<_> = model.rules_for(&"A".parse().unwrap()).collect();
    assert_eq!(rules.len(), 2);
    // The two functions differ, and the order of the rules is the order of the file.
    let text = model.to_string();
    assert!(text.contains("A, B\nA, C\n"));
}
