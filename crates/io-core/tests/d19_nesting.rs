//! Nesting depth: the limit counts grouping constructs (open parentheses, call argument lists,
//! prefix-operator applications), not the length of a chain of binary operators. Exceeding the
//! limit is the `nesting-too-deep` diagnostic — never a panic and never a stack overflow.
//!
//! The test named after defect D19 reproduces the input that used to abort a process: twenty
//! thousand nested parentheses.

mod common;

use biodivine_lib_io_core::{Dialect, Operator, Position, parse_expression};

use common::aeon_like;

fn nested_parens(depth: usize) -> String {
    let mut input = String::new();
    input.push_str(&"(".repeat(depth));
    input.push('a');
    input.push_str(&")".repeat(depth));
    input
}

#[test]
fn test_d19_twenty_thousand_nested_parentheses_are_a_diagnostic_not_an_abort() {
    let dialect = aeon_like();
    let input = nested_parens(20_000);
    let error = parse_expression(&dialect, &input).expect_err("the nesting limit is exceeded");
    assert_eq!(error.first().code(), "nesting-too-deep");
    // The diagnostic points at the 1,001st `(`, the one that exceeds the default limit.
    assert_eq!(error.first().position(), Position::new(1, 1001));
    assert!(
        error
            .diagnostics()
            .iter()
            .all(|d| d.code() == "nesting-too-deep")
    );
}

#[test]
fn nesting_at_the_limit_is_accepted_and_one_construct_more_is_rejected() {
    let dialect = aeon_like();
    assert_eq!(dialect.nesting_limit(), 1_000);

    // Exactly 1,000 open parentheses: accepted.
    let parsed = parse_expression(&dialect, &nested_parens(1_000));
    assert!(
        parsed.is_ok(),
        "1,000 levels of parentheses are within the limit"
    );

    // One more: the `nesting-too-deep` diagnostic.
    let error = parse_expression(&dialect, &nested_parens(1_001)).expect_err("over the limit");
    assert_eq!(error.first().code(), "nesting-too-deep");
    assert_eq!(error.first().position(), Position::new(1, 1001));
}

#[test]
fn the_nesting_limit_is_dialect_data() {
    let dialect = Dialect::builder()
        .with_operator(Operator::binary(
            "&",
            1,
            biodivine_lib_io_core::Associativity::Right,
        ))
        .with_nesting_limit(3)
        .build()
        .expect("valid");
    assert_eq!(dialect.nesting_limit(), 3);
    assert!(parse_expression(&dialect, "((a))").is_ok());
    assert!(
        parse_expression(&dialect, "(((a)))").is_ok(),
        "three open parentheses are exactly at the limit",
    );
    let error = parse_expression(&dialect, "((((a))))").expect_err("over the limit of 3");
    assert_eq!(error.first().code(), "nesting-too-deep");
    assert_eq!(error.first().position(), Position::new(1, 4));
}

#[test]
fn prefix_operator_chains_nest_too() {
    let dialect = aeon_like();
    // A chain of prefix operators is a chain of grouping constructs.
    let mut input = "!".repeat(1_000);
    input.push('a');
    assert!(parse_expression(&dialect, &input).is_ok());

    let mut input = "!".repeat(1_001);
    input.push('a');
    let error = parse_expression(&dialect, &input).expect_err("over the limit");
    assert_eq!(error.first().code(), "nesting-too-deep");
}

#[test]
fn call_argument_lists_nest_too() {
    let dialect = aeon_like(); // any name may be called
    let mut input = "f(".repeat(1_000);
    input.push('a');
    input.push_str(&")".repeat(1_000));
    assert!(parse_expression(&dialect, &input).is_ok());

    let mut input = "f(".repeat(1_001);
    input.push('a');
    input.push_str(&")".repeat(1_001));
    let error = parse_expression(&dialect, &input).expect_err("over the limit");
    assert_eq!(error.first().code(), "nesting-too-deep");
}

#[test]
fn a_long_flat_chain_is_not_nesting() {
    // A hundred thousand operands of one right-associative operator: the tree is a hundred
    // thousand levels deep, but nothing nests, so the limit does not apply. (The full pipeline
    // — parse, print, compare, clone, drop — is checked in `deep_chain.rs`.)
    let dialect = aeon_like();
    let input = "a & ".repeat(100_000) + "a";
    let parsed = parse_expression(&dialect, &input).expect("a flat chain nests at depth one");
    assert!(parsed.warnings().is_empty());
}
