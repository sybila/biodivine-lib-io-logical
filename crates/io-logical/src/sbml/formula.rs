//! The formulas of function terms, which are written in MathML.

use super::element_name;
use super::write::Writer;
use crate::ComparisonOperator::{Equal, Greater, GreaterOrEqual, Less, LessOrEqual};
use crate::conversion::boolean::{Expansion, TooLarge, UninterpretedFunction};
use crate::{ComparisonOperator, Condition, Level, LevelExpression, VariableName};
use biodivine_lib_io_core::Expression;
use biodivine_lib_sbml::xml::XmlElement;
use biodivine_lib_xml_dom::Element;
use std::collections::HashMap;

/// The highest number of nested operators.
const MAX_DEPTH: usize = Expression::MAX_DEPTH;

/// Why a formula cannot be read: the code and the message of the error.
pub(super) struct FormulaError(pub(super) &'static str, pub(super) String);

impl From<TooLarge> for FormulaError {
    fn from(_: TooLarge) -> Self {
        Self(TooLarge::CODE, TooLarge::MESSAGE.to_owned())
    }
}

fn not_supported<T>(message: impl Into<String>) -> Result<T, FormulaError> {
    Err(FormulaError("formula-not-supported", message.into()))
}

/// The level that the identifier of an input or an output stands for.
pub(super) struct Constant {
    pub(super) level: Option<Level>,
    /// Whether a formula has the identifier.
    pub(super) is_used: bool,
}

impl Constant {
    pub(super) fn new(level: Option<Level>) -> Self {
        let is_used = false;
        Self { level, is_used }
    }
}

pub(super) struct FormulaReader<'a> {
    /// The identifiers of species.
    pub(super) species: &'a HashMap<String, usize>,
    /// The identifiers of inputs and outputs.
    pub(super) constants: &'a mut HashMap<String, Constant>,
    pub(super) expansion: &'a mut Expansion,
    /// Whether a formula has operators that the common model does not have.
    pub(super) is_changed: bool,
}

enum Operand {
    Variable(VariableName),
    Level(Level),
}

