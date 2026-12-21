//! The evaluation of an expression tree to a number, the semantics of the reference engine.
//!
//! Every operator of the format has its meaning in the reference implementation's expression
//! classes (`engine/src/Expressions.h` of MaBoSS), and this module gives the same meaning:
//!
//! - a number is the number it writes — `TRUE` and `FALSE` are the numbers 1 and 0 of the
//!   `.cfg` lexer, a hexadecimal float `0x1.8p3` is the number `atof` reads;
//! - `+ - * /` are the arithmetic of the machine: division is the IEEE 754 division, so a
//!   division by zero gives an infinity or a `NaN`, never a trap;
//! - `< <= > >= == !=` compare two numbers and give 1 or 0;
//! - `& | ^` and `!` are Boolean: an operand holds when it is not the number 0 (the C cast
//!   `(bool)`, which a negative number and a `NaN` are too), and the result is 1 or 0;
//! - `c ? a : b` evaluates the condition and then **only the branch it selects** — the
//!   reference engine does not evaluate the other branch, and an expression that would fail
//!   there does not fail here;
//! - a call of a function is evaluated by the functions the user links into the simulation;
//!   this module does not know them and reports the call.
//!
//! The walk is a loop over an explicit stack: an expression of a hundred thousand operators is
//! evaluated without touching the call stack, as the trees of `biodivine-lib-io-core` print,
//! compare, clone and drop.

use biodivine_lib_io_core::Expression;

