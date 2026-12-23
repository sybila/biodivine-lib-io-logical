use biodivine_lib_io_core::Expression;

/// Computes the value of an expression in the same way as MaBoSS.
///
/// The function `resolve` gives the value of each name in the expression. The names of parameters
/// start with `$`, and the names of references with `@`. The value of a node is 0 or 1.
///
/// - Comparisons and Boolean operators have the value 1 when they hold, and 0 otherwise. Every
///   operand of a Boolean operator that is not 0 counts as true.
/// - A division by zero gives an infinite value, or it is not a number.
/// - The only functions are `log` and `exp`. Both can have a second argument, the base.
///
/// ```
/// use biodivine_lib_io_core::parse_expression;
/// use biodivine_lib_io_maboss::{dialect, evaluate};
///
/// let rate = parse_expression(dialect(), "A AND B ? 2 * $up : 0").expect("valid");
/// let value = |name: &str| match name {
///     "$up" => Some(0.5),
///     "A" | "B" => Some(1.0),
///     _ => None,
/// };
/// assert_eq!(evaluate(rate.value(), value), Ok(1.0));
/// ```
///
/// # Errors
///
/// Returns an [`EvaluationError`] when the expression has a name without a value, or an unknown
/// function, operator or number. This also applies to the parts that have no effect on the result.
pub fn evaluate(
    expression: &Expression,
    resolve: impl Fn(&str) -> Option<f64>,
) -> Result<f64, EvaluationError> {
    let program = Program::new(expression, &mut |name| resolve(name).map(Program::Value))?;
    Ok(program.run(&[]))
}

/// Why [`evaluate`] cannot compute the value of an expression.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum EvaluationError {
    /// A name has no value.
    #[error("`{name}` has no value")]
    UnknownName {
        /// The name, including the `$` or `@`.
        name: String,
    },
    /// The expression calls a function that MaBoSS does not have, or with a wrong number of
    /// arguments. MaBoSS can load such functions from other files.
    #[error("the function `{name}` is not known, or it has a wrong number of arguments")]
    UnknownFunction {
        /// The name of the function.
        name: String,
    },
    /// The expression has an operator or a number that is not a part of the format.
    #[error("`{text}` is not an operator or a number of MaBoSS")]
    UnknownSymbol {
        /// The text of the operator or number.
        text: String,
    },
}

/// An expression that is prepared for fast evaluation in many states.
pub(crate) enum Program {
    Value(f64),
    /// The value of the variable with this index: 0 or 1.
    Variable(usize),
    Unary(fn(f64) -> f64, Box<Program>),
    Binary(fn(f64, f64) -> f64, Box<[Program; 2]>),
    All(Vec<Program>),
    Any(Vec<Program>),
    /// The condition and the two branches.
    Conditional(Box<[Program; 3]>),
}

