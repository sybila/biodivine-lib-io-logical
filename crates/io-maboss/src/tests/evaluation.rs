//! Tests of the values of expressions.

use super::{config_expression, expression};
use crate::{EvaluationError, Expression, Span, evaluate};

fn value(expression: &Expression) -> Result<f64, EvaluationError> {
    evaluate(expression, |name| match name {
        "$two" => Some(2.0),
        "A" => Some(1.0),
        "B" => Some(0.0),
        _ => None,
    })
}

#[test]
fn values_are_the_same_as_in_maboss() {
    for (text, expected) in [
        ("1 + 2 * 3 - 8 / 4", 5.0),
        ("-$two + +1.", -1.0),
        ("1e2 * .5", 50.0),
        ("(1 < 2) + (2 <= 2) + (2 > 2) + (3 >= 2)", 3.0),
        ("(1 == 1) + (1 != 1)", 1.0),
        ("A & -2 & 0.5", 1.0),
        ("A & B | B", 0.0),
        ("(A ^ 5) + (A ^ B)", 1.0),
        ("!A + !B + !!7", 2.0),
        // A value that is not a number counts as true.
        ("!(0 / 0) + (0 / 0 | 0)", 1.0),
        ("B ? 1 / 0 : 3", 3.0),
        ("A ? $two : 3", 2.0),
        ("1 / 0", f64::INFINITY),
        ("log(1) + exp(0)", 1.0),
    ] {
        assert_eq!(value(&expression(text)), Ok(expected), "{text}");
    }
    for (text, expected) in [("log(8, 2)", 3.0), ("exp(3, 2)", 8.0), ("log(exp(4))", 4.0)] {
        let value = value(&expression(text)).expect("valid");
        assert!((value - expected).abs() < 1e-9, "{text}");
    }
}

#[test]
fn a_config_has_hexadecimal_numbers() {
    for (text, expected) in [
        ("0x1.8p3", 12.0),
        ("0xFFp0", 255.0),
        ("0x.1P+4", 1.0),
        ("0x1.p-1", 0.5),
    ] {
        assert_eq!(value(&config_expression(text)), Ok(expected), "{text}");
    }
    let long = format!("0x1.{}p0", "0".repeat(300));
    assert_eq!(value(&config_expression(&long)), Ok(1.0));
    for text in ["0xp3", "0x.p3"] {
        let literal = Expression::literal(text, Span::new(0, 0));
        assert!(value(&literal).is_err(), "{text}");
    }
    let words = ["TRUE", "false"].map(|word| Expression::literal(word, Span::new(0, 0)));
    assert_eq!(words.map(|word| value(&word)), [Ok(1.0), Ok(0.0)]);
}

#[test]
fn unknown_parts_are_reported() {
    let unknown_name = |name: &str| EvaluationError::UnknownName {
        name: name.to_owned(),
    };
    let unknown_function = |name: &str| EvaluationError::UnknownFunction {
        name: name.to_owned(),
    };
    for (text, expected) in [
        ("A + $x", unknown_name("$x")),
        ("A ? 1 : @y", unknown_name("@y")),
        ("f(1)", unknown_function("f")),
        ("log()", unknown_function("log")),
        ("exp(1, 2, 3)", unknown_function("exp")),
    ] {
        assert_eq!(value(&expression(text)), Err(expected));
    }
    // The parser does not create such expressions.
    let one = || Expression::literal("1", Span::new(0, 0));
    let invalid = |text: &str| Expression::literal(text, Span::new(0, 0));
    for expression in [
        Expression::prefix("~", one()),
        Expression::infix(one(), "%", one()),
        Expression::nary("and", [one(), one()]).unwrap(),
        invalid("inf"),
        invalid("-1"),
        invalid("0x1"),
        invalid("0xgp1"),
        invalid("0x1p99999999999"),
    ] {
        let result = value(&expression);
        assert!(matches!(result, Err(EvaluationError::UnknownSymbol { .. })));
    }
}
