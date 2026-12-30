//! Conversions between [`LogicalModel`] and the `.bnet` format, which is supported by the crate
//! `biodivine-lib-io-bnet`.
//!
//! # Example
//!
//! This example reads a file, and then writes the model again.
//!
//! ```
//! use biodivine_lib_io_bnet::BnetModel;
//! use biodivine_lib_io_logical::{ConversionOptions, bnet};
//!
//! let file = "targets, factors\na, all(b, !c)\nb, a | c\n";
//! let file: BnetModel = file.parse().expect("valid");
//! let model = bnet::to_logical(&file).expect("not probabilistic").into_value();
//! assert!(model.variables()[2].is_input());
//!
//! let options = ConversionOptions::default();
//! let written = bnet::from_logical(&model, &options).expect("the model is Boolean");
//! assert_eq!(
//!     written.value().to_string(),
//!     "targets, factors\na, b & !c\nb, a | c\nc, c\n"
//! );
//! ```
//!
//! # From `.bnet`
//!
//! Each rule gives a Boolean variable with an update function. Names that are used in the rules,
//! but have no rule, are inputs after the other variables. An input has an update function that keeps
//! its level. The implication and the functions `all`,
//! `any`, `maj`, `sumgt` and `sumlt` are written with "and", "or" and "not".
//!
//! # To `.bnet`
//!
//! Every variable has a rule. The rule of an input keeps its level (`c, c`). A variable without
//! regulators and without an update function is written in the same way, because the format cannot
//! express that its function is not known. See
//! [`LogicalModel::turn_unknown_constants_into_inputs`].
//!
//! # Annotations
//!
//! A comment that starts with `#!` is an annotation, as in an `.aeon` file. The module
//! [`aeon`](crate::aeon) describes how annotations are read and written. The format has no regulations
//! and uninterpreted functions, so their annotations are not included.
//!
//! # Codes
//!
//! | code | kind | meaning |
//! | --- | --- | --- |
//! | `annotations-dropped` | report | the format has no links and notes, or cannot express the path of a property |
//! | `annotations-split` | report | a property has several lines, so it is written as several ones |
//! | `boolean-encoding` | report | Boolean variables replace a multi-valued one |
//! | `comments-dropped` | report | the common model has no comments |
//! | `display-names-dropped` | report | the format has no display names |
//! | `functions-dropped` | report | the format cannot declare an uninterpreted function that is not used |
//! | `history-dropped` | report | the format has no history of the model |
//! | `initial-levels-dropped` | report | the format has no initial levels |
//! | `model-name-dropped` | report | the name of the model has several lines |
//! | `operators-replaced` | report | a rule has operators that the common model does not have |
//! | `regulations-dropped` | report | the format has no regulations |
//! | `renamed` | report | the format does not allow a name |
//! | `unknown-constant-as-input` | report | an unknown constant is written as an input, because the format has no unknown functions |
//! | `unknown-annotation-target` | report | an annotation belongs to an object that is not in the model |
//! | `function-not-expressible` | error | the format cannot express an update function |
//! | `function-too-large` | error | a rule is too large without the operators that the common model does not have |
//! | `invalid-name` | error | the format does not allow a name, and [`Renaming::Allow`] is not set |
//! | `missing-update-function` | error | a variable is regulated, but has no update function |
//! | `multi-valued-variable` | error | the format is Boolean, and [`Dynamics::Change`] is not set |
//! | `probabilistic-model` | error | a rule has a probability |
//! | `repeated-target` | error | a variable has several rules |
//!
//! The errors of [`ValidationIssue`](crate::ValidationIssue) are also possible.
//!
//! [`Renaming::Allow`]: crate::Renaming::Allow
//! [`Dynamics::Change`]: crate::Dynamics::Change

use crate::conversion::annotations;
use crate::conversion::boolean::{self, Expansion, Syntax, TooLarge, no_span};
use crate::conversion::log::Log;
use crate::{
    Condition, Conversion, ConversionError, ConversionOptions, Level, LogicalModel, UpdateFunction,
    Variable, VariableName,
};
use biodivine_lib_io_bnet as format;
use biodivine_lib_io_bnet::BnetModel;
use biodivine_lib_io_core::Expression;
use std::collections::HashSet;

/// Converts a `.bnet` file to the common model. See the [module](self) for the details.
///
/// # Errors
///
/// Returns a [`ConversionError`] when the network is probabilistic, or when a rule is too large.
pub fn to_logical(model: &BnetModel) -> Result<Conversion<LogicalModel>, ConversionError> {
    let mut log = Log::default();
    if model.rules().any(|rule| rule.probability().is_some()) {
        let message = "the model is probabilistic, but the common model has no probabilities";
        log.error("probabilistic-model", None, message);
    }
    let mut seen = HashSet::new();
    for rule in model.rules() {
        if !seen.insert(rule.target().as_str()) {
            let name = name(rule.target().as_str());
            log.error(
                "repeated-target",
                Some(&name),
                "the variable has several rules",
            );
        }
    }
    log.check()?;

    let mut result = LogicalModel::new();
    let mut inputs = Vec::new();
    let mut expansion = Expansion::new();
    for rule in model.rules() {
        let mut variable = Variable::new(name(rule.target().as_str()));
        let mut reader = Reader {
            expansion: &mut expansion,
            is_changed: false,
        };
        match reader.read(rule.function()) {
            Ok(condition) => variable
                .set_update_function(Some(UpdateFunction::boolean(condition)))
                .expect("the variable is Boolean"),
            Err(TooLarge) => {
                log.error(TooLarge::CODE, Some(variable.name()), TooLarge::MESSAGE);
            }
        }
        if reader.is_changed {
            let message = "`and`, `or` and `not` replace the other operators and functions";
            log.report("operators-replaced", Some(variable.name()), message);
        }
        result.variables.push(variable);
        find_inputs(rule.function(), &mut seen, &mut inputs);
    }
    result.variables.extend(inputs);
    annotations::read_comments(model.comments(), "!", &mut result, &mut log);
    log.finish(result)
}

