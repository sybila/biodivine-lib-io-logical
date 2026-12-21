//! Writing a rule back as text.
//!
//! The printer follows the algorithm of the shared expression layer of `biodivine-lib-io-core`
//! (an explicit work stack, so printing a chain of a hundred thousand operators cannot overflow
//! the stack) with one addition the shared printer does not have: **a name that is not
//! SId-shaped is written in double quotes**, because the grammar requires it
//! (specification §3: names with spaces or other invalid symbols "can be enclosed by double
//! quotes"). The shared printer writes identifier text as it stands, which would emit
//! `A | NFκB complex` — text that does not parse.
//!
//! The precedences come from [`crate::dialect`], the one table of the format, so the parentheses
//! the printer adds are exactly the ones the parser needs.

use biodivine_lib_io_core::Expression;

use crate::dialect;

/// Prints one rule with the smallest number of parentheses that makes the output parse back to
/// the same tree.
pub(crate) fn print_expression(expression: &Expression) -> String {
    let mut out = String::new();
    let mut stack: Vec<Frame<'_>> = vec![Frame::Node(expression, false)];
    while let Some(frame) = stack.pop() {
        match frame {
            Frame::Text(text) => out.push_str(text),
            Frame::Node(node, parens) => match node {
                Expression::Identifier { name, .. } => {
                    if parens {
                        stack.push(Frame::Text(")"));
                    }
                    if needs_quotes(name) {
                        stack.push(Frame::Text("\""));
                        stack.push(Frame::Text(name));
                        stack.push(Frame::Text("\""));
                    } else {
                        stack.push(Frame::Text(name));
                    }
                    if parens {
                        stack.push(Frame::Text("("));
                    }
                }
                Expression::Literal { text, .. } => {
                    push_wrapped(&mut stack, parens, text);
                }
                Expression::Call {
                    name, arguments, ..
                } => {
                    // A rule has no calls; a hand-built tree can hold one, and it prints as
                    // written so that the round trip of the tree itself holds.
                    if parens {
                        stack.push(Frame::Text(")"));
                    }
                    stack.push(Frame::Text(")"));
                    for (index, argument) in arguments.iter().enumerate().rev() {
                        stack.push(Frame::Node(argument, false));
                        if index > 0 {
                            stack.push(Frame::Text(", "));
                        }
                    }
                    stack.push(Frame::Text("("));
                    stack.push(Frame::Text(name));
                    if parens {
                        stack.push(Frame::Text("("));
                    }
                }
                Expression::Prefix { operator, operand } => {
                    if parens {
                        stack.push(Frame::Text(")"));
                    }
                    let operand_parens = needs_parens(operand, operator, true, Side::Right);
                    stack.push(Frame::Node(operand, operand_parens));
                    stack.push(Frame::Text(operator));
                    if parens {
                        stack.push(Frame::Text("("));
                    }
                }
                Expression::Infix {
                    left,
                    operator,
                    right,
                } => {
                    if parens {
                        stack.push(Frame::Text(")"));
                    }
                    let right_parens = needs_parens(right, operator, false, Side::Right);
                    stack.push(Frame::Node(right, right_parens));
                    stack.push(Frame::Text(" "));
                    stack.push(Frame::Text(operator));
                    stack.push(Frame::Text(" "));
                    let left_parens = needs_parens(left, operator, false, Side::Left);
                    stack.push(Frame::Node(left, left_parens));
                    if parens {
                        stack.push(Frame::Text("("));
                    }
                }
                // A rule has no conditional; a hand-built tree can hold one, and it prints as
                // written so that the round trip of the tree itself holds.
                Expression::Conditional {
                    condition,
                    on_true,
                    on_false,
                } => {
                    if parens {
                        stack.push(Frame::Text(")"));
                    }
                    stack.push(Frame::Node(on_false, false));
                    stack.push(Frame::Text(" : "));
                    stack.push(Frame::Node(on_true, false));
                    stack.push(Frame::Text(" ? "));
                    let condition_parens = matches!(&**condition, Expression::Conditional { .. });
                    stack.push(Frame::Node(condition, condition_parens));
                    if parens {
                        stack.push(Frame::Text("("));
                    }
                }
            },
        }
    }
    out
}

/// One piece of the printing work list: text to write, or a node to print (with the flag that
/// says whether it must be wrapped in parentheses).
enum Frame<'a> {
    Text(&'a str),
    Node(&'a Expression, bool),
}

/// Which side of a binary operator an operand is on; it matters when the operands have the same
/// precedence as the operator itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Left,
    Right,
}

/// Whether `name` must be written in double quotes: every name that is not a bare identifier of
/// the format (an SId shape).
fn needs_quotes(name: &str) -> bool {
    !is_plain(name)
}

