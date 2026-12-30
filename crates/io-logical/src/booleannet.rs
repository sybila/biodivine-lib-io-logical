//! Conversions between [`LogicalModel`] and the BooleanNet format, which is supported by the crate
//! `biodivine-lib-io-booleannet`.
//!
//! # Example
//!
//! This example reads a file, and then writes the model again.
//!
//! ```
//! use biodivine_lib_io_booleannet::BooleannetModel;
//! use biodivine_lib_io_logical::{ConversionOptions, Level, booleannet};
//!
//! let file = "a = True\na* = not b\nb* = a and (b or c)\n";
//! let file: BooleannetModel = file.parse().expect("valid");
//! let model = booleannet::to_logical(&file).expect("no random values").into_value();
//! assert_eq!(model.variables()[0].initial_level(), Some(Level::ONE));
//!
//! let options = ConversionOptions::default();
//! let written = booleannet::from_logical(&model, &options).expect("the model is Boolean");
//! assert_eq!(
//!     written.value().to_string(),
//!     "a = True\na* = not b\nb* = a and (b or c)\nc* = c\n"
//! );
//! ```
//!
//! # From BooleanNet
//!
//! Each variable is Boolean, and its rule gives the update function. Variables without a rule are
//! inputs, which have an update function that keeps their level. When there are several initial values of a variable, the last one is used.
//!
//! # To BooleanNet
//!
//! The initial values are before the rules. Every variable has a rule. The rule of an input keeps
//! its level (`c* = c`). A variable without regulators and without an update function is written in
//! the same way, because the format cannot express that its function is not known. See
//! [`LogicalModel::turn_unknown_constants_into_inputs`].
//!
//! BooleanNet itself does not allow two names that only differ in the letter case. This is not
//! checked.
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
//! | `model-name-dropped` | report | the name of the model has several lines |
//! | `random-initial-values-dropped` | report | the common model has no random initial values |
//! | `ranks-dropped` | report | the common model has no ranks of update rules |
//! | `regulations-dropped` | report | the format has no regulations |
//! | `renamed` | report | the format does not allow a name |
//! | `repeated-initial-values-dropped` | report | a later line gives another initial value |
//! | `unknown-constant-as-input` | report | an unknown constant is written as an input, because the format has no unknown functions |
//! | `unknown-annotation-target` | report | an annotation belongs to an object that is not in the model |
//! | `function-not-expressible` | error | the format cannot express an update function |
//! | `invalid-name` | error | the format does not allow a name, and [`Renaming::Allow`] is not set |
//! | `invalid-number` | error | a rule has a number other than `0` and `1` |
//! | `missing-update-function` | error | a variable is regulated, but has no update function |
//! | `multi-valued-variable` | error | the format is Boolean, and [`Dynamics::Change`] is not set |
//! | `random-constant` | error | a rule has the constant `Random` |
//! | `repeated-target` | error | a variable has several rules |
//!
//! The errors of [`ValidationIssue`](crate::ValidationIssue) are also possible.
//!
//! [`Renaming::Allow`]: crate::Renaming::Allow
//! [`Dynamics::Change`]: crate::Dynamics::Change

use crate::conversion::annotations;
use crate::conversion::boolean::{self, Syntax, no_span};
use crate::conversion::log::Log;
use crate::{
    Condition, Conversion, ConversionError, ConversionOptions, Level, LogicalModel, UpdateFunction,
    Variable, VariableName,
};
use biodivine_lib_io_booleannet as format;
use biodivine_lib_io_booleannet::{BooleannetModel, InitialValue};
use biodivine_lib_io_core::Expression;
use std::collections::{HashMap, HashSet};

/// Converts a BooleanNet file to the common model. See the [module](self) for the details.
///
/// # Errors
///
/// Returns a [`ConversionError`] when a variable has several rules, or when a rule has a constant
/// that is not Boolean.
pub fn to_logical(model: &BooleannetModel) -> Result<Conversion<LogicalModel>, ConversionError> {
    let mut log = Log::default();
    let mut functions = HashMap::new();
    let mut initial_levels = HashMap::new();
    let mut names: Vec<&str> = model
        .variables()
        .map(format::VariableName::as_str)
        .collect();
    let mut seen: HashSet<&str> = names.iter().copied().collect();
    for rule in model.rules() {
        let target = rule.target().as_str();
        let variable = name(target);
        let function = read(rule.function()).unwrap_or_else(|InvalidConstant { code, message }| {
            log.error(code, Some(&variable), message);
            Condition::False
        });
        if functions.insert(target, function).is_some() {
            let message = "the variable has several rules";
            log.error("repeated-target", Some(&variable), message);
        }
        find_inputs(rule.function(), &mut seen, &mut names);
    }
    let mut repeated = 0;
    for (variable, value) in model.initial_values() {
        let level = match value {
            InitialValue::True => Some(Level::ONE),
            InitialValue::False => Some(Level::ZERO),
            InitialValue::Random => None,
        };
        let previous = initial_levels.insert(variable.as_str(), level);
        repeated += usize::from(previous.is_some_and(|it| it != level));
    }
    log.dropped(
        "repeated-initial-values-dropped",
        repeated,
        "repeated initial value",
    );

    let mut result = LogicalModel::new();
    let mut random = 0;
    for name in names {
        let mut variable = Variable::new(self::name(name));
        let function = functions.remove(name).map(UpdateFunction::boolean);
        let function = function.unwrap_or_else(|| variable.identity());
        let initial = initial_levels.get(name).copied();
        if initial == Some(None) {
            random += 1;
        }
        variable
            .set_update_function(Some(function))
            .and_then(|()| variable.set_initial_level(initial.flatten()))
            .expect("the variable is Boolean");
        result.variables.push(variable);
    }
    log.dropped(
        "random-initial-values-dropped",
        random,
        "random initial value",
    );
    let ranks = model.rules().filter(|rule| rule.rank().is_some()).count();
    log.dropped("ranks-dropped", ranks, "rank");
    annotations::read_comments(model.comments(), "!", &mut result, &mut log);
    log.finish(result)
}

