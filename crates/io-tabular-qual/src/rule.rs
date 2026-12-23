use crate::dialect::{COMPARISONS, dialect};
use biodivine_lib_io_core::{Expression, Span, parse_expression};

/// A problem in a rule. The span refers to the text of the rule.
pub(crate) struct RuleProblem {
    pub(crate) code: String,
    pub(crate) span: Span,
    pub(crate) message: String,
}

/// Parses the text of a rule. The names in the result are not checked.
pub(crate) fn parse_rule(text: &str) -> Result<Expression, Vec<RuleProblem>> {
    let rule = parse_expression(dialect(), text).map_err(|error| {
        let to_problem = |problem: &biodivine_lib_io_core::Diagnostic| RuleProblem {
            code: problem.code().to_owned(),
            span: problem.span(),
            message: problem.message().to_owned(),
        };
        error
            .diagnostics()
            .iter()
            .map(to_problem)
            .collect::<Vec<_>>()
    })?;
    let mut problems = Vec::new();
    let rule = normalize(rule.into_value(), &mut problems);
    if problems.is_empty() {
        Ok(rule)
    } else {
        Err(problems)
    }
}

/// Checks that `rule` can be written to a file and read again, and returns it in the form that
/// the model stores. If it cannot, returns the reason.
pub(crate) fn check_rule(rule: Expression) -> Result<Expression, String> {
    if rule.depth() > Expression::MAX_DEPTH {
        return Err(format!(
            "more than {} operators contain each other",
            Expression::MAX_DEPTH
        ));
    }
    let text = dialect().print_expression(&rule);
    let first_message = |problems: Vec<RuleProblem>| {
        let first = problems.into_iter().next();
        first.map(|problem| problem.message).unwrap_or_default()
    };
    let parsed = parse_rule(&text).map_err(first_message)?;
    // The text is valid, so there is nothing to report here.
    let rule = normalize(rule, &mut Vec::new());
    if parsed == rule {
        Ok(rule)
    } else {
        Err(format!(
            "`{text}` has a different structure when it is read again"
        ))
    }
}

/// The names of the species in `rule`, with their spans.
pub(crate) fn references<'a>(rule: &'a Expression, found: &mut Vec<(&'a str, Span)>) {
    if let Expression::Identifier { name, span } = rule {
        found.push((name, *span));
    }
    for child in rule.children() {
        references(child, found);
    }
}

/// Replaces alternative forms of comparisons and constants, and reports the parts that are valid
/// in the dialect, but not in the format.
fn normalize(rule: Expression, problems: &mut Vec<RuleProblem>) -> Expression {
    match rule {
        Expression::Literal { text, span } => {
            let text = text.to_ascii_uppercase();
            if !matches!(text.as_str(), "TRUE" | "FALSE") && text.parse::<u32>().is_err() {
                problems.push(RuleProblem {
                    code: "invalid-constant".to_owned(),
                    span,
                    message: format!(
                        "expected `TRUE`, `FALSE` or a level that is at most {}, found `{text}`",
                        u32::MAX
                    ),
                });
            }
            Expression::Literal { text, span }
        }
        Expression::Prefix { operator, operand } => {
            Expression::prefix(operator, normalize(*operand, problems))
        }
        Expression::Nary { operator, operands } => Expression::Nary {
            operator,
            operands: operands
                .into_iter()
                .map(|operand| normalize(operand, problems))
                .collect(),
        },
        Expression::Infix {
            left,
            operator,
            right,
        } => {
            let comparison = COMPARISONS.iter().find(|(symbol, _)| *symbol == operator);
            let Some((_, stored)) = comparison else {
                let left = normalize(*left, problems);
                return Expression::infix(left, operator, normalize(*right, problems));
            };
            let has_species = matches!(*left, Expression::Identifier { .. });
            let has_level = matches!(
                &*right,
                Expression::Literal { text, .. } if text.parse::<u32>().is_ok()
            );
            if !has_species || !has_level {
                problems.push(RuleProblem {
                    code: "invalid-comparison".to_owned(),
                    span: Span::new(left.span().start(), right.span().end()),
                    message: format!(
                        "expected a species on the left side of `{operator}` and a level on the \
                         right side"
                    ),
                });
            }
            Expression::infix(*left, *stored, *right)
        }
        other => other,
    }
}
