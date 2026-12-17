//! The parser of a TabularQual rule: an iterative shunting-yard loop that builds the expression
//! trees of `biodivine-lib-io-core`.
//!
//! The grammar, from the specification (Tables 5 and 6, the paragraph after them, and the
//! grammar document):
//!
//! ```text
//! Rule       = Or;
//! Or         = Xor { "|" Xor };
//! Xor        = And { "^" And };
//! And        = Not { "&" Not };
//! Not        = "!" Not | Comparison;
//! Comparison = Name [ (">=" | ">" | "<=" | "<" | "=" | "==" | "!=") Level ]
//!            | Name ":" Level;              (* the shorthand: `A:2` reads `A >= 2` *)
//! Name       = Ident | QuotedName;
//! Level      = Integer;
//! Primary    = Name | Level | "TRUE" | "FALSE" | "(" Rule ")";
//! ```
//!
//! with the precedence of [`crate::dialect`]: comparisons bind tightest and form atomic terms,
//! then `!`, then `&`, then `^`, then `|`; every binary operator groups to the left. In
//! particular `!A >= 2` is `!(A >= 2)` (defect T2 of the reference implementation, which puts `!`
//! above comparisons and then rejects the trailing `>= 2`), and `a & b ^ c` is `(a & b) ^ c`
//! (trap S1: the opposite holds in `.aeon`).
//!
//! A comparison is read where an operand is read, never from the operator stack: its right side
//! must be a level, and two comparisons may not chain. The work is a loop over two explicit
//! stacks, so no input can overflow the stack; the trees themselves print, compare, clone and
//! drop iteratively as well.

use biodivine_lib_io_core::{Expression, Span};

use crate::rule::RuleProblem;
use crate::rule::lexer::{self, Kind, Tok};

/// One item on the operator stack.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OpItem {
    /// The prefix operator `!`.
    Not,
    /// A binary operator, as written.
    Binary(&'static str, u8),
    /// An opening parenthesis, waiting for its closing one.
    Paren,
}