fn name(name: &str) -> VariableName {
    VariableName::new(name).expect("names in the format are not empty")
}

/// Adds the variables that only appear in update functions.
fn find_inputs<'a>(
    expression: &'a Expression,
    seen: &mut HashSet<&'a str>,
    names: &mut Vec<&'a str>,
) {
    if let Expression::Identifier { name, .. } = expression
        && format::VariableName::new(name).is_ok()
        && seen.insert(name)
    {
        names.push(name);
    }
    for child in expression.children() {
        find_inputs(child, seen, names);
    }
}

/// A constant that is not a Boolean value.
struct InvalidConstant {
    code: &'static str,
    message: String,
}

fn read(expression: &Expression) -> Result<Condition, InvalidConstant> {
    Ok(match expression {
        Expression::Identifier { name, .. } => match name.as_str() {
            "True" => Condition::True,
            "False" => Condition::False,
            "Random" => {
                return Err(InvalidConstant {
                    code: "random-constant",
                    message: "the common model has no random values".to_owned(),
                });
            }
            name => Condition::at_least(&self::name(name), Level::ONE),
        },
        Expression::Literal { text, .. } => match text.as_str() {
            "0" => Condition::False,
            "1" => Condition::True,
            _ => {
                return Err(InvalidConstant {
                    code: "invalid-number",
                    message: format!("the number `{text}` is not a Boolean value"),
                });
            }
        },
        Expression::Prefix { operand, .. } => !read(operand)?,
        Expression::Nary { operator, operands } => {
            let operands: Result<Vec<_>, _> = operands.iter().map(read).collect();
            match operator.as_str() {
                "and" => Condition::and(operands?),
                _ => Condition::or(operands?),
            }
        }
        Expression::Call { .. } | Expression::Infix { .. } | Expression::Conditional { .. } => {
            unreachable!("the format has no such expression")
        }
    })
}

/// Converts the common model to a BooleanNet file. See the [module](self) for the details.
///
/// # Errors
///
/// Returns a [`ConversionError`] when the format cannot express the model, and the options do not
/// allow the necessary changes.
pub fn from_logical(
    model: &LogicalModel,
    options: &ConversionOptions,
) -> Result<Conversion<BooleannetModel>, ConversionError> {
    let mut log = Log::default();
    let is_valid = |name: &str| format::VariableName::new(name).is_ok();
    let original = model;
    let replace_missing = boolean::require_functions;
    let model = boolean::prepare(original, options, is_valid, replace_missing, &mut log)?;
    boolean::drop_regulations(original.regulations(), &mut log);
    let comments = annotations::write_comments(&model, original, "!", &mut log);

    let target = |variable: &Variable| {
        let name = format::VariableName::new(variable.name().as_str());
        name.expect("invalid names were changed")
    };
    let syntax = Syntax {
        not: "not",
        and: "and",
        or: "or",
        constant: |value| Expression::identifier(if value { "True" } else { "False" }, no_span()),
        has_functions: false,
    };
    let mut result = BooleannetModel::new();
    for comment in comments {
        let added = result.add_comment(comment);
        added.expect("an annotation has one line");
    }
    for variable in model.variables() {
        if let Some(level) = variable.initial_level() {
            let value = match level {
                Level::ZERO => InitialValue::False,
                _ => InitialValue::True,
            };
            result.add_initial_value(target(variable), value);
        }
    }
    for variable in model.variables() {
        let Some(function) = variable.update_function() else {
            continue;
        };
        let written = syntax.write(function).map_err(|it| it.message());
        let added = written.and_then(|function| {
            let added = result.add_rule(target(variable), function, None);
            added.map_err(|error| error.to_string())
        });
        if let Err(message) = added {
            log.error("function-not-expressible", Some(variable.name()), message);
        }
    }
    log.finish(result)
}
