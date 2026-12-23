use biodivine_lib_io_core::{
    CharClass, Diagnostic, Dialect, Expression, IdentifierSpec, NumberSpec, Operator, ParseError,
    Severity, Span, TextInput, parse_expression_at,
};
use std::sync::LazyLock;

static DIALECT: LazyLock<Dialect> = LazyLock::new(|| {
    let first = CharClass::ascii_letters().union(CharClass::underscore());
    let follow = first.clone().union(CharClass::ascii_digits());
    let follow = follow.with_char('-').with_char(':');
    Dialect::builder()
        .with_operator(Operator::nary("|", 1))
        .with_operator(Operator::nary("&", 2))
        .with_operator(Operator::prefix("!", 3))
        .with_identifier_spec(IdentifierSpec::new(first, follow))
        .with_numbers(NumberSpec::None)
        .build()
        .expect("the dialect is valid")
});

/// The rules of the expressions in a file: `!` binds tightest, then `&`, then `|`.
///
/// Use it to parse or print a single expression of an [`ExpressionTerm`]. A reference to an edge,
/// such as `A:2`, is one identifier. [`GinsimModel::update_function`] replaces the references by
/// comparisons.
///
/// ```
/// use biodivine_lib_io_core::parse_expression;
/// use biodivine_lib_io_ginsim::dialect;
///
/// let expression = parse_expression(dialect(), "(!A) | (B:2 & C)").expect("valid");
/// assert_eq!(dialect().print_expression(expression.value()), "!A | B:2 & C");
/// ```
///
/// [`ExpressionTerm`]: crate::ExpressionTerm
/// [`GinsimModel::update_function`]: crate::GinsimModel::update_function
pub fn dialect() -> &'static Dialect {
    &DIALECT
}

/// Whether `id` can be the identifier of a variable that expressions can refer to.
pub(crate) fn is_valid_id(id: &str) -> bool {
    dialect().identifier().matches(id) && !id.contains(':')
}

/// Splits a reference into the variable and the level after the colon. Returns `None` when there is
/// something else than a level after the colon.
pub(crate) fn split_reference(reference: &str) -> Option<(&str, Option<u32>)> {
    match reference.rsplit_once(':') {
        None => Some((reference, None)),
        Some((variable, level)) => Some((variable, Some(level.parse().ok()?))),
    }
}

/// Parses an expression, and checks that all its references have the right form.
pub(crate) fn parse(input: &TextInput) -> Result<Expression, ParseError> {
    let span = Span::new(0, input.text().len());
    let expression = parse_expression_at(dialect(), input, span)?.into_value();
    let mut problems = Vec::new();
    check(&expression, input, &mut problems);
    ParseError::new(problems).map_or(Ok(expression), Err)
}

fn check(expression: &Expression, input: &TextInput, problems: &mut Vec<Diagnostic>) {
    if let Expression::Identifier { name, span } = expression
        && split_reference(name).is_none()
    {
        let message = format!("expected a level after the last colon of `{name}`");
        let severity = Severity::Error;
        problems.push(Diagnostic::at(
            input,
            "invalid-reference",
            severity,
            *span,
            message,
        ));
    }
    for child in expression.children() {
        check(child, input, problems);
    }
}
