use biodivine_lib_io_core::{CharClass, Dialect, IdentifierSpec, NumberSpec, Operator};
use std::sync::LazyLock;

static DIALECT: LazyLock<Dialect> = LazyLock::new(|| {
    let first = CharClass::ascii_letters()
        .union(CharClass::underscore())
        .with_char('+')
        .with_char('-');
    let follow = first.clone().union(CharClass::ascii_digits());
    Dialect::builder()
        .with_operator(Operator::nary("or", 1))
        .with_operator(Operator::nary("and", 2))
        .with_operator(Operator::prefix("not", 3))
        .with_identifier_spec(IdentifierSpec::new(first, follow))
        .with_numbers(NumberSpec::Real)
        .build()
        .expect("the dialect is valid")
});

/// The rules of BooleanNet expressions: `not` binds tightest, then `and`, then `or`.
///
/// Use it to parse or print a single update function.
///
/// The constants `True`, `False` and `Random` are identifiers with these names. This is not
/// ambiguous, because a [`VariableName`] cannot be one of them. Numbers are not a part of the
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
/// [`VariableName`]: crate::VariableName
pub fn dialect() -> &'static Dialect {
    &DIALECT
}
