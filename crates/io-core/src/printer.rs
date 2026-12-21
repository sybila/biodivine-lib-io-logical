use crate::dialect::{Associativity, Dialect, OperatorKind};
use crate::expression::Expression;

/// Which side of a binary operator an operand is on; it matters when the operands have the same
/// precedence as the operator itself.
#[derive(Debug, Clone, Copy)]
enum Side {
    Left,
    Right,
}

/// One piece of the printing work list: text to write, or a node to print (with the flag that
/// says whether it must be wrapped in parentheses).
enum Frame<'a> {
    Text(&'a str),
    Node(&'a Expression, bool),
}

/// Prints `expression` in `dialect`, with the smallest number of parentheses that makes the
/// output parse back to the same expression.
///
/// The work is a loop over an explicit stack of frames, so printing a chain of a hundred
/// thousand operators cannot overflow the stack.
pub(crate) fn print(dialect: &Dialect, expression: &Expression) -> String {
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
                    let operand_parens =
                        needs_parens(dialect, operand, operator, true, Side::Right);
                    stack.push(Frame::Node(operand, operand_parens));
                    // A word-like operator (`not`) must be separated from an operand that
                    // starts with a name character, or the two run together into one token
                    // (`nota`); a symbol operator (`!`) never needs it.
                    let separated = operator.chars().last().is_some_and(is_word_char)
                        && starts_with_name_char(operand, operand_parens);
                    stack.push(Frame::Text(if separated { " " } else { "" }));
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
                    // Desired order: left ` op ` right.
                    let right_parens = needs_parens(dialect, right, operator, false, Side::Right);
                    stack.push(Frame::Node(right, right_parens));
                    stack.push(Frame::Text(" "));
                    stack.push(Frame::Text(operator));
                    stack.push(Frame::Text(" "));
                    let left_parens = needs_parens(dialect, left, operator, false, Side::Left);
                    stack.push(Frame::Node(left, left_parens));
                    if parens {
                        stack.push(Frame::Text("("));
                    }
                }
                Expression::Conditional {
                    condition,
                    on_true,
                    on_false,
                } => {
                    if parens {
                        stack.push(Frame::Text(")"));
                    }
                    // Desired order: condition ` ? ` on_true ` : ` on_false. A conditional binds
                    // looser than every operator: its two branches are whole expressions and
                    // never need parentheses; the condition needs them only when it is itself a
                    // conditional, which would otherwise regroup to the right.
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

/// The precedence of the operator written `symbol`, if the dialect defines it.
fn precedence_of(dialect: &Dialect, symbol: &str, prefix: bool) -> Option<u8> {
    dialect.operators().iter().find_map(|op| {
        let kind_matches = match op.kind() {
            OperatorKind::Prefix => prefix,
            OperatorKind::Binary => !prefix,
        };
        (op.symbol() == symbol && kind_matches).then(|| op.precedence())
    })
}

/// Whether `child`, an operand of the operator written `parent_symbol`, needs parentheses.
///
/// The rule, for operands whose operators the dialect knows:
///
/// - an operand that binds **more tightly** than its parent never needs parentheses;
/// - an operand that binds **more loosely** always does;
/// - at **equal precedence**, it depends on the side and the parent's associativity: with a
///   left-associative parent the right operand needs them, with a right-associative parent the
///   left operand does, and a non-associative parent needs them on either side;
/// - a prefix operand of a prefix operator never needs them (prefix applications always nest to
///   the right); an infix operand of a prefix operator needs them when its precedence is not
///   above the prefix operator's, because a prefix operator binds at least as tightly as an
///   infix operator of equal precedence;
/// - identifiers, literals and calls never need them;
/// - a conditional expression always does: it binds looser than every operator of every dialect.
///
/// An operator that the dialect does not define (only possible in an expression built by hand)
/// gets parentheses on every side, which is always safe.
fn needs_parens(
    dialect: &Dialect,
    child: &Expression,
    parent_symbol: &str,
    parent_is_prefix: bool,
    side: Side,
) -> bool {
    match child {
        Expression::Identifier { .. } | Expression::Literal { .. } | Expression::Call { .. } => {
            false
        }
        // A conditional binds looser than every operator of every dialect, so it needs
        // parentheses wherever it stands as an operand.
        Expression::Conditional { .. } => true,
        Expression::Prefix { operator, .. } => {
            let child_precedence = match precedence_of(dialect, operator, true) {
                Some(precedence) => precedence,
                None => return true,
            };
            if parent_is_prefix {
                false
            } else {
                match precedence_of(dialect, parent_symbol, parent_is_prefix) {
                    Some(parent_precedence) => child_precedence < parent_precedence,
                    None => true,
                }
            }
        }
        Expression::Infix { operator, .. } => {
            let child_precedence = match precedence_of(dialect, operator, false) {
                Some(precedence) => precedence,
                None => return true,
            };
            let parent = match precedence_of(dialect, parent_symbol, parent_is_prefix) {
                Some(precedence) => precedence,
                None => return true,
            };
            if parent_is_prefix {
                return child_precedence <= parent;
            }
            if child_precedence < parent {
                return true;
            }
            if child_precedence > parent {
                return false;
            }
            let associativity = dialect
                .find_operator(parent_symbol)
                .map(|op| op.associativity())
                .unwrap_or(Associativity::NonAssociative);
            match associativity {
                Associativity::Left => matches!(side, Side::Right),
                Associativity::Right => matches!(side, Side::Left),
                Associativity::NonAssociative => true,
            }
        }
    }
}

/// Whether `c` can be part of a name or a word-like operator, so that two of its occurrences
/// from adjacent pieces run together into one token.
fn is_word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '+' || c == '-'
}

/// Whether printing `node` (with `parens` wrappers) starts with a character that can continue a
/// name, and so must be separated from a word-like operator before it. The walk is iterative in
/// depth of nesting of conditionals only (a conditional chain cannot be deep without the whole
/// expression being deep, which the nesting limit bounds).
fn starts_with_name_char(node: &Expression, parens: bool) -> bool {
    if parens {
        return false;
    }
    match node {
        Expression::Identifier { name, .. } | Expression::Literal { text: name, .. } => {
            name.chars().next().is_some_and(is_word_char)
        }
        Expression::Call { name, .. } => name.chars().next().is_some_and(is_word_char),
        Expression::Prefix { operator, .. } | Expression::Infix { operator, .. } => {
            operator.chars().next().is_some_and(is_word_char)
        }
        Expression::Conditional { condition, .. } => starts_with_name_char(
            condition,
            matches!(**condition, Expression::Conditional { .. }),
        ),
    }
}
