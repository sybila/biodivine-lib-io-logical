//! Defect D22: the order of iteration is deterministic — parsing and every iteration follow
//! the file, and no decision anywhere depends on the order of a hash container.

use biodivine_lib_io_bnet::BnetModel;

fn parse(input: &str) -> BnetModel {
    BnetModel::parse(input).expect("valid input").into_value()
}

const INPUT: &str = "targets, factors\n\
                     zeta, eta | theta\n\
                     alpha, zeta\n\
                     mid, alpha & zeta\n\
                     eta, mid\n\
                     theta, zeta | alpha\n";

#[test]
fn test_d22_parsing_and_printing_are_deterministic() {
    let first = parse(INPUT);
    for _ in 0..10 {
        let again = parse(INPUT);
        assert_eq!(again, first);
        assert_eq!(again.to_string(), first.to_string());
    }
}

#[test]
fn test_d22_iteration_order_is_the_file_order_never_a_hash_order() {
    let model = parse(INPUT);
    // The file order is deliberately not alphabetical and not reverse-alphabetical: a sorted or
    // hash-ordered reading would produce one of those instead.
    let variables: Vec<_> = model.variables().map(|v| v.as_str()).collect();
    assert_eq!(variables, ["zeta", "alpha", "mid", "eta", "theta"]);
    let rules: Vec<_> = model.rules().map(|r| r.target().as_str()).collect();
    assert_eq!(rules, ["zeta", "alpha", "mid", "eta", "theta"]);
    // And the printed file lists the variables in that order.
    let text = model.to_string();
    let positions: Vec<_> = text
        .lines()
        .skip(1)
        .map(|line| line.split(',').next().expect("a target").to_owned())
        .collect();
    assert_eq!(positions, ["zeta", "alpha", "mid", "eta", "theta"]);
}

#[test]
fn test_d22_two_models_that_differ_only_in_order_differ() {
    let one = parse("targets, factors\nA, B\nB, A\n");
    let other = parse("targets, factors\nB, A\nA, B\n");
    assert_ne!(one, other);
    assert_ne!(one.to_string(), other.to_string());
}