/// Why the evaluation of an expression did not produce a number.
#[derive(Debug, Clone, PartialEq)]
pub enum EvalIssue<'a> {
    /// A leaf the caller's resolver does not hold: a name or a parameter.
    Leaf(&'a str),
    /// A call of a function: `f(a, b)` — the meaning of a user function is not part of a file.
    Call(&'a str),
    /// An operator the table below does not know. The parser canonicalises every operator it
    /// reads, so this means a tree this module was not given.
    Operator(&'a str),
    /// A number literal this module cannot read. The lexers of the format accept only the forms
    /// this module reads, so this means a tree it was not given.
    Literal(&'a str),
}

/// Evaluates `expr` to a number.
///
/// `resolve` gives the value of every leaf that is not a number: a name of the state, the value
/// of a parameter. [`None`] — the leaf is not one the caller holds — is the
/// [`EvalIssue::Leaf`] problem.
///
/// This is the evaluation of a *prepared* expression — one whose parameters and aliases are
/// resolved, like the function of a [`crate::DerivedNode`]: its leaves are the numbers, the two
/// built-in calls `log` and `exp`, and the names the caller resolves. A conversion that
/// reads the rates of a network evaluates the derived functions with it, so that the meaning of
/// the operators is the engine's and only one.
///
/// # Errors
///
/// Returns the [`EvalIssue`] that stopped the evaluation. The result of a successful evaluation
/// is the number the expression denotes; it may be infinite or `NaN` (the arithmetic of the
/// machine), and it is the caller's business to decide what such a number means.
pub fn evaluate<'a>(
    expr: &'a Expression,
    resolve: &dyn Fn(&str) -> Option<f64>,
) -> Result<f64, EvalIssue<'a>> {
    let mut work: Vec<Step<'_>> = vec![Step::Node(expr)];
    let mut values: Vec<f64> = Vec::new();

    while let Some(step) = work.pop() {
        match step {
            Step::Node(node) => match node {
                Expression::Literal { text, .. } => {
                    values.push(parse_number(text).ok_or(EvalIssue::Literal(text))?)
                }
                Expression::Identifier { name, .. } => {
                    values.push(resolve(name).ok_or(EvalIssue::Leaf(name))?)
                }
                Expression::Call {
                    name, arguments, ..
                } => {
                    // The two functions the reference implementation builds in
                    // (`engine/src/BuiltinFunctions.cc`): `log(value[, base])` and
                    // `exp(value[, base])`. Every other call is a function the user links into
                    // the simulation at run time, and its meaning is not in the file.
                    if !matches!(name.as_str(), "log" | "exp")
                        || !(1..=2).contains(&arguments.len())
                    {
                        return Err(EvalIssue::Call(name));
                    }
                    work.push(Step::BuildCall {
                        name,
                        count: arguments.len(),
                    });
                    for argument in arguments.iter().rev() {
                        work.push(Step::Node(argument));
                    }
                }
                Expression::Prefix { operator, operand } => {
                    work.push(Step::Prefix(operator));
                    work.push(Step::Node(operand));
                }
                Expression::Infix {
                    left,
                    operator,
                    right,
                } => {
                    work.push(Step::Binary(operator));
                    work.push(Step::Node(right));
                    work.push(Step::Node(left));
                }
                Expression::Conditional {
                    condition,
                    on_true,
                    on_false,
                } => {
                    // The condition first; the branch is pushed once its value is known, so the
                    // branch the condition does not select is never evaluated.
                    work.push(Step::Select { on_true, on_false });
                    work.push(Step::Node(condition));
                }
            },
            Step::Select { on_true, on_false } => {
                let condition = values.pop().expect("the condition is on the stack");
                let branch = if condition != 0.0 { on_true } else { on_false };
                work.push(Step::Node(branch));
            }
            Step::Binary(operator) => {
                let right = values.pop().expect("an operand is on the stack");
                let left = values.pop().expect("two operands are on the stack");
                values.push(
                    apply_binary(operator, left, right).ok_or(EvalIssue::Operator(operator))?,
                );
            }
            Step::Prefix(operator) => {
                let value = values.pop().expect("an operand is on the stack");
                values.push(apply_prefix(operator, value).ok_or(EvalIssue::Operator(operator))?);
            }
            Step::BuildCall { name, count, .. } => {
                let mut args = Vec::with_capacity(count);
                for _ in 0..count {
                    args.push(values.pop().expect("the arguments are on the stack"));
                }
                args.reverse();
                values.push(builtin(name, &args).ok_or(EvalIssue::Call(name))?);
            }
        }
    }

    Ok(values.pop().expect("the walk leaves one value"))
}

/// One step of the evaluation walk.
enum Step<'a> {
    /// Evaluate this node.
    Node(&'a Expression),
    /// The condition of a conditional is on the value stack: push the branch it selects.
    Select {
        /// The branch to take when the condition holds.
        on_true: &'a Expression,
        /// The branch to take when it does not.
        on_false: &'a Expression,
    },
    /// Two operands are on the value stack: combine them with this binary operator.
    Binary(&'a str),
    /// One operand is on the value stack: apply this prefix operator to it.
    Prefix(&'a str),
    /// The arguments of a built-in call are on the value stack: combine them.
    BuildCall {
        /// The name of the function.
        name: &'a str,
        /// The number of arguments.
        count: usize,
    },
}

/// The value of one of the two built-in functions of the reference implementation
/// (`engine/src/BuiltinFunctions.cc`), or [`None`] when the name or the number of arguments is
/// not one of them: `log(value)` is the natural logarithm, `log(value, base)` the logarithm to
/// the base — `log(value) / log(base)` —, `exp(value)` the base-e exponential and
/// `exp(value, base)` `exp(value * log(base))`. The domain errors are the ones of the machine:
/// `log(0)` is an infinity, `log` of a negative number a `NaN`, as the C library the reference
/// calls gives them.
fn builtin(name: &str, args: &[f64]) -> Option<f64> {
    match (name, args) {
        ("log", [value]) => Some(value.ln()),
        ("log", [value, base]) => Some(value.ln() / base.ln()),
        ("exp", [value]) => Some(value.exp()),
        ("exp", [value, base]) => Some((value * base.ln()).exp()),
        _ => None,
    }
}

/// The number a Boolean holds: 1 or 0, the way the C cast `(bool)` gives it back.
fn flag(value: bool) -> f64 {
    f64::from(u8::from(value))
}

/// The value of `left op right`, the meaning of the reference engine, or [`None`] when the
/// operator table does not know `op`.
fn apply_binary(operator: &str, left: f64, right: f64) -> Option<f64> {
    Some(match operator {
        "+" => left + right,
        "-" => left - right,
        "*" => left * right,
        // The IEEE 754 division: an infinity or a NaN on a zero divisor, never a trap.
        "/" => left / right,
        "==" => flag(left == right),
        "!=" => flag(left != right),
        "<" => flag(left < right),
        "<=" => flag(left <= right),
        ">" => flag(left > right),
        ">=" => flag(left >= right),
        // The Boolean operators cast their operands with the C `(bool)`: anything but the
        // number 0 holds, a negative number and a NaN too.
        "&" => flag(left != 0.0 && right != 0.0),
        "|" => flag(left != 0.0 || right != 0.0),
        "^" => flag((left != 0.0) ^ (right != 0.0)),
        _ => return None,
    })
}

/// The value of `op value`, or [`None`] when the operator table does not know `op`.
fn apply_prefix(operator: &str, value: f64) -> Option<f64> {
    Some(match operator {
        "!" => flag(value == 0.0),
        "-" => -value,
        "+" => value,
        _ => return None,
    })
}

/// The number a literal of the format denotes: `TRUE` and `FALSE` as the `.cfg` lexer reads
/// them (the numbers 1 and 0, in any case), a hexadecimal float the way `atof` reads it, and
/// every other literal the way Rust reads a decimal float.
fn parse_number(text: &str) -> Option<f64> {
    if text.eq_ignore_ascii_case("true") {
        return Some(1.0);
    }
    if text.eq_ignore_ascii_case("false") {
        return Some(0.0);
    }
    if let Some(rest) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        return parse_hex_float(rest);
    }
    text.parse().ok()
}

/// The number of the hexadecimal fraction `rest` — the part after `0x`: hexadecimal digits, at
/// most one dot, `p`, an optional sign and the decimal exponent.
fn parse_hex_float(rest: &str) -> Option<f64> {
    let (mantissa, exponent) = match rest.split_once(['p', 'P']) {
        Some((mantissa, exponent)) => (mantissa, exponent),
        None => (rest, "0"),
    };
    let exponent: i32 = exponent.parse().ok()?;
    let (whole, fraction) = match mantissa.split_once('.') {
        Some((whole, fraction)) => (whole, fraction),
        None => (mantissa, ""),
    };
    let mut value = 0.0;
    for digit in whole.bytes() {
        let digit = (digit as char).to_digit(16)?;
        value = value * 16.0 + f64::from(digit);
    }
    let mut scale = 1.0f64 / 16.0;
    for digit in fraction.bytes() {
        let digit = (digit as char).to_digit(16)?;
        value += f64::from(digit) * scale;
        scale /= 16.0;
    }
    Some(value * f64::powi(2.0, exponent))
}

#[cfg(test)]
mod tests {
    use super::*;
    use biodivine_lib_io_core::Span;

    fn id(name: &str) -> Expression {
        Expression::identifier(name, Span::new(0, 1))
    }

    fn lit(text: &str) -> Expression {
        Expression::literal(text, Span::new(0, text.len()))
    }

    fn no_leaves(name: &str) -> Option<f64> {
        let _ = name;
        None
    }

    #[test]
    fn the_operators_have_the_meaning_of_the_engine() {
        // (1 + 2) * 3 == 9
        let expr = Expression::infix(Expression::infix(lit("1"), "+", lit("2")), "*", lit("3"));
        assert_eq!(evaluate(&expr, &no_leaves).unwrap(), 9.0);

        // a comparison gives 1 or 0; 2 > 3 is false
        let expr = Expression::infix(lit("2"), ">", lit("3"));
        assert_eq!(evaluate(&expr, &no_leaves).unwrap(), 0.0);

        // the Boolean operators cast with (bool): a negative number holds
        let expr = Expression::infix(lit("-1"), "&", lit("2"));
        assert_eq!(evaluate(&expr, &no_leaves).unwrap(), 1.0);

        // ! of a holding value is 0
        let expr = Expression::prefix("!", lit("5"));
        assert_eq!(evaluate(&expr, &no_leaves).unwrap(), 0.0);
    }

    #[test]
    fn the_division_is_the_ieee_division() {
        let expr = Expression::infix(lit("1"), "/", lit("0"));
        assert!(evaluate(&expr, &no_leaves).unwrap().is_infinite());
        let expr = Expression::infix(lit("0"), "/", lit("0"));
        assert!(evaluate(&expr, &no_leaves).unwrap().is_nan());
    }

    #[test]
    fn the_conditional_evaluates_only_the_branch_it_selects() {
        // (0 ? f(a) : 1) — the call in the untaken branch is never evaluated.
        let expr = Expression::conditional(
            lit("0"),
            Expression::call("f", vec![id("a")], Span::new(0, 5)),
            lit("1"),
        );
        assert_eq!(evaluate(&expr, &no_leaves).unwrap(), 1.0);

        // the taken branch is evaluated, and its problem surfaces
        let expr = Expression::conditional(lit("1"), id("a"), lit("1"));
        assert_eq!(evaluate(&expr, &no_leaves), Err(EvalIssue::Leaf("a")));
    }

    #[test]
    fn the_leaves_are_read_the_way_the_lexers_read_them() {
        assert_eq!(evaluate(&lit("TRUE"), &no_leaves).unwrap(), 1.0);
        assert_eq!(evaluate(&lit("false"), &no_leaves).unwrap(), 0.0);
        assert_eq!(evaluate(&lit("0x1.8p3"), &no_leaves).unwrap(), 12.0);
        assert_eq!(evaluate(&lit(".5"), &no_leaves).unwrap(), 0.5);
        assert_eq!(evaluate(&lit("1."), &no_leaves).unwrap(), 1.0);
        assert_eq!(evaluate(&lit("1e3"), &no_leaves).unwrap(), 1000.0);
        assert!(matches!(
            evaluate(&lit("nonsense"), &no_leaves),
            Err(EvalIssue::Literal("nonsense"))
        ));
    }

    #[test]
    fn a_chain_of_a_hundred_thousand_operators_is_evaluated_without_the_stack() {
        // A flat right-leaning chain: 1 + (1 + (1 + ...)). The walk is a loop, so the default
        // thread stack carries it.
        const CHAIN: usize = 100_000;
        let mut expr = lit("1");
        for _ in 0..CHAIN {
            expr = Expression::infix(lit("1"), "+", expr);
        }
        let value = std::thread::spawn(move || evaluate(&expr, &no_leaves).unwrap())
            .join()
            .unwrap();
        assert_eq!(value, CHAIN as f64 + 1.0);
    }
}
