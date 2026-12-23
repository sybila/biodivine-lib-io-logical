use biodivine_lib_io_core::{Associativity, Dialect, NumberSpec, Operator};
use std::sync::LazyLock;

/// The operators that compare a species with a level. The second value is the operator that is
/// stored in the model.
pub(crate) const COMPARISONS: [(&str, &str); 8] = [
    (">=", ">="),
    (">", ">"),
    ("<=", "<="),
    ("<", "<"),
    ("=", "="),
    ("!=", "!="),
    ("==", "="),
    (":", ">="),
];

static DIALECT: LazyLock<Dialect> = LazyLock::new(|| {
    let mut builder = Dialect::builder()
        .with_operator(Operator::nary("|", 1))
        .with_operator(Operator::binary("^", 2, Associativity::Left))
        .with_operator(Operator::nary("&", 3))
        .with_operator(Operator::prefix("!", 4))
        .with_numbers(NumberSpec::Integer)
        .with_constants(["TRUE", "FALSE", "True", "False", "true", "false"])
        .with_quoted_identifiers();
    for (symbol, _) in COMPARISONS {
        builder = builder.with_operator(Operator::binary(symbol, 5, Associativity::NonAssociative));
    }
    builder.build().expect("the dialect is valid")
});

/// The rules of the expressions in the column `Rule`: comparisons bind tightest, then `!`, then
/// `&`, then `^`, then `|`.
///
/// Use it to parse or print a single rule. A comparison such as `A >= 2` is an
/// [`Expression::Infix`] with an identifier and a literal. The dialect is more general than the
/// format, because it also allows comparisons of other expressions. [`Transition::new`] checks this,
/// and replaces the alternative forms `A:2` and `A == 2` by `A >= 2` and `A = 2`.
///
/// ```
/// use biodivine_lib_io_core::parse_expression;
/// use biodivine_lib_io_tabular_qual::dialect;
///
/// let rule = parse_expression(dialect(), "(!\"NF-kB\") | (B >= 2 & C)").expect("valid");
/// assert_eq!(dialect().print_expression(rule.value()), "!\"NF-kB\" | B >= 2 & C");
/// ```
///
/// [`Expression::Infix`]: crate::Expression::Infix
/// [`Transition::new`]: crate::Transition::new
pub fn dialect() -> &'static Dialect {
    &DIALECT
}
