//! Trap S1: the same expression text must parse to different trees in dialects that give the
//! operators different precedence or associativity. Both dialect fixtures live in `common` and
//! are built purely from the public data API — no change to this library was needed to express
//! them.

mod common;

use biodivine_lib_io_core::{Expression, Position, Span, parse_expression};

use common::{aeon_like, bnet_like, tabularqual_like};

fn ident(name: &str, column: usize) -> Expression {
    Expression::identifier(name, Span::new(column - 1, column))
}

#[test]
fn the_same_text_parses_to_different_trees_under_the_two_dialects() {
    // `a & b ^ c`: with `^` binding tighter (the first dialect) this is `a & (b ^ c)`; with `&`
    // binding tighter (the second) it is `(a & b) ^ c`.
    let aeon = aeon_like();
    let tq = tabularqual_like();

    let parsed_aeon = parse_expression(&aeon, "a & b ^ c")
        .expect("valid in both dialects")
        .into_value();
    let parsed_tq = parse_expression(&tq, "a & b ^ c")
        .expect("valid in both dialects")
        .into_value();

    let a = ident("a", 1);
    let b = ident("b", 5);
    let c = ident("c", 9);

    let tight_caret =
        Expression::infix(a.clone(), "&", Expression::infix(b.clone(), "^", c.clone()));
    let tight_amp = Expression::infix(Expression::infix(a, "&", b), "^", c);

    assert_eq!(
        parsed_aeon, tight_caret,
        "`^` must bind tighter in the first dialect"
    );
    assert_eq!(
        parsed_tq, tight_amp,
        "`&` must bind tighter in the second dialect"
    );
    assert_ne!(tight_caret, tight_amp, "the two trees must differ");
}

#[test]
fn associativity_is_dialect_data_too() {
    // In the first dialect `&` groups to the right: `a & b & c` is `a & (b & c)`.
    let aeon = aeon_like();
    let parsed = parse_expression(&aeon, "a & b & c")
        .expect("valid")
        .into_value();
    let a = ident("a", 1);
    let b = ident("b", 5);
    let c = ident("c", 9);
    assert_eq!(
        parsed,
        Expression::infix(a.clone(), "&", Expression::infix(b.clone(), "&", c.clone())),
    );

    // In the second dialect `&` groups to the left: `(a & b) & c`.
    let tq = tabularqual_like();
    let parsed = parse_expression(&tq, "a & b & c")
        .expect("valid")
        .into_value();
    assert_eq!(
        parsed,
        Expression::infix(Expression::infix(a, "&", b), "&", c),
    );
}

#[test]
fn printing_adds_the_minimal_parentheses_for_each_dialect() {
    let aeon = aeon_like();
    let tq = tabularqual_like();

    let a = ident("a", 1);
    let b = ident("b", 5);
    let c = ident("c", 9);

    // First dialect: `^` binds tighter than `&`, so the right operand of `a & ...` needs no
    // parentheses; but a left operand at equal precedence does.
    assert_eq!(
        aeon.print_expression(&Expression::infix(
            a.clone(),
            "&",
            Expression::infix(b.clone(), "^", c.clone())
        )),
        "a & b ^ c",
    );
    assert_eq!(
        aeon.print_expression(&Expression::infix(
            Expression::infix(a.clone(), "&", b.clone()),
            "&",
            c.clone()
        )),
        "(a & b) & c",
        "a right-associative operator needs parentheses around its left operand at equal precedence",
    );
    assert_eq!(
        aeon.print_expression(&Expression::prefix(
            "!",
            Expression::infix(a.clone(), "&", b.clone())
        )),
        "!(a & b)",
        "`!` binds tighter than `&`, so the operand needs parentheses",
    );

    // Second dialect: `&` binds tighter than `^`, so `(a & b) ^ c` keeps its parentheses and
    // `a & (b ^ c)` needs them around the right operand.
    assert_eq!(
        tq.print_expression(&Expression::infix(
            Expression::infix(a.clone(), "&", b.clone()),
            "^",
            c.clone()
        )),
        "a & b ^ c",
        "the bare text already means `(a & b) ^ c` here",
    );
    assert_eq!(
        tq.print_expression(&Expression::infix(
            a.clone(),
            "&",
            Expression::infix(b.clone(), "^", c.clone())
        )),
        "a & (b ^ c)",
    );
    assert_eq!(
        tq.print_expression(&Expression::prefix(
            "!",
            Expression::infix(a.clone(), "&", b.clone())
        )),
        "!a & b",
        "`!` binds looser than `&` here, so the operand needs no parentheses",
    );
    assert_eq!(
        tq.print_expression(&Expression::infix(
            Expression::prefix("!", a.clone()),
            "&",
            b.clone()
        )),
        "(!a) & b",
        "but `!` as an operand of `&` does need them, because it would otherwise take the whole sum",
    );
}

#[test]
fn comparison_binds_tighter_than_negation_in_the_second_dialect() {
    // The specification of the second dialect's shape gives comparisons the higher precedence:
    // `!a >= 0` is `!(a >= 0)`.
    let tq = tabularqual_like();
    let parsed = parse_expression(&tq, "!a >= 0")
        .expect("valid")
        .into_value();
    let a = ident("a", 2);
    let zero = Expression::literal("0", Span::new(7, 8));
    assert_eq!(
        parsed,
        Expression::prefix("!", Expression::infix(a, ">=", zero)),
    );
    assert_eq!(tq.print_expression(&parsed), "!a >= 0");
}

#[test]
fn calls_of_any_name_are_expressible_from_data() {
    // Uninterpreted functions, as in the first dialect: any name, any number of arguments.
    let aeon = aeon_like();
    let parsed = parse_expression(&aeon, "f(a, b)")
        .expect("valid")
        .into_value();
    let a = ident("a", 3);
    let b = ident("b", 6);
    assert_eq!(parsed, Expression::call("f", vec![a, b], Span::new(0, 0)),);
    assert_eq!(aeon.print_expression(&parsed), "f(a, b)");
    // Nested calls and zero-argument calls work too.
    assert!(parse_expression(&aeon, "f(g(a), h())").is_ok());
}

#[test]
fn fixed_arity_calls_are_expressible_from_data() {
    // Functions of fixed arity: the dialect declares them, the parser enforces the count.
    let bnet = bnet_like();
    let a = ident("a", 5);
    let b = ident("b", 8);
    let c = ident("c", 11);

    let parsed = parse_expression(&bnet, "all(a, b)")
        .expect("valid")
        .into_value();
    assert_eq!(
        parsed,
        Expression::call("all", vec![a.clone(), b.clone()], Span::new(0, 0))
    );
    let parsed = parse_expression(&bnet, "maj(a, b, c)")
        .expect("valid")
        .into_value();
    assert_eq!(
        parsed,
        Expression::call(
            "maj",
            vec![a.clone(), b.clone(), c.clone()],
            Span::new(0, 0)
        ),
    );

    // The wrong number of arguments is a diagnostic that names the function and points at the
    // call.
    let error = parse_expression(&bnet, "maj(a, b)").expect_err("maj takes three arguments");
    assert_eq!(error.first().code(), "function-arity-mismatch");
    assert!(error.first().message().contains("maj"));
    assert_eq!(error.first().position(), Position::new(1, 4));

    // A name that is not declared cannot be called.
    let error = parse_expression(&bnet, "f(a)").expect_err("f is not declared");
    assert_eq!(error.first().code(), "unknown-function");
    assert!(error.first().message().contains("f"));
}
