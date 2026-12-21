//! The rules of the Transitions sheet: lexing, parsing, validation and printing.
//!
//! A rule is one cell of the Transitions sheet; its grammar is the one of the specification
//! (Tables 5 and 6 and the paragraph after them) and of the grammar document that ships with the
//! reference implementation. See [`crate::dialect`] for the operator table and
//! [`crate::rule::parser`] for the grammar; this module wires the two together and adds the two
//! checks that need the species list:
//!
//! - every name in a rule must be the id or the name of a species (`unknown-species`);
//! - a hand-built tree (one the model API accepts) must use the operators and the shapes of the
//!   format, or it could not be written and read back (`invalid-operator`,
//!   `invalid-comparison`, `invalid-literal`, `function-call`).

mod lexer;
mod parser;
mod printer;

use biodivine_lib_io_core::{Expression, Span};

pub(crate) use crate::rule::parser::parse;
pub(crate) use crate::rule::printer::print_expression;

/// A problem found while reading or checking one rule.
///
/// The span is relative to the text of the rule; the caller rebases it to the position of the
/// rule in its source and turns it into a diagnostic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RuleProblem {
    pub(crate) code: &'static str,
    pub(crate) span: Span,
    pub(crate) message: String,
}

/// Parses one rule syntactically.
///
/// See [`crate::rule::parser`] for the grammar and the diagnostics.
pub(crate) fn parse_rule(text: &str) -> Result<Expression, Vec<RuleProblem>> {
    parse(text)
}

/// Checks a parsed or hand-built rule against the format.
///
/// `resolve` answers whether a name is the id or the name of a species. Every problem carries a
/// span relative to the text the tree was parsed from (for a hand-built tree, spans are
/// meaningless and the message carries the position of the problem by other means).
pub(crate) fn check_rule(
    expression: &Expression,
    resolve: &dyn Fn(&str) -> bool,
) -> Vec<RuleProblem> {
    let mut problems = Vec::new();
    // The walk is iterative (an explicit stack), so a chain of a hundred thousand operators is
    // checked without touching the stack depth.
    let mut stack = vec![expression];
    while let Some(node) = stack.pop() {
        match node {
            Expression::Identifier { name, span } => {
                if !resolve(name) {
                    problems.push(RuleProblem {
                        code: "unknown-species",
                        span: *span,
                        message: format!(
                            "`{name}` is not the id nor the name of a species of the Species \
                             sheet",
                        ),
                    });
                }
            }
            Expression::Literal { text, span } => {
                if !is_level_literal(text) {
                    problems.push(RuleProblem {
                        code: "invalid-literal",
                        span: *span,
                        message: format!(
                            "`{text}` is not a constant of the format; a rule holds the levels \
                             0, 1, 2, … and the keywords TRUE and FALSE",
                        ),
                    });
                }
            }
            Expression::Call {
                name,
                arguments,
                span,
            } => {
                problems.push(RuleProblem {
                    code: "function-call",
                    span: *span,
                    message: format!(
                        "a rule has no function calls; `{name}` is not one of the format",
                    ),
                });
                stack.extend(arguments.iter().rev());
            }
            // The parser of the format never builds a conditional, so this branch cannot be
            // reached from a parsed rule; it keeps the walk total.
            Expression::Conditional {
                condition,
                on_true,
                on_false,
                ..
            } => {
                problems.push(RuleProblem {
                    code: "invalid-operator",
                    span: condition.span(),
                    message: "a rule has no conditional expression; the operators of the format \
                              are & | ^ ! ( ) and the comparisons"
                        .into(),
                });
                stack.push(on_false);
                stack.push(on_true);
                stack.push(condition);
            }
            Expression::Prefix { operator, operand } => {
                if operator != "!" {
                    problems.push(RuleProblem {
                        code: "invalid-operator",
                        span: operand.span(),
                        message: format!(
                            "`{operator}` is not an operator of the format; the only prefix \
                             operator is `!`",
                        ),
                    });
                }
                stack.push(operand);
            }
            Expression::Infix {
                left,
                operator,
                right,
            } => {
                if crate::dialect::is_comparison(operator) {
                    let shape_ok = matches!(**left, Expression::Identifier { .. })
                        && matches!(**right, Expression::Literal { .. })
                        && is_level_literal(right_text(right));
                    if !shape_ok {
                        problems.push(RuleProblem {
                            code: "invalid-comparison",
                            span: left.span(),
                            message: format!(
                                "a comparison holds a species name on the left and a level on \
                                 the right; `{operator}` does not",
                            ),
                        });
                    }
                } else if crate::dialect::precedence_of(operator).is_none() {
                    problems.push(RuleProblem {
                        code: "invalid-operator",
                        span: left.span(),
                        message: format!(
                            "`{operator}` is not an operator of the format; the operators are \
                             & | ^ ! ( ) and the comparisons >= > <= < = ==",
                        ),
                    });
                }
                stack.push(right);
                stack.push(left);
            }
        }
    }
    problems
}

/// Whether `text` is a constant a rule may hold: a level or one of the two keywords.
fn is_level_literal(text: &str) -> bool {
    text == "TRUE"
        || text == "FALSE"
        || (!text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()))
}

fn right_text(expression: &Expression) -> &str {
    match expression {
        Expression::Literal { text, .. } => text,
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_names_are_reported() {
        let tree = parse_rule("A & B").expect("valid");
        let problems = check_rule(&tree, &|name| name == "A");
        assert_eq!(problems.len(), 1);
        assert_eq!(problems[0].code, "unknown-species");
    }

    #[test]
    fn a_randomized_round_trip() {
        // Prints and parses are inverse: a generated tree prints to text that parses back to the
        // same tree. The generator is a fixed-seed xorshift, as in the shared layer, so the test
        // is deterministic.
        let mut state = 0x9E3779B97F4A7C15u64;
        let mut next = move |bound: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            usize::try_from(state % u64::try_from(bound).expect("a bound fits in u64"))
                .expect("the remainder fits in usize")
        };
        let names = ["a", "b", "c", "d", "my name", "NFκB complex", "x_1"];
        fn generate(
            depth: usize,
            names: &[&str],
            next: &mut impl FnMut(usize) -> usize,
        ) -> Expression {
            use biodivine_lib_io_core::Span;
            let span = Span::new(0, 1);
            if depth == 0 {
                return match next(4) {
                    0..=2 => Expression::identifier(names[next(names.len())], span),
                    _ => Expression::literal(["0", "1", "2", "TRUE", "FALSE"][next(5)], span),
                };
            }
            match next(6) {
                0 => Expression::prefix("!", generate(depth - 1, names, next)),
                1 | 2 => Expression::infix(
                    generate(depth - 1, names, next),
                    ["&", "|", "^"][next(3)],
                    generate(depth - 1, names, next),
                ),
                3 => Expression::infix(
                    Expression::identifier(names[next(names.len())], span),
                    [">=", "<", "=", "!="][next(4)],
                    Expression::literal(["0", "1", "2", "3"][next(4)], span),
                ),
                4 => Expression::infix(
                    generate(depth - 1, names, next),
                    "&",
                    Expression::infix(
                        Expression::identifier(names[next(names.len())], span),
                        ">=",
                        Expression::literal("2", span),
                    ),
                ),
                _ => generate(depth - 1, names, next),
            }
        }
        for _ in 0..2_000 {
            let tree = generate(6, &names, &mut next);
            let text = print_expression(&tree);
            let back = parse_rule(&text)
                .unwrap_or_else(|problems| panic!("`{text}` does not parse: {problems:?}"));
            assert_eq!(back, tree, "the round trip changed `{text}`");
        }
    }
}
