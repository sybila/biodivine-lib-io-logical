use biodivine_lib_io_core::{CharClass, Dialect, IdentifierSpec, NumberSpec, Operator};
use std::sync::LazyLock;

static DIALECT: LazyLock<Dialect> = LazyLock::new(|| {
    let first = CharClass::ascii_letters()
        .union(CharClass::underscore())
        .with_char('+')
        .with_char('-');
    let follow = first.clone().union(CharClass::ascii_digits());
    // The aliases with the same word accept other letter cases.
    let or = Operator::nary("or", 1).with_alias("or");
    let and = Operator::nary("and", 2).with_alias("and");
    let not = Operator::prefix("not", 3).with_alias("not");
    Dialect::builder()
        .with_operator(or.with_alias("|").with_alias("||"))
        .with_operator(and.with_alias("&").with_alias("&&"))
        .with_operator(not.with_alias("!").with_alias("~"))
        .with_identifier_spec(IdentifierSpec::new(first, follow))
        .with_numbers(NumberSpec::Real)
        .build()
        .expect("the dialect is valid")
});

/// The rules of BooleanNet expressions: `not` binds tightest, then `and`, then `or`.
///
/// Use it to parse or print a single update function. Other ways to write an operator, such as `AND`
/// and `&`, are accepted, but the expression always contains `and`, `or` and `not`.
///
/// The constants `True`, `False` and `Random` are identifiers with these names. This is not
/// ambiguous, because a [`VariableName`] cannot be one of them. A [`BooleannetModel`] also accepts
/// them in another letter case, and changes them to these names. Numbers are not a part of the
/// format, but the dialect accepts them: see the code `number-outside-grammar` in the
/// [documentation of this crate](crate).
///
/// ```
/// use biodivine_lib_io_booleannet::{Expression, dialect};
/// use biodivine_lib_io_core::parse_expression;
///
/// let function = parse_expression(dialect(), "(not IL-2) or (True and c)").expect("valid");
/// assert_eq!(dialect().print_expression(function.value()), "not IL-2 or True and c");
///
/// let constant = parse_expression(dialect(), "True").expect("valid").into_value();
/// assert!(matches!(constant, Expression::Identifier { name, .. } if name == "True"));
/// ```
///
/// [`BooleannetModel`]: crate::BooleannetModel
/// [`VariableName`]: crate::VariableName
pub fn dialect() -> &'static Dialect {
    &DIALECT
}
