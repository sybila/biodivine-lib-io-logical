//! Long and deeply nested expressions. Every operation must work on them with the default stack of
//! a thread (2 MiB), because a stack overflow aborts the whole process.

mod common;

use std::hash::{DefaultHasher, Hash, Hasher};

use biodivine_lib_io_core::{Dialect, Expression, Position, parse_expression};

use common::{aeon_like, tabularqual_like};

/// Parses `text` and applies every operation of [`Expression`] to the result.
fn check_all_operations(dialect: &Dialect, text: &str) {
    let expression = parse_expression(dialect, text)
        .expect("the depth is within the limit")
        .into_value();
    let printed = dialect.print_expression(&expression);
    let parsed_again = parse_expression(dialect, &printed)
        .expect("the printed form is valid")
        .into_value();
    let copy = expression.clone();
    assert_eq!(parsed_again, expression);
    assert_eq!(copy, expression);

    let hash = |expression: &Expression| {
        let mut hasher = DefaultHasher::new();
        expression.hash(&mut hasher);
        hasher.finish()
    };
    assert_eq!(hash(&parsed_again), hash(&expression));
    assert_eq!(copy.span(), expression.span());
    assert!(!format!("{expression:?}").is_empty());
    assert!(expression.depth() <= Expression::MAX_DEPTH);
}

fn nested(open: &str, close: &str, depth: usize) -> String {
    format!("{}a{}", open.repeat(depth), close.repeat(depth))
}

#[test]
fn every_operation_works_at_the_largest_depth() {
    let depth = Expression::MAX_DEPTH;
    // Negations, calls, a chain that groups to the right and one that groups to the left.
    let deepest = parse_expression(&aeon_like(), &nested("!", "", depth)).expect("valid");
    assert_eq!(deepest.value().depth(), depth);
    check_all_operations(&aeon_like(), &nested("!", "", depth));
    check_all_operations(&aeon_like(), &nested("f(", ")", depth));
    check_all_operations(&aeon_like(), &nested("a ^ ", "", depth));
    check_all_operations(&tabularqual_like(), &nested("", " ^ a", depth));
    // Two n-ary operators that alternate.
    check_all_operations(&aeon_like(), &nested("a & (b | (", "))", depth / 2));
}

#[test]
fn one_more_level_is_an_error() {
    let depth = Expression::MAX_DEPTH + 1;
    let inputs = [
        // The error is at the operator or the parenthesis that adds the last level.
        (aeon_like(), nested("!", "", depth), 1),
        (aeon_like(), nested("f(", ")", depth), 2),
        (aeon_like(), nested("a ^ ", "", depth), 3),
        (tabularqual_like(), nested("", " ^ a", depth), 4 * depth - 1),
        (
            aeon_like(),
            nested("a & (b | (", "))", depth),
            10 * (depth / 2) + 8,
        ),
    ];
    for (dialect, text, column) in inputs {
        let error = parse_expression(&dialect, &text).expect_err("the expression is too deep");
        assert_eq!(error.diagnostics().len(), 1);
        assert_eq!(error.first().code(), "expression-too-deep");
        assert_eq!(error.first().position(), Position::new(1, column));
    }
}

#[test]
fn parentheses_add_no_depth() {
    let dialect = aeon_like();
    let parsed = parse_expression(&dialect, &nested("(", ")", 100_000)).expect("valid");
    assert_eq!(dialect.print_expression(parsed.value()), "a");
}

#[test]
fn a_chain_has_any_number_of_operands_in_any_grouping() {
    const OPERANDS: usize = 100_000;
    let inputs = [
        format!("a{}", " & a".repeat(OPERANDS - 1)),
        nested("a & (", ")", OPERANDS - 1),
        nested("(", " & a)", OPERANDS - 1),
    ];
    for text in inputs {
        let parsed = parse_expression(&aeon_like(), &text).expect("valid");
        let Expression::Nary { operands, .. } = parsed.value() else {
            panic!("the expression is one chain");
        };
        assert_eq!(operands.len(), OPERANDS);
        check_all_operations(&aeon_like(), &text);
    }
}