impl FormulaReader<'_> {
    /// Reads the content of a `math` element.
    pub(super) fn read_math(&mut self, math: &XmlElement) -> Result<Condition, FormulaError> {
        match math.child_elements().as_slice() {
            [formula] => self.read(formula, 1),
            _ => not_supported("the `math` element does not have a single formula"),
        }
    }

    /// This is recursive, so the parts that need more memory are in separate functions.
    fn read(&mut self, element: &XmlElement, depth: usize) -> Result<Condition, FormulaError> {
        if depth > MAX_DEPTH {
            return not_supported(format!("the formula has more than {MAX_DEPTH} levels"));
        }
        match element_name(element).as_str() {
            "true" => Ok(Condition::True),
            "false" => Ok(Condition::False),
            "apply" => self.read_apply(element, depth),
            name => unexpected(element, name),
        }
    }

    fn read_apply(
        &mut self,
        element: &XmlElement,
        depth: usize,
    ) -> Result<Condition, FormulaError> {
        let (operator, arguments) = split_apply(element);
        let first = element.child_elements().into_iter().next();
        if first.is_some_and(|it| !it.child_elements().is_empty()) {
            return not_supported(format!("the operator `{operator}` has content"));
        }
        match (operator.as_str(), arguments.as_slice()) {
            ("and" | "or", _) => self.read_nary(&operator, arguments, depth),
            ("xor", _) => self.read_exclusive_or(&arguments, depth),
            ("not", [inner]) => Ok(!self.read(inner, depth + 1)?),
            ("implies", [left, right]) => self.read_implication(left, right, depth),
            ("eq", [left, right]) if is_condition(left) || is_condition(right) => {
                self.read_equivalence(left, right, depth)
            }
            ("neq", [left, right]) if is_condition(left) || is_condition(right) => {
                self.read_exclusive_or(&arguments, depth)
            }
            ("neq", [_, _]) => {
                self.is_changed = true;
                Ok(!self.read_comparison(Equal, &arguments)?)
            }
            ("eq", [_, _, ..]) => self.read_comparison(Equal, &arguments),
            ("lt", [_, _, ..]) => self.read_comparison(Less, &arguments),
            ("leq", [_, _, ..]) => self.read_comparison(LessOrEqual, &arguments),
            ("gt", [_, _, ..]) => self.read_comparison(Greater, &arguments),
            ("geq", [_, _, ..]) => self.read_comparison(GreaterOrEqual, &arguments),
            ("not" | "implies" | "neq" | "eq" | "lt" | "leq" | "gt" | "geq", _) => {
                let count = arguments.len();
                not_supported(format!("`{operator}` cannot have {count} arguments"))
            }
            ("", _) => not_supported("an `apply` element has no operator"),
            _ => not_supported(format!("the operator `{operator}` is not supported")),
        }
    }

    /// Reads "and" or "or". Nested ones with the same operator are read in a loop, because long
    /// chains can be written in this way.
    fn read_nary(
        &mut self,
        operator: &str,
        arguments: Vec<XmlElement>,
        depth: usize,
    ) -> Result<Condition, FormulaError> {
        let mut parts = Vec::new();
        let mut remaining = arguments;
        remaining.reverse();
        while let Some(element) = remaining.pop() {
            if element_name(&element) == "apply" {
                let (inner, arguments) = split_apply(&element);
                let is_empty = |it: &XmlElement| it.child_elements().is_empty();
                if inner == operator && element.child_elements().first().is_some_and(is_empty) {
                    remaining.extend(arguments.into_iter().rev());
                    continue;
                }
            }
            parts.push(self.read(&element, depth + 1)?);
        }
        Ok(if operator == "and" {
            Condition::and(parts)
        } else {
            Condition::or(parts)
        })
    }

    fn read_exclusive_or(
        &mut self,
        arguments: &[XmlElement],
        depth: usize,
    ) -> Result<Condition, FormulaError> {
        self.is_changed = true;
        let mut result = Condition::False;
        for argument in arguments {
            let argument = self.read(argument, depth + 1)?;
            result = self.expansion.exclusive_or(result, argument)?;
        }
        Ok(result)
    }

    fn read_equivalence(
        &mut self,
        left: &XmlElement,
        right: &XmlElement,
        depth: usize,
    ) -> Result<Condition, FormulaError> {
        self.is_changed = true;
        let left = self.read(left, depth + 1)?;
        let right = self.read(right, depth + 1)?;
        Ok(self.expansion.equivalence(left, right)?)
    }

    fn read_implication(
        &mut self,
        left: &XmlElement,
        right: &XmlElement,
        depth: usize,
    ) -> Result<Condition, FormulaError> {
        self.is_changed = true;
        // The left side is in two new conditions: the negation, and the "or".
        let left = self.read(left, depth + 2)?;
        Ok(Condition::or([!left, self.read(right, depth + 1)?]))
    }

    /// Reads a comparison. With more than two arguments, each one is compared with the next one.
    fn read_comparison(
        &mut self,
        operator: ComparisonOperator,
        arguments: &[XmlElement],
    ) -> Result<Condition, FormulaError> {
        let operands: Result<Vec<_>, _> =
            arguments.iter().map(|it| self.read_operand(it)).collect();
        let pairs = operands?;
        let pairs = pairs
            .windows(2)
            .map(|pair| compare(operator, &pair[0], &pair[1]));
        Ok(Condition::and(pairs.collect::<Result<Vec<_>, _>>()?))
    }

    fn read_operand(&mut self, element: &XmlElement) -> Result<Operand, FormulaError> {
        let text = element.text_content();
        let text = text.trim();
        match element_name(element).as_str() {
            // The elements inside of a number separate the parts of a fraction or an exponent.
            "cn" if element.child_elements().is_empty() => match text.parse() {
                Ok(level) => Ok(Operand::Level(Level::new(level))),
                Err(_) => not_supported(format!("the number `{text}` is not a level")),
            },
            "ci" if element.child_elements().is_empty() => {
                if self.species.contains_key(text) {
                    let name = VariableName::new(text).expect("species have an identifier");
                    return Ok(Operand::Variable(name));
                }
                let Some(constant) = self.constants.get_mut(text) else {
                    let message = format!("`{text}` is not a species, an input or an output");
                    return Err(FormulaError("unknown-variable", message));
                };
                constant.is_used = true;
                match constant.level {
                    Some(level) => Ok(Operand::Level(level)),
                    None => not_supported(format!(
                        "`{text}` stands for the level of an input or an output, but that has none"
                    )),
                }
            }
            name => not_supported(format!(
                "the element `{name}` is not supported in a comparison"
            )),
        }
    }
}

/// Whether an element is a truth value, and not a level.
fn is_condition(element: &XmlElement) -> bool {
    matches!(element_name(element).as_str(), "apply" | "true" | "false")
}

