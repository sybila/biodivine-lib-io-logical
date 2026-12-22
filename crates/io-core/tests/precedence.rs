//! The same text has a different meaning in dialects that give the operators a different
//! precedence or associativity. The dialects are in `common`.

mod common;

use biodivine_lib_io_core::{Expression, Position, Span, parse_expression};

use common::{aeon_like, bnet_like, tabularqual_like};

fn and(left: Expression, right: Expression) -> Expression {
    Expression::nary("&", [left, right]).expect("there are operands")
}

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

    let tight_caret = and(a.clone(), Expression::infix(b.clone(), "^", c.clone()));
    let tight_amp = Expression::infix(and(a, b), "^", c);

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
    let [a, b, c] = [("a", 1), ("b", 5), ("c", 9)].map(|(name, column)| ident(name, column));
    let to_the_right =
        Expression::infix(a.clone(), "^", Expression::infix(b.clone(), "^", c.clone()));
    let to_the_left = Expression::infix(Expression::infix(a, "^", b), "^", c);

    for (dialect, same, other) in [
        (aeon_like(), &to_the_right, &to_the_left),
        (tabularqual_like(), &to_the_left, &to_the_right),
    ] {
        let parsed = parse_expression(&dialect, "a ^ b ^ c").expect("valid");
        assert_eq!(parsed.value(), same);
        assert_eq!(dialect.print_expression(same), "a ^ b ^ c");
        // The other grouping needs parentheses, and they are kept.
        let printed = dialect.print_expression(other);
        assert!(printed.contains('('), "{printed}");
        let parsed = parse_expression(&dialect, &printed).expect("valid");
        assert_eq!(parsed.value(), other);
    }
}

#[test]
fn the_grouping_of_an_nary_operator_is_not_kept() {
    let dialect = aeon_like();
    let chain = parse_expression(&dialect, "a & b & c & d").expect("valid");
    assert_eq!(chain.value().children().count(), 4);
    for text in [
        "(a & b) & (c & d)",
        "a & (b & (c & d))",
        "((a & b) & c) & d",
        "a & (b & c) & d",
    ] {
        let parsed = parse_expression(&dialect, text).expect("valid");
        assert_eq!(parsed.value(), chain.value(), "{text}");
        assert_eq!(dialect.print_expression(parsed.value()), "a & b & c & d");
    }
    // The other operator inside stays a separate chain.
    let mixed = parse_expression(&dialect, "a & (b | (c | d)) & e").expect("valid");
    assert_eq!(
        dialect.print_expression(mixed.value()),
        "a & (b | c | d) & e"
    );
    assert_eq!(mixed.value().children().count(), 3);
}

#[test]
fn printing_adds_the_necessary_parentheses_for_each_dialect() {
    let aeon = aeon_like();
    let tq = tabularqual_like();

    let a = ident("a", 1);
    let b = ident("b", 5);
    let c = ident("c", 9);

    // First dialect: `^` binds tighter than `&`, so the right operand of `a & ...` needs no
    // parentheses.
    assert_eq!(
        aeon.print_expression(&and(
            a.clone(),
            Expression::infix(b.clone(), "^", c.clone())
        )),
        "a & b ^ c",
    );
    assert_eq!(
        aeon.print_expression(&Expression::prefix("!", and(a.clone(), b.clone()))),
        "!(a & b)",
        "`!` binds tighter than `&`, so the operand needs parentheses",
    );

    // Second dialect: `&` binds tighter than `^`, so `(a & b) ^ c` keeps its parentheses and
    // `a & (b ^ c)` needs them around the right operand.
    assert_eq!(
        tq.print_expression(&Expression::infix(
            and(a.clone(), b.clone()),
            "^",
            c.clone()
        )),
        "a & b ^ c",
        "the bare text already means `(a & b) ^ c` here",
    );
    assert_eq!(
        tq.print_expression(&and(
            a.clone(),
            Expression::infix(b.clone(), "^", c.clone())
        )),
        "a & (b ^ c)",
    );
    assert_eq!(
        tq.print_expression(&Expression::prefix("!", and(a.clone(), b.clone()))),
        "!a & b",
        "`!` binds looser than `&` here, so the operand needs no parentheses",
    );
    assert_eq!(
        tq.print_expression(&and(Expression::prefix("!", a.clone()), b.clone())),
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
    assert_eq!(error.first().position(), Position::new(1, 1));

    // A name that is not declared cannot be called.
    let error = parse_expression(&bnet, "f(a)").expect_err("f is not declared");
    assert_eq!(error.first().code(), "unknown-function");
    assert!(error.first().message().contains("f"));
}
