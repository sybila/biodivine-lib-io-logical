use crate::dialect::dialect;
use biodivine_lib_io_core::{
    Diagnostic, Expression, ParseError, Severity, Span, TextInput, parse_expression_at,
};

/// Parses the update function in the given part of the input, and checks that it only uses the
/// functions and constants of the format.
pub(crate) fn parse_function(input: &TextInput, span: Span) -> Result<Expression, ParseError> {
    let function = parse_expression_at(dialect(), input, span)?.into_value();
    let mut problems = Vec::new();
    check(&function, &mut |code, span, message| {
        problems.push(Diagnostic::at(input, code, Severity::Error, span, message));
    });
    ParseError::new(problems).map_or(Ok(function), Err)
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
        Ok(parsed) if parsed == *function => Ok(()),
        Ok(_) => Err(format!(
            "`{}` has a different structure when it is read again",
            input.text()
        )),
        Err(error) => Err(error.first().message().to_owned()),
    }
}

/// Reports the calls and constants that are not a part of the format.
fn check(expression: &Expression, report: &mut impl FnMut(&'static str, Span, String)) {
    match expression {
        Expression::Literal { text, span } if text != "0" && text != "1" => {
            let message = format!("expected the constant `0` or `1`, found `{text}`");
            report("invalid-constant", *span, message);
        }
        Expression::Call {
            name,
            arguments,
            span,
        } => {
            let all_arguments = arguments.len();
            let mut arguments = arguments.as_slice();
            match name.as_str() {
                "all" | "any" | "maj" if arguments.is_empty() => {
                    let message = format!("the function `{name}` needs at least one argument");
                    report("invalid-function", *span, message);
                }
                "all" | "any" | "maj" => {}
                "sumgt" | "sumlt" => {
                    // The last argument is a number, not a constant.
                    let threshold = arguments.split_last();
                    if let Some((Expression::Literal { .. }, rest)) = threshold {
                        arguments = rest;
                    }
                    if arguments.is_empty() || arguments.len() == all_arguments {
                        let message = format!(
                            "the function `{name}` needs at least one argument and an integer \
                             after it"
                        );
                        report("invalid-function", *span, message);
                    }
                }
                "timeis" | "timegt" | "timelt" => {
                    let message = format!(
                        "`{name}` is temporal syntax, which is only a part of the extended format"
                    );
                    report("temporal-syntax", *span, message);
                    return;
                }
                _ => {
                    let message = format!(
                        "expected one of the functions `all`, `any`, `maj`, `sumgt` and `sumlt`, \
                         found `{name}`"
                    );
                    report("invalid-function", *span, message);
                }
            }
            for argument in arguments {
                check(argument, report);
            }
        }
        _ => {
            for child in expression.children() {
                check(child, report);
            }
        }
    }
}