/// The error for an element that is not a truth value.
fn unexpected(element: &XmlElement, name: &str) -> Result<Condition, FormulaError> {
    if name == "ci" {
        let text = element.text_content();
        let text = text.trim();
        return not_supported(format!(
            "the level `{text}` is used as a truth value; it must be compared with a number"
        ));
    }
    not_supported(format!(
        "the element `{name}` is not supported as a truth value"
    ))
}

/// The operator and the arguments of an `apply` element. The operator is empty when it is missing.
fn split_apply(element: &XmlElement) -> (String, Vec<XmlElement>) {
    let mut children = element.child_elements().into_iter();
    let operator = children.next().map(|it| element_name(&it));
    (operator.unwrap_or_default(), children.collect())
}

fn compare(
    operator: ComparisonOperator,
    left: &Operand,
    right: &Operand,
) -> Result<Condition, FormulaError> {
    match (left, right) {
        (Operand::Variable(variable), Operand::Level(level)) => {
            Ok(Condition::comparison(variable.clone(), operator, *level))
        }
        (Operand::Level(level), Operand::Variable(variable)) => {
            let mirrored = match operator {
                Less => Greater,
                LessOrEqual => GreaterOrEqual,
                Equal => Equal,
                GreaterOrEqual => LessOrEqual,
                Greater => Less,
            };
            Ok(Condition::comparison(variable.clone(), mirrored, *level))
        }
        (Operand::Level(left), Operand::Level(right)) => Ok(match operator.holds(*left, *right) {
            true => Condition::True,
            false => Condition::False,
        }),
        (Operand::Variable(left), Operand::Variable(right)) => not_supported(format!(
            "the variables `{left}` and `{right}` are compared; the common model can only compare \
             a variable with a level"
        )),
    }
}

/// Writes a condition as the last child of `parent`. This is recursive, so the parts that need more
/// memory are in separate functions.
pub(super) fn write_condition(
    writer: &mut Writer,
    parent: &Element,
    condition: &Condition,
    depth: usize,
) -> Result<(), String> {
    if depth > MAX_DEPTH {
        return Err(format!(
            "the update function has more than {MAX_DEPTH} levels"
        ));
    }
    let (operator, parts) = match condition {
        Condition::True => return write_constant(writer, parent, "true"),
        Condition::False => return write_constant(writer, parent, "false"),
        Condition::And(parts) if parts.is_empty() => return write_constant(writer, parent, "true"),
        Condition::Or(parts) if parts.is_empty() => return write_constant(writer, parent, "false"),
        Condition::Comparison {
            expression,
            operator,
            level,
        } => {
            return match expression {
                LevelExpression::Variable(variable) => {
                    write_comparison(writer, parent, variable, *operator, *level)
                }
                LevelExpression::Call { function, .. } => {
                    Err(UninterpretedFunction::new(function).message())
                }
                LevelExpression::Condition(inner) => {
                    let condition =
                        Condition::comparison(inner.as_ref().clone(), *operator, *level);
                    write_condition(writer, parent, &condition, depth)
                }
            };
        }
        Condition::And(_) => ("and", condition.children()),
        Condition::Or(_) => ("or", condition.children()),
        Condition::Not(_) => ("not", condition.children()),
    };
    let apply = write_operator(writer, parent, operator);
    for part in parts {
        write_condition(writer, &apply, part, depth + 1)?;
    }
    Ok(())
}

fn write_constant(writer: &mut Writer, parent: &Element, name: &str) -> Result<(), String> {
    writer.math(parent, name);
    Ok(())
}

fn write_operator(writer: &mut Writer, parent: &Element, operator: &str) -> Element {
    let apply = writer.math(parent, "apply");
    writer.math(&apply, operator);
    apply
}

fn write_comparison(
    writer: &mut Writer,
    parent: &Element,
    variable: &VariableName,
    operator: ComparisonOperator,
    level: Level,
) -> Result<(), String> {
    let operator = match operator {
        Less => "lt",
        LessOrEqual => "leq",
        Equal => "eq",
        GreaterOrEqual => "geq",
        Greater => "gt",
    };
    let apply = write_operator(writer, parent, operator);
    let identifier = writer.math(&apply, "ci");
    writer.text(&identifier, variable.as_str());
    let number = writer.math(&apply, "cn");
    writer.attribute(&number, "type", "integer");
    writer.text(&number, &level.to_string());
    Ok(())
}