impl Program {
    /// Prepares an expression. The function `resolve` gives the program for each name.
    pub(crate) fn new(
        expression: &Expression,
        resolve: &mut dyn FnMut(&str) -> Option<Program>,
    ) -> Result<Self, EvaluationError> {
        let mut parts = Vec::new();
        for child in expression.children() {
            parts.push(Program::new(child, resolve)?);
        }
        let symbol = |text: &str| {
            let text = text.to_owned();
            EvaluationError::UnknownSymbol { text }
        };
        match expression {
            Expression::Identifier { name, .. } => resolve(name).ok_or_else(|| {
                let name = name.clone();
                EvaluationError::UnknownName { name }
            }),
            Expression::Literal { text, .. } => {
                let value = parse_number(text).ok_or_else(|| symbol(text))?;
                Ok(Program::Value(value))
            }
            Expression::Call { name, .. } => {
                let unknown = || {
                    let name = name.clone();
                    EvaluationError::UnknownFunction { name }
                };
                let function = |unary, binary| match <[Program; 1]>::try_from(parts) {
                    Ok([value]) => Ok(Program::Unary(unary, Box::new(value))),
                    Err(parts) => {
                        let parts = parts.try_into().map_err(|_| unknown())?;
                        Ok(Program::Binary(binary, Box::new(parts)))
                    }
                };
                match name.as_str() {
                    "log" => function(f64::ln, |value, base| value.ln() / base.ln()),
                    "exp" => function(f64::exp, |value, base| (value * base.ln()).exp()),
                    _ => Err(unknown()),
                }
            }
            Expression::Prefix { operator, .. } => {
                let function: fn(f64) -> f64 = match operator.as_str() {
                    "!" => |value| number(value == 0.0),
                    "-" => |value| -value,
                    "+" => |value| value,
                    _ => return Err(symbol(operator)),
                };
                let operand = parts.pop().expect("a prefix operator has one operand");
                Ok(Program::Unary(function, Box::new(operand)))
            }
            Expression::Infix { operator, .. } => {
                let function: fn(f64, f64) -> f64 = match operator.as_str() {
                    "+" => |a, b| a + b,
                    "-" => |a, b| a - b,
                    "*" => |a, b| a * b,
                    "/" => |a, b| a / b,
                    "==" => |a, b| number(a == b),
                    "!=" => |a, b| number(a != b),
                    "<" => |a, b| number(a < b),
                    "<=" => |a, b| number(a <= b),
                    ">" => |a, b| number(a > b),
                    ">=" => |a, b| number(a >= b),
                    "^" => |a, b| number((a != 0.0) != (b != 0.0)),
                    _ => return Err(symbol(operator)),
                };
                let operands = parts.try_into().ok();
                let operands = operands.expect("an infix operator has two operands");
                Ok(Program::Binary(function, Box::new(operands)))
            }
            Expression::Nary { operator, .. } => match operator.as_str() {
                "&" => Ok(Program::All(parts)),
                "|" => Ok(Program::Any(parts)),
                _ => Err(symbol(operator)),
            },
            Expression::Conditional { .. } => {
                let parts = parts.try_into().ok();
                let parts = parts.expect("a conditional has three parts");
                Ok(Program::Conditional(Box::new(parts)))
            }
        }
    }

    /// The value in the given state of the variables.
    pub(crate) fn run(&self, state: &[bool]) -> f64 {
        match self {
            Program::Value(value) => *value,
            Program::Variable(index) => number(state[*index]),
            Program::Unary(function, operand) => function(operand.run(state)),
            Program::Binary(function, operands) => {
                let [left, right] = operands.as_ref();
                function(left.run(state), right.run(state))
            }
            Program::All(operands) => number(operands.iter().all(|o| o.run(state) != 0.0)),
            Program::Any(operands) => number(operands.iter().any(|o| o.run(state) != 0.0)),
            Program::Conditional(parts) => {
                let [condition, on_true, on_false] = parts.as_ref();
                match condition.run(state) != 0.0 {
                    true => on_true.run(state),
                    false => on_false.run(state),
                }
            }
        }
    }
}

fn number(condition: bool) -> f64 {
    f64::from(u8::from(condition))
}

fn parse_number(text: &str) -> Option<f64> {
    if text.eq_ignore_ascii_case("true") {
        return Some(1.0);
    }
    if text.eq_ignore_ascii_case("false") {
        return Some(0.0);
    }
    if let Some(digits) = text.strip_prefix("0x") {
        return parse_hexadecimal(digits);
    }
    // The other texts that Rust can parse are signs and words such as `inf`.
    let is_number = text.starts_with(|c: char| c.is_ascii_digit() || c == '.');
    text.parse().ok().filter(|_| is_number)
}

/// Reads a hexadecimal fraction with a binary exponent, such as `1.8p3`.
fn parse_hexadecimal(text: &str) -> Option<f64> {
    let (mantissa, exponent) = text.split_once(['p', 'P'])?;
    let whole = mantissa.find('.').unwrap_or(mantissa.len());
    if mantissa.len() == mantissa[whole..].len().min(1) {
        return None;
    }
    let mut value = 0.0;
    let mut scale = 1.0;
    for (index, c) in mantissa.char_indices().filter(|(index, _)| *index != whole) {
        let digit = f64::from(c.to_digit(16)?);
        if index < whole {
            value = value * 16.0 + digit;
        } else {
            // The scale becomes zero after many digits, which cannot change the value anymore.
            scale /= 16.0;
            value += digit * scale;
        }
    }
    Some(value * f64::powi(2.0, exponent.parse().ok()?))
}