/// Parses one rule.
///
/// Returns the tree, or every problem found; when the problems are not empty there is no tree.
/// Spans are byte ranges in `text`.
pub(crate) fn parse(text: &str) -> Result<Expression, Vec<RuleProblem>> {
    let (toks, mut problems) = lexer::lex(text);
    if !problems.is_empty() {
        return Err(problems);
    }

    let mut operands: Vec<Expression> = Vec::new();
    let mut operators: Vec<OpItem> = Vec::new();
    let mut depth = 0usize;
    let mut index = 0usize;
    // The end of the last token read: the position the trailing errors point at. It is tracked
    // because `Expression::span()` walks a whole subtree, and calling it once per operator would
    // make a chain of a hundred thousand negations quadratic.
    let mut last_end = 0usize;

    // Applies one operator that was just popped off the operator stack; on a missing operand it
    // records the problem.
    macro_rules! apply {
        ($item:expr, $at:expr) => {
            match $item {
                OpItem::Not => match operands.pop() {
                    Some(operand) => {
                        operands.push(Expression::prefix("!", operand));
                    }
                    None => problems.push(RuleProblem {
                        code: "unexpected-end-of-input",
                        span: Span::new($at, $at + 1),
                        message: "`!` without an operand".into(),
                    }),
                },
                OpItem::Binary(symbol, _) => match (operands.pop(), operands.pop()) {
                    (Some(right), Some(left)) => {
                        operands.push(Expression::infix(left, symbol, right));
                    }
                    (Some(_), None) | (None, _) => problems.push(RuleProblem {
                        code: "unexpected-end-of-input",
                        span: Span::new($at, $at + 1),
                        message: format!("the operator `{symbol}` is missing an operand"),
                    }),
                },
                OpItem::Paren => {}
            }
        };
    }

    while index < toks.len() {
        let tok = &toks[index];
        last_end = tok.end;
        match &tok.kind {
            Kind::Ident | Kind::QuotedName | Kind::True | Kind::False | Kind::Number => {
                let base = primary_of(text, tok);
                let mut node = base;
                // A name may carry a comparison or the colon shorthand; both are atomic and are
                // read here, never from the operator stack.
                if matches!(tok.kind, Kind::Ident | Kind::QuotedName) {
                    match toks.get(index + 1).map(|t| &t.kind) {
                        Some(Kind::Colon) => {
                            let colon = &toks[index + 1];
                            match toks.get(index + 2) {
                                Some(level) if level.kind == Kind::Number => {
                                    node = Expression::infix(
                                        node,
                                        ">=",
                                        Expression::literal(
                                            &text[level.start..level.end],
                                            Span::new(level.start, level.end),
                                        ),
                                    );
                                    index += 2;
                                }
                                Some(other) => problems.push(RuleProblem {
                                    code: "invalid-comparison",
                                    span: Span::new(colon.start, other.end),
                                    message: format!(
                                        "the threshold of `{}` must be a level, found `{}`",
                                        &text[tok.start..tok.end],
                                        &text[other.start..other.end],
                                    ),
                                }),
                                None => problems.push(RuleProblem {
                                    code: "unexpected-end-of-input",
                                    span: Span::new(colon.start, colon.end + 1),
                                    message: format!(
                                        "the threshold of `{}` must be a level; the rule ends \
                                         after the colon",
                                        &text[tok.start..tok.end],
                                    ),
                                }),
                            }
                        }
                        Some(Kind::Op(symbol)) if crate::dialect::is_comparison(symbol) => {
                            let op = &toks[index + 1];
                            let written: &'static str = match *symbol {
                                ">=" => ">=",
                                ">" => ">",
                                "<=" => "<=",
                                "<" => "<",
                                "=" => "=",
                                "==" => "=",
                                "!=" => "!=",
                                _ => unreachable!("a comparison operator"),
                            };
                            let symbol = if written == "=" { "=" } else { written };
                            match toks.get(index + 2) {
                                Some(level) if level.kind == Kind::Number => {
                                    node = Expression::infix(
                                        node,
                                        symbol,
                                        Expression::literal(
                                            &text[level.start..level.end],
                                            Span::new(level.start, level.end),
                                        ),
                                    );
                                    index += 2;
                                }
                                Some(other) => problems.push(RuleProblem {
                                    code: "invalid-comparison",
                                    span: Span::new(other.start, other.end),
                                    message: format!(
                                        "the right side of the comparison `{written}` must be a \
                                         level, found `{}`",
                                        &text[other.start..other.end],
                                    ),
                                }),
                                None => problems.push(RuleProblem {
                                    code: "unexpected-end-of-input",
                                    span: Span::new(op.start, op.end + 1),
                                    message: format!(
                                        "the comparison `{written}` is missing its level; the \
                                         rule ends after the operator",
                                    ),
                                }),
                            }
                        }
                        _ => {}
                    }
                }
                operands.push(node);
                index += 1;
            }
            Kind::Op("!") => {
                // `!` binds tightest of the logical operators and groups to the right
                // (`!!a` is `!(!a)`), so nothing is popped when it is pushed.
                operators.push(OpItem::Not);
                depth += 1;
                if depth > crate::dialect::NESTING_LIMIT {
                    problems.push(RuleProblem {
                        code: "nesting-too-deep",
                        span: Span::new(tok.start, tok.end),
                        message: format!(
                            "more than {} applications of `!` or parentheses in one rule",
                            crate::dialect::NESTING_LIMIT + 1
                        ),
                    });
                    return Err(problems);
                }
                index += 1;
            }
            Kind::Op(symbol) => {
                let symbol: &'static str = match *symbol {
                    "&" => "&",
                    "|" => "|",
                    "^" => "^",
                    _ => {
                        let message = if crate::dialect::is_comparison(symbol) {
                            format!(
                                "a comparison `{symbol}` is valid only directly after a species \
                                 name and a level"
                            )
                        } else {
                            format!("`{symbol}` is not an operator of a rule")
                        };
                        problems.push(RuleProblem {
                            code: "invalid-operator",
                            span: Span::new(tok.start, tok.end),
                            message,
                        });
                        return Err(problems);
                    }
                };
                let prec = crate::dialect::precedence_of(symbol)
                    .expect("the parser only sees the operators of the dialect");
                // Left-associative: an operator of at least the same precedence goes first.
                loop {
                    let pops = match operators.last() {
                        Some(OpItem::Binary(_, top_prec)) => *top_prec >= prec,
                        Some(OpItem::Not) => true,
                        _ => false,
                    };
                    if !pops {
                        break;
                    }
                    let item = operators.pop().expect("just checked");
                    apply!(item, tok.start);
                }
                operators.push(OpItem::Binary(symbol, prec));
                index += 1;
            }
            Kind::Open => {
                operators.push(OpItem::Paren);
                depth += 1;
                if depth > crate::dialect::NESTING_LIMIT {
                    problems.push(RuleProblem {
                        code: "nesting-too-deep",
                        span: Span::new(tok.start, tok.end),
                        message: format!(
                            "more than {} applications of `!` or parentheses in one rule",
                            crate::dialect::NESTING_LIMIT + 1
                        ),
                    });
                    return Err(problems);
                }
                index += 1;
            }
            Kind::Close => {
                loop {
                    match operators.last() {
                        Some(OpItem::Paren) => {
                            operators.pop();
                            depth = depth.saturating_sub(1);
                            break;
                        }
                        Some(_) => {
                            let item = operators.pop().expect("just checked");
                            apply!(item, tok.start);
                        }
                        None => {
                            problems.push(RuleProblem {
                                code: "unexpected-token",
                                span: Span::new(tok.start, tok.end),
                                message: "`)` without an opening `(`".into(),
                            });
                            index = toks.len();
                            break;
                        }
                    }
                }
                index += 1;
            }
            Kind::Colon => {
                problems.push(RuleProblem {
                    code: "unexpected-token",
                    span: Span::new(tok.start, tok.end),
                    message: "a colon is valid only directly after a species name, in the \
                              threshold shorthand `A:2`"
                        .into(),
                });
                index += 1;
            }
        }
    }

    if problems.is_empty() {
        while let Some(item) = operators.pop() {
            match item {
                OpItem::Paren => problems.push(RuleProblem {
                    code: "expected-closing-parenthesis",
                    span: Span::new(0, text.len()),
                    message: "an opening `(` without its closing `)`".into(),
                }),
                _ => {
                    // `last_end`, not `operands.last().span()`: the span walk of a subtree
                    // would make a chain of a hundred thousand negations quadratic.
                    apply!(item, last_end);
                }
            }
        }
    }

    match operands.len() {
        1 if problems.is_empty() => {}
        0 if problems.is_empty() => problems.push(RuleProblem {
            code: "unexpected-end-of-input",
            span: Span::new(0, text.len()),
            message: "the rule is empty; it must hold an expression".into(),
        }),
        n if n > 1 && problems.is_empty() => {
            let last = operands.last().expect("at least two operands");
            problems.push(RuleProblem {
                code: "unexpected-token",
                span: last.span(),
                message: format!(
                    "two expressions in a row without an operator ({n} operands left); in a rule \
                     a name that is not SId-shaped must be quoted, `A B` is not the name `AB`",
                ),
            });
        }
        _ => {}
    }

    if problems.is_empty() {
        Ok(operands
            .pop()
            .expect("exactly one operand remains when there is no problem"))
    } else {
        Err(problems)
    }
}

