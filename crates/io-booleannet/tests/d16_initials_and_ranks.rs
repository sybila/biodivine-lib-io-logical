//! Defect D16: initial values and ranks are part of the model.
//!
//! The older readers of the format discarded both: ranks because they order a simulation,
//! initial values because they fix a starting state. Both belong to the file, and this crate
//! keeps them, prints them back, and round-trips them.

use biodivine_lib_io_booleannet::{BooleannetModel, InitialValue};

fn name(s: &str) -> biodivine_lib_io_booleannet::VariableName {
    s.parse().expect("a valid name")
}

#[test]
fn test_d16_ranks_are_part_of_the_model() {
    let model = BooleannetModel::parse("5: A* = B\n10: B* = A and B\n")
        .expect("valid")
        .into_value();
    let rules: Vec<_> = model.rules().collect();
    assert_eq!(rules[0].rank(), Some(5));
    assert_eq!(rules[1].rank(), Some(10));
    // A rule without a label has none; the file order decides, not the rank.
    let model = BooleannetModel::parse("A* = B\n")
        .expect("valid")
        .into_value();
    assert_eq!(model.rules().next().expect("one rule").rank(), None);
}

#[test]
fn test_d16_rank_order_is_the_file_order() {
    // Ranks 10, 2 and 5 in that order stay in that order: the model keeps what the file says,
    // and nothing sorts the rules.
    let input = "10: A* = B\n2: B* = A\n5: C* = A or B\n";
    let model = BooleannetModel::parse(input).expect("valid").into_value();
    let ranks: Vec<_> = model.rules().map(|r| r.rank()).collect();
    assert_eq!(ranks, [Some(10), Some(2), Some(5)]);
    assert_eq!(model.to_string(), input);
}

#[test]
fn test_d16_ranks_round_trip() {
    let input = "# ranks\n007: A* = not B\n1: B* = A\n";
    let model = BooleannetModel::parse(input).expect("valid").into_value();
    assert_eq!(model.rules().next().expect("one rule").rank(), Some(7));
    let printed = model.to_string();
    assert_eq!(printed, "# ranks\n7: A* = not B\n1: B* = A\n");
    let again = BooleannetModel::parse(&printed)
        .expect("still valid")
        .into_value();
    assert_eq!(again, model);
}

#[test]
fn test_d16_initial_values_are_part_of_the_model() {
    let model = BooleannetModel::parse("A = True\nB = False\nC = Random\n")
        .expect("valid")
        .into_value();
    assert_eq!(
        model.find_initial_value(&name("A")),
        Some(InitialValue::True)
    );
    assert_eq!(
        model.find_initial_value(&name("B")),
        Some(InitialValue::False)
    );
    assert_eq!(
        model.find_initial_value(&name("C")),
        Some(InitialValue::Random)
    );
    assert_eq!(model.find_initial_value(&name("D")), None);
    let values: Vec<_> = model
        .initial_values()
        .map(|(n, v)| (n.as_str().to_owned(), v))
        .collect();
    assert_eq!(
        values,
        [
            ("A".to_owned(), InitialValue::True),
            ("B".to_owned(), InitialValue::False),
            ("C".to_owned(), InitialValue::Random),
        ]
    );
}

#[test]
fn test_d16_chained_initial_values() {
    // `A = B = C = False` initialises all three variables; the chain is kept as written.
    let input = "A = B = C = False\n";
    let model = BooleannetModel::parse(input).expect("valid").into_value();
    for n in ["A", "B", "C"] {
        assert_eq!(
            model.find_initial_value(&name(n)),
            Some(InitialValue::False)
        );
    }
    // The variables of the chain are variables of the model, in the order written.
    let names: Vec<_> = model.variables().map(|v| v.as_str().to_owned()).collect();
    assert_eq!(names, ["A", "B", "C"]);
    assert_eq!(model.to_string(), input);
    let again = BooleannetModel::parse(&model.to_string())
        .expect("still valid")
        .into_value();
    assert_eq!(again, model);
}

#[test]
fn test_d16_random_initial_value_survives() {
    let model = BooleannetModel::parse("A = Random\n")
        .expect("valid")
        .into_value();
    assert_eq!(
        model.find_initial_value(&name("A")),
        Some(InitialValue::Random)
    );
    assert_eq!(model.to_string(), "A = Random\n");
}

#[test]
fn test_d16_initial_values_and_rules_of_one_variable() {
    // A variable can have an initial value and an update rule; both are kept.
    let input = "A = True\nA* = not A\n";
    let model = BooleannetModel::parse(input).expect("valid").into_value();
    assert_eq!(
        model.find_initial_value(&name("A")),
        Some(InitialValue::True)
    );
    assert_eq!(model.rules_for(&name("A")).count(), 1);
    assert_eq!(model.to_string(), input);
}

#[test]
fn test_d16_an_initial_value_that_is_not_a_literal_is_an_error() {
    // `A = B` does not end in a literal: it is an error, not a silent skip.
    let error = BooleannetModel::parse("A = B\n").expect_err("not a model");
    assert_eq!(error.first().code(), "invalid-initial-value");
    // A rank on an initial statement has no meaning: an error, not a silent drop.
    let error = BooleannetModel::parse("5: A = True\n").expect_err("not a model");
    assert_eq!(error.first().code(), "invalid-statement");
}

#[test]
fn test_d16_a_rank_too_large_is_an_error() {
    // The rank is a number the reader keeps; one that does not fit in a 64-bit integer is
    // reported, not truncated and not silently dropped.
    let error = BooleannetModel::parse("99999999999999999999: A* = B\n").expect_err("not a model");
    assert_eq!(error.first().code(), "invalid-label");
}
