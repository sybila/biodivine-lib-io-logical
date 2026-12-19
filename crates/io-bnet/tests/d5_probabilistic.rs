//! Defect D5: probabilities and repeated targets parse; the model keeps them, so that the
//! converter (a later step) can refuse the conversion with a clear error.

use biodivine_lib_io_bnet::BnetModel;

fn parse(input: &str) -> BnetModel {
    BnetModel::parse(input).expect("valid input").into_value()
}

const PROBABILISTIC: &str = include_str!("../test-inputs/probabilistic.bnet");

#[test]
fn test_d5_probabilities_and_repeated_targets_parse() {
    let model = parse(PROBABILISTIC);
    // Two rules for `A`, each with its probability, in file order.
    let rules: Vec<_> = model.rules_for(&"A".parse().unwrap()).collect();
    assert_eq!(rules.len(), 2);
    assert_eq!(rules[0].probability(), Some(0.5));
    assert_eq!(rules[1].probability(), Some(0.5));
    // A rule without a probability keeps `None`.
    let b_rules: Vec<_> = model.rules_for(&"B".parse().unwrap()).collect();
    assert_eq!(b_rules.len(), 1);
    assert_eq!(b_rules[0].probability(), None);
    // The header declared the third column, and the model keeps that.
    assert!(
        model
            .to_string()
            .starts_with("targets, factors, probabilities\n")
    );
    assert_eq!(parse(&model.to_string()), model);
}

#[test]
fn test_d5_repeated_target_without_probabilities_parses() {
    // Uniform distribution is assumed by BoolNet; the syntax needs no probability column.
    let model = parse("targets, factors\nA, B\nA, C\nB, A\n");
    let rules: Vec<_> = model.rules_for(&"A".parse().unwrap()).collect();
    assert_eq!(rules.len(), 2);
    assert!(rules.iter().all(|r| r.probability().is_none()));
    assert_eq!(parse(&model.to_string()), model);
}

#[test]
fn test_d5_probability_outside_zero_one_is_an_error() {
    let error = BnetModel::parse("targets, factors\nA, B, 1.5\n").unwrap_err();
    assert_eq!(error.diagnostics().len(), 1);
    assert_eq!(error.diagnostics()[0].code(), "invalid-probability");
    assert_eq!(error.diagnostics()[0].position().to_string(), "2:7");

    let error = BnetModel::parse("targets, factors\nA, B, half\n").unwrap_err();
    assert_eq!(error.diagnostics()[0].code(), "invalid-probability");
}

#[test]
fn test_d5_a_probability_column_without_a_header_claim_is_fine() {
    // BoolNet does not require the header to declare the column; the rule keeps its
    // probability either way.
    let model = parse("targets, factors\nA, B, 0.25\nA, C, 0.75\n");
    let rules: Vec<_> = model.rules_for(&"A".parse().unwrap()).collect();
    assert_eq!(rules[0].probability(), Some(0.25));
    assert_eq!(rules[1].probability(), Some(0.75));
    assert_eq!(parse(&model.to_string()), model);
}
