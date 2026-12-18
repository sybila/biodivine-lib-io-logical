//! Writing a [`BooleannetModel`] back as a BooleanNet file.

use std::fmt;

use biodivine_lib_io_core::Expression;

use crate::model::{BooleannetModel, Element};

impl fmt::Display for BooleannetModel {
    /// Writes the file: every rule, initial-value statement and comment in the order the model
    /// holds them. Line ends are plain `\n`; the spacing is the canonical `name* = function`,
    /// `name = value` and `# comment`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for element in &self.elements {
            match element {
                Element::Rule(rule) => {
                    if let Some(rank) = rule.rank {
                        write!(f, "{rank}: ")?;
                    }
                    writeln!(f, "{}* = {}", rule.target, print_expression(&rule.function))?;
                }
                Element::Initial { targets, value } => {
                    let names = targets
                        .iter()
                        .map(|name| name.to_string())
                        .collect::<Vec<_>>()
                        .join(" = ");
                    writeln!(f, "{names} = {value}")?;
                }
                Element::Comment(text) => writeln!(f, "#{text}")?,
            }
        }
        Ok(())
    }
}

impl std::str::FromStr for BooleannetModel {
    type Err = biodivine_lib_io_core::ParseError;

    /// Parses a BooleanNet file. The warnings of a parse that succeeded with complaints are
    /// dropped here; use [`BooleannetModel::parse`] to see them.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Ok(BooleannetModel::parse(s)?.into_value())
    }
}

/// Prints an expression of the format, with the smallest number of parentheses that makes the
/// output parse back to the same expression.
///
/// The work is a loop over an explicit stack of frames, so printing a chain of a hundred
/// thousand operators cannot overflow the stack.
fn print_expression(expression: &Expression) -> String {
    let mut out = String::new();
    let mut stack: Vec<Frame<'_>> = vec![Frame::Node(expression, false)];
    while let Some(frame) = stack.pop() {
        match frame {
            Frame::Text(text) => out.push_str(text),
            Frame::Node(node, parens) => match node {
                Expression::Identifier { name, .. } => {
                    push_wrapped(&mut stack, parens, name);
                }
                Expression::Literal { text, .. } => {
                    push_wrapped(&mut stack, parens, text);
                }
                Expression::Call {
                    name, arguments, ..
                } => {
                    if parens {
                        stack.push(Frame::Text(")"));
                    }
                    // Desired order: `(` name `(` arg0 `, ` arg1 ... `)` `)`.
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
                    // Desired order: `(` operator ` ` operand `)`.
                    stack.push(Frame::Node(operand, operand_parens));
                    stack.push(Frame::Text(" "));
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
                    // Desired order: `(` left ` ` operator ` ` right `)`.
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
                // The grammar of the format has no conditional, so a parsed expression never
                // holds one; a tree built by hand with [`BooleannetModel::add_rule`] may. It is
                // printed in the C-style ternary form and parenthesised, like an operator the
                // format does not define — the output then does not parse back, which is the
                // honest report that the format cannot express the tree.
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

/// The precedence of the operator written `symbol`, if the format defines it: `or` is loosest,
/// then `and`, then `not`.
fn precedence_of(symbol: &str) -> Option<u8> {
    match symbol {
        "or" => Some(1),
        "and" => Some(2),
        "not" => Some(3),
        _ => None,
    }
}

/// Whether `child`, an operand of the operator written `parent_symbol`, needs parentheses.
///
/// The rule, for operands whose operators the format knows:
///
/// - an operand that binds **more tightly** than its parent never needs parentheses;
/// - an operand that binds **more loosely** always does;
/// - at **equal precedence**, it depends on the side and the parent's associativity: `and` and
///   `or` are left-associative, so the right operand needs parentheses and the left does not;
///   `not` is a prefix operator and always nests to the right, so `not` never needs
///   parentheses around another `not`;
/// - an infix operand of `not` needs parentheses when its precedence is not above `not`'s,
///   because a prefix operator binds at least as tightly as an infix operator of equal
///   precedence;
/// - identifiers, literals and calls never need them.
///
/// An operator that the format does not define (only possible in an expression built by hand
/// with [`BooleannetModel::add_rule`]) gets parentheses on every side, which is always safe.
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
                match (precedence_of(operator), precedence_of(parent_symbol)) {
                    (Some(child), Some(parent)) => child < parent,
                    _ => true,
                }
            }
        }
        Expression::Infix { operator, .. } => {
            let Some(child) = precedence_of(operator) else {
                return true;
            };
            if parent_is_prefix {
                match precedence_of(parent_symbol) {
                    Some(parent) => child <= parent,
                    None => true,
                }
            } else {
                match precedence_of(parent_symbol) {
                    None => true,
                    Some(parent) if child > parent => false,
                    Some(parent) if child < parent => true,
                    // Equal precedence: `and` and `or` are left-associative, so only the right
                    // operand needs parentheses.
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
    use biodivine_lib_io_core::Span;

    fn id(name: &str) -> Expression {
        Expression::identifier(name, Span::new(0, name.len()))
    }

    #[test]
    fn prints_with_minimal_parentheses() {
        // `not` binds tightest, then `and`, then `or`.
        let tree = Expression::infix(Expression::prefix("not", id("a")), "and", id("b"));
        assert_eq!(print_expression(&tree), "not a and b");

        let tree = Expression::prefix("not", Expression::infix(id("a"), "and", id("b")));
        assert_eq!(print_expression(&tree), "not (a and b)");

        // Left-associative operators: the left operand needs no parentheses, the right does.
        let tree = Expression::infix(Expression::infix(id("a"), "and", id("b")), "or", id("c"));
        assert_eq!(print_expression(&tree), "a and b or c");

        let tree = Expression::infix(id("a"), "or", Expression::infix(id("b"), "or", id("c")));
        assert_eq!(print_expression(&tree), "a or (b or c)");

        let tree = Expression::infix(Expression::infix(id("a"), "or", id("b")), "or", id("c"));
        assert_eq!(print_expression(&tree), "a or b or c");

        // `not` nests to the right without parentheses.
        let tree = Expression::prefix("not", Expression::prefix("not", id("a")));
        assert_eq!(print_expression(&tree), "not not a");
    }

    #[test]
    fn prints_a_chained_rule() {
        let mut model = BooleannetModel::new();
        model.add_rule(
            "a".parse().unwrap(),
            Expression::infix(id("b"), "and", id("c")),
            Some(5),
        );
        model.add_initial_value("b".parse().unwrap(), crate::model::InitialValue::True);
        model.add_comment(" a note").unwrap();
        assert_eq!(model.to_string(), "5: a* = b and c\nb = True\n# a note\n");
    }
}