/// The tree of one name, keyword or number token.
fn primary_of(text: &str, tok: &Tok) -> Expression {
    let span = Span::new(tok.start, tok.end);
    match &tok.kind {
        Kind::Ident => Expression::identifier(&text[tok.start..tok.end], span),
        Kind::QuotedName => {
            // The token covers the quotes; the tree holds the name, and the printer quotes it
            // again when the name is not SId-shaped.
            Expression::identifier(&text[tok.start + 1..tok.end - 1], span)
        }
        Kind::Number => Expression::literal(&text[tok.start..tok.end], span),
        Kind::True => Expression::literal("TRUE", span),
        Kind::False => Expression::literal("FALSE", span),
        _ => unreachable!("the caller passes only operand tokens"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(name: &str) -> Expression {
        Expression::identifier(name, Span::new(0, name.len()))
    }

    fn lit(text: &str) -> Expression {
        Expression::literal(text, Span::new(0, text.len()))
    }

    fn ge(a: &str, level: &str) -> Expression {
        Expression::infix(id(a), ">=", lit(level))
    }

    #[test]
    fn s1_and_binds_tighter_than_xor() {
        // Trap S1: `a & b ^ c` is `(a & b) ^ c` in TabularQual, and `(a & b) ^ c` in `.aeon` is
        // the other way round.
        let tree = parse("a & b ^ c").expect("valid");
        assert_eq!(
            tree,
            Expression::infix(Expression::infix(id("a"), "&", id("b")), "^", id("c"))
        );
    }

    #[test]
    fn t2_comparison_binds_tighter_than_not() {
        // Defect T2: the specification puts comparisons above `!`, so `!A >= 2` is `!(A >= 2)`;
        // the reference implementation puts `!` first and then rejects the trailing `>= 2`.
        let tree = parse("!A >= 2").expect("valid per the specification");
        assert_eq!(tree, Expression::prefix("!", ge("A", "2")));
    }

    #[test]
    fn the_colon_shorthand_is_a_greater_than_or_equal() {
        let tree = parse("A:2").expect("valid");
        assert_eq!(tree, ge("A", "2"));
        let tree = parse("!A:2").expect("valid");
        assert_eq!(tree, Expression::prefix("!", ge("A", "2")));
    }

    #[test]
    fn the_grammar_documents_examples() {
        // Every worked example of `transition_rule_syntax.md`, "Operator Precedence".
        assert_eq!(
            parse("A & B | C").expect("valid"),
            Expression::infix(Expression::infix(id("A"), "&", id("B")), "|", id("C"))
        );
        assert_eq!(
            parse("A | B & C").expect("valid"),
            Expression::infix(id("A"), "|", Expression::infix(id("B"), "&", id("C")))
        );
        assert_eq!(
            parse("A ^ B & C").expect("valid"),
            Expression::infix(id("A"), "^", Expression::infix(id("B"), "&", id("C")))
        );
        assert_eq!(
            parse("A & B ^ C | D").expect("valid"),
            Expression::infix(
                Expression::infix(Expression::infix(id("A"), "&", id("B")), "^", id("C")),
                "|",
                id("D")
            )
        );
        assert_eq!(
            parse("!A & B").expect("valid"),
            Expression::infix(Expression::prefix("!", id("A")), "&", id("B"))
        );
        assert_eq!(
            parse("A >= 2 & B").expect("valid"),
            Expression::infix(ge("A", "2"), "&", id("B"))
        );
        assert_eq!(
            parse("A & B & C").expect("valid"),
            Expression::infix(Expression::infix(id("A"), "&", id("B")), "&", id("C"))
        );
    }

    #[test]
    fn equality_has_two_spellings_and_one_tree() {
        assert_eq!(
            parse("A = 2").expect("valid"),
            parse("A == 2").expect("valid")
        );
        assert_eq!(
            parse("A = 2").expect("valid"),
            Expression::infix(id("A"), "=", lit("2"))
        );
    }

    #[test]
    fn two_names_in_a_row_are_an_error() {
        // T3: `A B` is not the name `AB`.
        let problems = parse("A B").expect_err("two names in a row");
        assert_eq!(problems.len(), 1);
        assert_eq!(problems[0].code, "unexpected-token");
    }

    #[test]
    fn a_quoted_name_is_one_name() {
        let tree = parse("IKK & ! \"NFκB complex\"").expect("valid");
        assert_eq!(
            tree,
            Expression::infix(id("IKK"), "&", Expression::prefix("!", id("NFκB complex")))
        );
    }

    #[test]
    fn a_chained_comparison_is_an_error() {
        // A comparison is an atomic term: `A >= 2 = 3` has no place for the second operator.
        let problems = parse("A >= 2 >= 3").expect_err("chained comparison");
        assert!(problems.iter().any(|p| p.code == "invalid-operator"));
    }

    #[test]
    fn a_comparison_needs_a_level_on_the_right() {
        let problems = parse("A >= B").expect_err("no level");
        assert!(problems.iter().any(|p| p.code == "invalid-comparison"));
    }

    #[test]
    fn unbalanced_parentheses_are_reported() {
        let problems = parse("(A & B").expect_err("missing )");
        assert!(
            problems
                .iter()
                .any(|p| p.code == "expected-closing-parenthesis")
        );
        let problems = parse("A & B)").expect_err("missing (");
        assert!(problems.iter().any(|p| p.code == "unexpected-token"));
    }

    #[test]
    fn an_empty_rule_is_an_error() {
        let problems = parse("   ").expect_err("empty");
        assert!(problems.iter().any(|p| p.code == "unexpected-end-of-input"));
    }

    #[test]
    fn the_keywords_are_constants() {
        assert_eq!(parse("TRUE").expect("valid"), lit("TRUE"));
        assert_eq!(parse("FALSE").expect("valid"), lit("FALSE"));
        assert_eq!(parse("2").expect("valid"), lit("2"));
    }
}
