//! One enumerating test per Boolean text format: every operator, constant, comparison and call
//! the parser can produce, and the [`Condition`] it becomes. The mapping must be total — nothing
//! the parser yields may be skipped — and a construct that would change the dynamics is an error
//! rather than a guess.
//!
//! The tests need all three format converters, so they compile to nothing when any of their
//! features is off.

#![cfg(all(feature = "aeon", feature = "bnet", feature = "booleannet"))]

use biodivine_lib_io_aeon::AeonModel;
use biodivine_lib_io_bnet::BnetModel;
use biodivine_lib_io_booleannet::BooleannetModel;
use biodivine_lib_io_logical::{
    ComparisonOperator, Condition, Level, LogicalModel, VariableName, aeon, bnet, booleannet,
};

fn name(text: &str) -> VariableName {
    VariableName::new(text).unwrap()
}

/// The condition `x >= 1`: how a Boolean format reads a bare variable.
fn at_least_one(variable: &str) -> Condition {
    Condition::comparison(
        name(variable),
        ComparisonOperator::GreaterOrEqual,
        Level::new(1),
    )
}

/// The condition of the first term of `target`'s update function.
fn first_term_condition(logical: &LogicalModel, target: &str) -> Condition {
    logical
        .find_variable(&name(target))
        .expect("the variable is in the model")
        .update_function()
        .terms()
        .expect("the function is specified")
        .first()
        .expect("it has a term")
        .condition()
        .clone()
}

/// The condition of `x`'s update function in a `.aeon` model whose function is `expr`, with `a`
/// and `b` present as variables.
fn aeon_condition(expr: &str) -> Condition {
    let source = format!("a -> x\nb -> x\n$x: {expr}\n");
    let model = AeonModel::parse(&source).expect("valid .aeon").into_value();
    let logical = aeon::to_logical(&model).expect("converts").into_value();
    first_term_condition(&logical, "x")
}

/// The condition of `x`'s update function in a `.bnet` model whose function is `expr`.
fn bnet_condition(expr: &str) -> Condition {
    let source = format!("targets, factors\nx, {expr}\n");
    let model = BnetModel::parse(&source).expect("valid .bnet").into_value();
    let logical = bnet::to_logical(&model).expect("converts").into_value();
    first_term_condition(&logical, "x")
}

/// The condition of `x`'s update function in a BooleanNet model whose function is `expr`, with
/// `a` and `b` present as identity inputs.
fn booleannet_condition(expr: &str) -> Condition {
    let source = format!("a* = a\nb* = b\nx* = {expr}\n");
    let model = BooleannetModel::parse(&source)
        .expect("valid BooleanNet")
        .into_value();
    let logical = booleannet::to_logical(&model)
        .expect("converts")
        .into_value();
    first_term_condition(&logical, "x")
}

/// The `.aeon` mapping: constants in every spelling, the six operators, variables, and calls of
/// uninterpreted function parameters. `^`, `=>` and `<=>` are expanded (and reported); the common
/// condition has no counterpart for them.
#[test]
fn aeon_expression_mapping_is_total() {
    // Constants, in every spelling the format reads.
    assert!(matches!(aeon_condition("true"), Condition::True));
    assert!(matches!(aeon_condition("1"), Condition::True));
    assert!(matches!(aeon_condition("True"), Condition::True));
    assert!(matches!(aeon_condition("false"), Condition::False));
    assert!(matches!(aeon_condition("0"), Condition::False));
    assert!(matches!(aeon_condition("False"), Condition::False));

    // A bare variable is exactly `a >= 1`; negation is the only prefix operator.
    assert_eq!(aeon_condition("a"), at_least_one("a"));
    assert!(matches!(aeon_condition("!a"), Condition::Not(_)));

    // Conjunction and disjunction.
    assert!(matches!(
        aeon_condition("a & b"),
        Condition::And(ref parts) if parts.len() == 2
    ));
    assert!(matches!(
        aeon_condition("a | b"),
        Condition::Or(ref parts) if parts.len() == 2
    ));

    // `^`, `=>` and `<=>` expand into the Boolean structure they mean.
    // a ^ b  ==  (a & !b) | (!a & b)
    assert!(matches!(
        aeon_condition("a ^ b"),
        Condition::Or(ref parts)
            if parts.len() == 2
                && matches!(&parts[0], Condition::And(a) if a.len() == 2)
                && matches!(&parts[1], Condition::And(b) if b.len() == 2)
    ));
    // a => b  ==  !a | b
    assert!(matches!(
        aeon_condition("a => b"),
        Condition::Or(ref parts)
            if parts.len() == 2
                && matches!(&parts[0], Condition::Not(_))
                && matches!(&parts[1], Condition::Comparison { .. })
    ));
    // a <=> b  ==  (a & b) | (!a & !b)
    assert!(matches!(
        aeon_condition("a <=> b"),
        Condition::Or(ref parts)
            if parts.len() == 2
                && matches!(&parts[0], Condition::And(a) if a.len() == 2)
                && matches!(&parts[1], Condition::And(b) if b.len() == 2)
    ));

    // A bare name that is not a variable is a zero-arity function parameter; a call is a call.
    assert!(matches!(
        aeon_condition("p"),
        Condition::Call { ref function, ref arguments }
            if function == "p" && arguments.is_empty()
    ));
    assert!(matches!(
        aeon_condition("f(a, b)"),
        Condition::Call { ref function, ref arguments }
            if function == "f" && arguments.len() == 2
    ));
}