/// Whether `name` is a bare identifier: an SId (specification §3) — ASCII, a letter or `_`
/// first, then letters, digits and `_`.
fn is_plain(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Whether `child`, an operand of the operator written `parent_symbol`, needs parentheses.
///
/// The rule, for operands whose operators the format knows:
///
/// - an operand that binds **more tightly** than its parent never needs parentheses;
/// - an operand that binds **more loosely** always does;
/// - at **equal precedence**, it depends on the side and the parent's associativity: the binary
///   operators of the format all group to the left, so the right operand needs parentheses and
///   the left does not;
/// - an infix operand of `!` needs parentheses when its precedence is not above `!`'s — a
///   comparison binds above `!` (`!A >= 2` is `!(A >= 2)` and prints without parentheses), a
///   logical operator does not;
/// - identifiers, literals and calls never need them.
///
/// An operator that the format does not define (only possible in an expression built by hand)
/// gets parentheses on every side, which is always safe.
fn needs_parens(
    child: &Expression,
    parent_symbol: &str,
    parent_is_prefix: bool,
    side: Side,
) -> bool {
    match child {
        Expression::Identifier { .. } | Expression::Literal { .. } | Expression::Call { .. } => {
            false
        }
        // A conditional binds looser than every operator of the format, so it always needs
        // parentheses as an operand.
        Expression::Conditional { .. } => true,
        Expression::Prefix { operator, .. } => {
            if parent_is_prefix {
                false
            } else {
                match (
                    dialect::precedence_of(operator),
                    dialect::precedence_of(parent_symbol),
                ) {
                    (Some(child), Some(parent)) => child < parent,
                    _ => true,
                }
            }
        }
        Expression::Infix { operator, .. } => {
            let Some(child) = dialect::precedence_of(operator) else {
                return true;
            };
            if parent_is_prefix {
                match dialect::precedence_of(parent_symbol) {
                    Some(parent) => child <= parent,
                    None => true,
                }
            } else {
                match dialect::precedence_of(parent_symbol) {
                    None => true,
                    Some(parent) if child > parent => false,
                    Some(parent) if child < parent => true,
                    // Equal precedence: every binary operator groups to the left, so only the
                    // right operand needs parentheses.
                    Some(_) => side == Side::Right,
                }
            }
        }
    }
}

/// Pushes the frames for `text`, wrapped in parentheses when `parens` is set.
fn push_wrapped<'a>(stack: &mut Vec<Frame<'a>>, parens: bool, text: &'a str) {
    if parens {
        stack.push(Frame::Text(")"));
    }
    stack.push(Frame::Text(text));
    if parens {
        stack.push(Frame::Text("("));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rule::parser::parse;
    use biodivine_lib_io_core::Span;

    #[test]
    fn a_name_outside_the_sid_shape_is_quoted() {
        let tree = parse("IKK & ! \"NFκB complex\"").expect("valid");
        assert_eq!(print_expression(&tree), "IKK & !\"NFκB complex\"");
    }

    #[test]
    fn a_quoted_plain_name_prints_bare() {
        // `A` quoted and `A` bare are the same name; the bare spelling is the canonical one.
        let tree = parse("\"A\" & B").expect("valid");
        assert_eq!(print_expression(&tree), "A & B");
    }

    #[test]
    fn minimal_parentheses() {
        assert_eq!(print_expression(&parse("a & b ^ c").unwrap()), "a & b ^ c");
        // `&` binds tighter than `^`, so the parentheses of `(a & b) ^ c` are redundant: the
        // minimal form prints and parses back to the same tree.
        assert_eq!(
            print_expression(&parse("(a & b) ^ c").unwrap()),
            "a & b ^ c"
        );
        assert_eq!(print_expression(&parse("a | b & c").unwrap()), "a | b & c");
        assert_eq!(
            print_expression(&parse("a | (b & c)").unwrap()),
            "a | b & c"
        );
        assert_eq!(
            print_expression(&parse("(a | b) & c").unwrap()),
            "(a | b) & c"
        );
        assert_eq!(print_expression(&parse("!!a").unwrap()), "!!a");
        assert_eq!(print_expression(&parse("!(a & b)").unwrap()), "!(a & b)");
        assert_eq!(print_expression(&parse("!a >= 2").unwrap()), "!a >= 2");
        assert_eq!(print_expression(&parse("!(a >= 2)").unwrap()), "!a >= 2");
    }

    #[test]
    fn a_hundred_thousand_operators_print_on_the_default_stack() {
        let mut text = String::from("a");
        for _ in 0..100_000 {
            text.push_str(" & a");
        }
        let tree = parse(&text).expect("valid");
        let printed = print_expression(&tree);
        assert_eq!(printed, text);
    }

    #[test]
    fn the_quotes_are_balanced_for_every_name() {
        // A hand-built tree may hold a name that is not SId-shaped; it prints quoted, and the
        // quotes are part of the text, not of the name.
        let tree = Expression::identifier("my name", Span::new(0, 7));
        assert_eq!(print_expression(&tree), "\"my name\"");
    }
}
