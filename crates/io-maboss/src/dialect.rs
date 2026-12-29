use biodivine_lib_io_core::{
    Associativity, CallSpec, CharClass, Dialect, IdentifierSpec, NumberSpec, Operator,
};
use std::sync::LazyLock;

/// The rules for expressions in a `.bnd` file: how to write operators, names, numbers and calls.
///
/// Use it with [`parse_expression`](biodivine_lib_io_core::parse_expression) to read the value of
/// one attribute, and with [`Dialect::print_expression`] to write it.
///
/// In the expression, a parameter is an identifier that starts with `$`, and a reference to another
/// attribute of the node is an identifier that starts with `@`. The other ways to write an
/// operator, such as `AND` and `&&`, become the first one.
///
/// ```
/// use biodivine_lib_io_core::parse_expression;
/// use biodivine_lib_io_maboss::dialect;
///
/// let rate = parse_expression(dialect(), "(@logic AND NOT B) ? $up : 0.").expect("valid");
/// assert_eq!(dialect().print_expression(rate.value()), "@logic & !B ? $up : 0.");
/// ```
pub fn dialect() -> &'static Dialect {
    static DIALECT: LazyLock<Dialect> = LazyLock::new(|| {
        let or = Operator::nary("|", 2).with_alias("||").with_alias("or");
        let and = Operator::nary("&", 3).with_alias("&&").with_alias("and");
        Dialect::builder()
            .with_operator(left("^", 1).with_alias("xor"))
            .with_operator(or)
            .with_operator(and)
            .with_operator(left("==", 4))
            .with_operator(left("!=", 4))
            .with_operator(left("<", 5))
            .with_operator(left("<=", 5))
            .with_operator(left(">", 5))
            .with_operator(left(">=", 5))
            .with_operator(left("+", 6))
            .with_operator(left("-", 6))
            .with_operator(left("*", 7))
            .with_operator(left("/", 7))
            .with_operator(Operator::prefix("!", 8).with_alias("not"))
            .with_operator(Operator::prefix("-", 8))
            .with_operator(Operator::prefix("+", 8))
            .with_conditional()
            .with_identifier_spec(names())
            .with_numbers(NumberSpec::Real)
            .with_calls(CallSpec::any())
            .build()
            .expect("the dialect is valid")
    });
    &DIALECT
}

/// The rules for expressions in a `.cfg` file.
///
/// They have fewer operators than the [`dialect`] of `.bnd` files. MaBoSS also accepts hexadecimal
/// fractions such as `0x1.8p3` in this file, but this crate does not support them.
///
/// ```
/// use biodivine_lib_io_core::parse_expression;
/// use biodivine_lib_io_maboss::config_dialect;
///
/// assert!(parse_expression(config_dialect(), "$slow * 1e-3").is_ok());
/// assert!(parse_expression(config_dialect(), "$a & $b").is_err());
/// ```
pub fn config_dialect() -> &'static Dialect {
    static DIALECT: LazyLock<Dialect> = LazyLock::new(|| {
        Dialect::builder()
            .with_operator(left("^", 1))
            .with_operator(left("<", 5))
            .with_operator(left(">", 5))
            .with_operator(left("+", 6))
            .with_operator(left("-", 6))
            .with_operator(left("*", 7))
            .with_operator(left("/", 7))
            .with_operator(Operator::prefix("!", 8))
            .with_operator(Operator::prefix("-", 8))
            .with_operator(Operator::prefix("+", 8))
            .with_conditional()
            .with_identifier_spec(names())
            .with_numbers(NumberSpec::Real)
            .with_constants(["TRUE", "FALSE"])
            .with_calls(CallSpec::any())
            .build()
            .expect("the dialect is valid")
    });
    &DIALECT
}

fn left(symbol: &str, precedence: u8) -> Operator {
    Operator::binary(symbol, precedence, Associativity::Left)
}

/// The names in expressions, with the marks of parameters and of references.
fn names() -> IdentifierSpec {
    let plain = IdentifierSpec::default();
    let marks = CharClass::empty().with_char('$').with_char('@');
    IdentifierSpec::new(plain.first().clone().union(marks), plain.follow().clone())
}