/// The `.bnet` mapping: the constants `0` and `1`, the operators `!`, `&`, `|`, `=>`, and the
/// defined functions. `all` and `any` expand into the conjunction and disjunction they mean;
/// `maj`, `sumgt` and `sumlt` count, which the common condition cannot hold, and are errors.
#[test]
fn bnet_expression_mapping_is_total() {
    assert!(matches!(bnet_condition("1"), Condition::True));
    assert!(matches!(bnet_condition("0"), Condition::False));
    assert_eq!(bnet_condition("a"), at_least_one("a"));
    assert!(matches!(bnet_condition("!a"), Condition::Not(_)));
    assert!(matches!(
        bnet_condition("a & b"),
        Condition::And(ref parts) if parts.len() == 2
    ));
    assert!(matches!(
        bnet_condition("a | b"),
        Condition::Or(ref parts) if parts.len() == 2
    ));
    // a => b expands to !a | b.
    assert!(matches!(
        bnet_condition("a => b"),
        Condition::Or(ref parts) if parts.len() == 2
    ));
    // all(a, b) expands to the conjunction.
    assert!(matches!(
        bnet_condition("all(a, b)"),
        Condition::And(ref parts) if parts.len() == 2
    ));
    // any(a, b) expands to the disjunction.
    assert!(matches!(
        bnet_condition("any(a, b)"),
        Condition::Or(ref parts) if parts.len() == 2
    ));

    // maj, sumgt and sumlt count: they are errors, not guesses.
    for expr in ["maj(a, b)", "sumgt(a, b, 1)", "sumlt(a, b, 1)"] {
        let source = format!("targets, factors\nx, {expr}\n");
        let model = BnetModel::parse(&source).expect("parses").into_value();
        let error = bnet::to_logical(&model).expect_err(&format!("{expr} must be an error"));
        assert!(
            error
                .entries()
                .iter()
                .any(|e| e.code() == "function-not-expressible"),
            "{expr} must report function-not-expressible, got {:?}",
            error.entries()
        );
    }
}

/// The BooleanNet mapping: the constants `True` and `False`, the operators `not`, `and`, `or`,
/// variables (including names with a `+`), and `Random`, which has no Boolean value.
#[test]
fn booleannet_expression_mapping_is_total() {
    assert!(matches!(booleannet_condition("True"), Condition::True));
    assert!(matches!(booleannet_condition("False"), Condition::False));
    assert_eq!(booleannet_condition("a"), at_least_one("a"));
    assert!(matches!(booleannet_condition("not a"), Condition::Not(_)));
    assert!(matches!(
        booleannet_condition("a and b"),
        Condition::And(ref parts) if parts.len() == 2
    ));
    assert!(matches!(
        booleannet_condition("a or b"),
        Condition::Or(ref parts) if parts.len() == 2
    ));
    // A name with a `+` is a variable like any other.
    let source = "Ca2+c* = Ca2+c\nx* = Ca2+c\n".to_owned();
    let model = BooleannetModel::parse(&source)
        .expect("parses")
        .into_value();
    let logical = booleannet::to_logical(&model)
        .expect("converts")
        .into_value();
    assert!(logical.find_variable(&name("Ca2+c")).is_some());

    // Random has no Boolean value: an error.
    let source = "x* = Random\n".to_owned();
    let model = BooleannetModel::parse(&source)
        .expect("parses")
        .into_value();
    let error = booleannet::to_logical(&model).expect_err("Random must be an error");
    assert!(
        error
            .entries()
            .iter()
            .any(|e| e.code() == "undefined-constant"),
        "Random must report undefined-constant, got {:?}",
        error.entries()
    );
}

/// A `.bnet` file defines its variables by its rules, and the common model keeps the order of
/// its source: forward references (a rule whose function names a variable whose own rule comes
/// later) do not move that variable. Names that appear only inside functions — inputs the file
/// references without a rule — follow, in the order of their first appearance.
#[test]
fn bnet_to_logical_keeps_the_order_of_the_file() {
    // `C` is referenced by the rule of `A`, whose target rule comes later; `D` has no rule.
    let model = BnetModel::parse("targets, factors\nA, B & C\nB, C\nC, D\n")
        .expect("parses")
        .into_value();
    let logical = bnet::to_logical(&model).expect("converts").into_value();
    let order: Vec<&str> = logical
        .variables()
        .iter()
        .map(|variable| variable.identifier().as_str())
        .collect();
    // The targets keep the file order; `D`, which only a function references, follows.
    assert_eq!(order, ["A", "B", "C", "D"]);

    // An input the file references without a rule follows the defined variables.
    let model = BnetModel::parse("targets, factors\nA, D\nB, C\n")
        .expect("parses")
        .into_value();
    let logical = bnet::to_logical(&model).expect("converts").into_value();
    let order: Vec<&str> = logical
        .variables()
        .iter()
        .map(|variable| variable.identifier().as_str())
        .collect();
    assert_eq!(order, ["A", "B", "D", "C"]);
}