fn name(name: &str) -> VariableName {
    VariableName::new(name).expect("names in the format are not empty")
}

/// Adds a variable for each name that was not seen yet.
fn find_inputs<'a>(
    expression: &'a Expression,
    seen: &mut HashSet<&'a str>,
    inputs: &mut Vec<Variable>,
) {
    if let Expression::Identifier { name, .. } = expression
        && seen.insert(name)
    {
        let mut input = Variable::new(self::name(name));
        input
            .set_update_function(Some(input.identity()))
            .expect("the variable is Boolean");
        inputs.push(input);
    }
    for child in expression.children() {
        find_inputs(child, seen, inputs);
    }
}

struct Reader<'a> {
    expansion: &'a mut Expansion,
    /// Whether the function has operators that the common model does not have.
    is_changed: bool,
}

impl Reader<'_> {
    /// This is recursive, so the parts that need more memory are in separate functions.
    fn read(&mut self, expression: &Expression) -> Result<Condition, TooLarge> {
        match expression {
            Expression::Identifier { name, .. } => {
                Ok(Condition::at_least(&self::name(name), Level::ONE))
            }
            Expression::Literal { text, .. } if text == "0" => Ok(Condition::False),
            Expression::Literal { .. } => Ok(Condition::True),
            Expression::Prefix { operand, .. } => Ok(!self.read(operand)?),
            Expression::Nary { operator, operands } => self.read_nary(operator, operands),
            Expression::Infix { left, right, .. } => self.read_implication(left, right),
            Expression::Call {
                name, arguments, ..
            } => self.read_call(name, arguments),
            Expression::Conditional { .. } => unreachable!("the format has no such operator"),
        }
    }

    fn read_all(&mut self, expressions: &[Expression]) -> Result<Vec<Condition>, TooLarge> {
        let mut result = Vec::with_capacity(expressions.len());
        for expression in expressions {
            result.push(self.read(expression)?);
        }
        Ok(result)
    }

    fn read_nary(
        &mut self,
        operator: &str,
        operands: &[Expression],
    ) -> Result<Condition, TooLarge> {
        let operands = self.read_all(operands)?;
        Ok(if operator == "&" {
            Condition::and(operands)
        } else {
            Condition::or(operands)
        })
    }

    fn read_implication(
        &mut self,
        left: &Expression,
        right: &Expression,
    ) -> Result<Condition, TooLarge> {
        self.is_changed = true;
        let left = self.read(left)?;
        Ok(Condition::implies(left, self.read(right)?))
    }

    fn read_call(&mut self, name: &str, arguments: &[Expression]) -> Result<Condition, TooLarge> {
        self.is_changed = true;
        // The last argument of some functions is a number. When it is too large, it cannot be
        // reached anyway.
        let (number, operands) = match arguments.split_last() {
            Some((Expression::Literal { text, .. }, rest)) if name.starts_with("sum") => {
                (text.parse().unwrap_or(usize::MAX), rest)
            }
            _ => (0, arguments),
        };
        let operands = self.read_all(operands)?;
        self.expand_call(name, number, operands)
    }

    fn expand_call(
        &mut self,
        name: &str,
        number: usize,
        operands: Vec<Condition>,
    ) -> Result<Condition, TooLarge> {
        match name {
            "all" => Ok(Condition::and(operands)),
            "any" => Ok(Condition::or(operands)),
            "maj" => self.expansion.at_least(operands.len() / 2 + 1, &operands),
            "sumgt" => self.expansion.at_least(number.saturating_add(1), &operands),
            "sumlt" => Ok(!self.expansion.at_least(number, &operands)?),
            _ => unreachable!("the format has no such function"),
        }
    }
}

/// Converts the common model to a `.bnet` file. See the [module](self) for the details.
///
/// # Errors
///
/// Returns a [`ConversionError`] when the format cannot express the model, and the options do not
/// allow the necessary changes.
pub fn from_logical(
    model: &LogicalModel,
    options: &ConversionOptions,
) -> Result<Conversion<BnetModel>, ConversionError> {
    let mut log = Log::default();
    let is_valid = |name: &str| format::VariableName::new(name).is_ok();
    let original = model;
    let replace_missing = boolean::require_functions;
    let model = boolean::prepare(original, options, is_valid, replace_missing, &mut log)?;
    boolean::drop_regulations(original.regulations(), &mut log);
    log.dropped_initial_levels(&model);
    let comments = annotations::write_comments(&model, original, "!", &mut log);

    let syntax = Syntax {
        not: "!",
        and: "&",
        or: "|",
        constant: |value| Expression::literal(if value { "1" } else { "0" }, no_span()),
        has_functions: false,
    };
    let mut result = BnetModel::new();
    for comment in comments {
        let added = result.add_comment(comment);
        added.expect("an annotation has one line");
    }
    for variable in model.variables() {
        let Some(function) = variable.update_function() else {
            continue;
        };
        let target = format::VariableName::new(variable.name().as_str());
        let target = target.expect("invalid names were changed");
        let written = syntax.write(function).map_err(|it| it.message());
        let added = written.and_then(|function| {
            let added = result.add_rule(target, function, None);
            added.map_err(|error| error.to_string())
        });
        if let Err(message) = added {
            log.error("function-not-expressible", Some(variable.name()), message);
        }
    }
    log.finish(result)
}
