//! The right-associativity of the binary operators, and the precedence chain of the format.
//!
//! The reference implementation of `.aeon` (`biodivine-lib-param-bn`, `FnUpdateTemp` parsing)
//! splits the token list at the first occurrence of each operator, from `<=>` down to `^`, and
//! recurses on the right part — which builds a right-associative tree for every binary operator.
//! The expected trees below are computed by hand from that algorithm (and cross-checked against
//! the reference implementation's own tests, e.g. its `operator_priority_test`, which expects
//! `a & b | c => d ^ e <=> f` to print as `((((a & b) | c) => (d ^ e)) <=> f)`).
//!
//! The associativity itself is data of the expression dialect of `biodivine-lib-io-core` — the
//! unit test `every_binary_operator_is_right_associative_in_the_dialect_data` in the crate
//! asserts it on the dialect — and this test checks that the parser follows it, on the trees.

use biodivine_lib_io_aeon::AeonModel;
use biodivine_lib_io_core::{Expression, Span};

/// Parses `$x: <expression>` and returns the function tree.
fn parse_function(text: &str) -> Expression {
    let model = AeonModel::parse(&format!("$x: {text}\n"))
        .unwrap_or_else(|error| panic!("`{text}` must parse: {}", error.first()))
        .into_value();
    model
        .find_update_function(&"x".parse().unwrap())
        .expect("the function is in the model")
        .function()
        .clone()
}

fn id(name: &str) -> Expression {
    Expression::identifier(name, Span::new(0, name.len()))
}

fn not(inner: Expression) -> Expression {
    Expression::prefix("!", inner)
}

fn and(left: Expression, right: Expression) -> Expression {
    Expression::infix(left, "&", right)
}

fn or(left: Expression, right: Expression) -> Expression {
    Expression::infix(left, "|", right)
}

fn xor(left: Expression, right: Expression) -> Expression {
    Expression::infix(left, "^", right)
}

fn imp(left: Expression, right: Expression) -> Expression {
    Expression::infix(left, "=>", right)
}

fn iff(left: Expression, right: Expression) -> Expression {
    Expression::infix(left, "<=>", right)
}

/// A chain of one operator groups to the right: `a op b op c` is `a op (b op c)`.
#[test]
fn test_right_associativity_of_every_binary_operator() {
    // `a & b & c` is `a & (b & c)`, not `(a & b) & c`.
    assert_eq!(
        parse_function("a & b & c"),
        and(id("a"), and(id("b"), id("c")))
    );
    // `a | b | c` is `a | (b | c)`.
    assert_eq!(
        parse_function("a | b | c"),
        or(id("a"), or(id("b"), id("c")))
    );
    // `a ^ b ^ c` is `a ^ (b ^ c)`.
    assert_eq!(
        parse_function("a ^ b ^ c"),
        xor(id("a"), xor(id("b"), id("c")))
    );
    // `a => b => c` is `a => (b => c)`.
    assert_eq!(
        parse_function("a => b => c"),
        imp(id("a"), imp(id("b"), id("c")))
    );
    // `a <=> b <=> c` is `a <=> (b <=> c)`.
    assert_eq!(
        parse_function("a <=> b <=> c"),
        iff(id("a"), iff(id("b"), id("c")))
    );
}

/// The precedence chain, loosest first: `<=>`, `=>`, `|`, `&`, `^`; `!` binds tightest.
#[test]
fn test_precedence_chain() {
    // Trap S1 in .aeon: `a & b ^ c` is `a & (b ^ c)`.
    assert_eq!(
        parse_function("a & b ^ c"),
        and(id("a"), xor(id("b"), id("c")))
    );
    // `a | b & c` is `a | (b & c)`.
    assert_eq!(
        parse_function("a | b & c"),
        or(id("a"), and(id("b"), id("c")))
    );
    // `a => b | c` is `a => (b | c)`.
    assert_eq!(
        parse_function("a => b | c"),
        imp(id("a"), or(id("b"), id("c")))
    );
    // `a <=> b => c` is `a <=> (b => c)`.
    assert_eq!(
        parse_function("a <=> b => c"),
        iff(id("a"), imp(id("b"), id("c")))
    );
    // `!a & b` is `(!a) & b`: `!` binds tighter than `&`.
    assert_eq!(parse_function("!a & b"), and(not(id("a")), id("b")));
    // `!(a & b) | c` keeps its grouping.
    assert_eq!(
        parse_function("!(a & b) | c"),
        or(not(and(id("a"), id("b"))), id("c"))
    );
    // `!!a` is a double negation.
    assert_eq!(parse_function("!!a"), not(not(id("a"))));
    // `!p(a)` applies to the whole call.
    assert_eq!(
        parse_function("!p(a)"),
        not(Expression::call("p", vec![id("a")], Span::new(0, 5)))
    );
}

/// The reference implementation's own test case: `a & b | c => d ^ e <=> f` prints as
/// `((((a & b) | c) => (d ^ e)) <=> f)`, which is the tree below.
#[test]
fn test_the_reference_implementation_s_priority_case() {
    let expected = iff(
        imp(or(and(id("a"), id("b")), id("c")), xor(id("d"), id("e"))),
        id("f"),
    );
    assert_eq!(parse_function("a & b | c => d ^ e <=> f"), expected);

    // Fully parenthesised, this is the string the reference implementation's test expects.
    fn fully_parenthesised(expression: &Expression, out: &mut String) {
        match expression {
            Expression::Identifier { name, .. } => out.push_str(name),
            Expression::Literal { text, .. } => out.push_str(text),
            Expression::Call {
                name, arguments, ..
            } => {
                out.push_str(name);
                out.push('(');
                for (index, argument) in arguments.iter().enumerate() {
                    if index > 0 {
                        out.push_str(", ");
                    }
                    fully_parenthesised(argument, out);
                }
                out.push(')');
            }
            Expression::Prefix { operand, .. } => {
                out.push('!');
                fully_parenthesised(operand, out);
            }
            Expression::Infix {
                left,
                operator,
                right,
            } => {
                out.push('(');
                fully_parenthesised(left, out);
                out.push(' ');
                out.push_str(operator);
                out.push(' ');
                fully_parenthesised(right, out);
                out.push(')');
            }
            Expression::Conditional {
                condition,
                on_true,
                on_false,
            } => {
                out.push('(');
                fully_parenthesised(condition, out);
                out.push_str(" ? ");
                fully_parenthesised(on_true, out);
                out.push_str(" : ");
                fully_parenthesised(on_false, out);
                out.push(')');
            }
        }
    }
    let mut rendered = String::new();
    fully_parenthesised(&expected, &mut rendered);
    assert_eq!(rendered, "((((a & b) | c) => (d ^ e)) <=> f)");
}

/// Nested calls and arguments: a call is a name and its arguments; arguments are expressions.
#[test]
fn test_calls_and_arguments() {
    let expected = Expression::call(
        "f",
        vec![
            id("a"),
            Expression::call("g", vec![id("b"), id("c")], Span::new(0, 7)),
        ],
        Span::new(0, 12),
    );
    assert_eq!(parse_function("f(a, g(b, c))"), expected);
    // A call without arguments.
    assert_eq!(
        parse_function("p()"),
        Expression::call("p", vec![], Span::new(0, 3))
    );
}
