use crate::dialect::{dialect, is_constant, is_legacy_constant};
use biodivine_lib_io_core::{
    Diagnostic, Expression, ParseError, Parsed, Severity, Span, TextInput, parse_expression_at,
};

/// Parses the update function in the given part of the input, and checks everything that does not
/// depend on the rest of the model.
pub(crate) fn parse_function(
    input: &TextInput,
    span: Span,
) -> Result<Parsed<Expression>, ParseError> {
    let function = parse_expression_at(dialect(), input, span)?.into_value();
    let mut diagnostics = Vec::new();
    visit_names(&function, &mut |name, arguments, span| {
        let (code, severity, message) = if arguments.is_some() && is_constant(name) {
            let message = format!("`{name}` is a constant, so it cannot be called as a function");
            ("constant-name", Severity::Error, message)
        } else if is_legacy_constant(name) {
            let message = format!(
                "`{name}` is not a part of the grammar, but it is accepted; the constant is `{}`",
                name.to_lowercase()
            );
            ("constant-outside-grammar", Severity::Warning, message)
        } else {
            return;
        };
        diagnostics.push(Diagnostic::at(input, code, severity, span, message));
    });
    Parsed::from_diagnostics(function, diagnostics)
}

/// Checks that `function` can be written to a file and read again. If not, returns the reason.
pub(crate) fn check_function(function: &Expression) -> Result<(), String> {
    if function.depth() > Expression::MAX_DEPTH {
        return Err(format!(
            "more than {} operators and calls contain each other",
            Expression::MAX_DEPTH
        ));
    }
    let input = TextInput::new(&dialect().print_expression(function));
    match parse_function(&input, Span::new(0, input.text().len())) {
        Ok(parsed) if parsed.value() == function => Ok(()),
        Ok(_) => Err(format!(
            "`{}` has a different structure when it is read again",
            input.text()
        )),
        Err(error) => Err(error.first().message().to_owned()),
    }
}

/// Visits every name in the order of the text, together with the number of arguments if it is
/// called.
pub(crate) fn visit_names<'a>(
    expression: &'a Expression,
    visit: &mut impl FnMut(&'a str, Option<usize>, Span),
) {
    match expression {
        Expression::Identifier { name, span } => visit(name, None, *span),
        Expression::Call {
            name,
            arguments,
            span,
        } => visit(name, Some(arguments.len()), *span),
        _ => {}
    }
    for child in expression.children() {
        visit_names(child, visit);
    }
}
