//! Conversions between [`LogicalModel`] and the `.aeon` format, which is supported by the crate
//! `biodivine-lib-io-aeon`.
//!
//! # Example
//!
//! This example reads a partially specified network, and then writes it again.
//!
//! ```
//! use biodivine_lib_io_aeon::AeonModel;
//! use biodivine_lib_io_logical::{ConversionOptions, Sign, aeon};
//!
//! let file = "a -> b\nc -|? b\n$b: a & f(c)\n";
//! let file: AeonModel = file.parse().expect("valid");
//! let model = aeon::to_logical(&file).expect("the functions are small").into_value();
//! assert_eq!(model.regulations()[1].sign(), Sign::Negative);
//!
//! let options = ConversionOptions::default();
//! let written = aeon::from_logical(&model, &options).expect("the model is Boolean");
//! assert_eq!(written.value(), &file);
//! ```
//!
//! # From `.aeon`
//!
//! Every variable is Boolean. An observable regulation is [`Essentiality::Essential`], and the
//! other ones are [`Essentiality::Unrestricted`]. Each name in an update function that is not a
//! variable is an uninterpreted function, and the model gets a [`FunctionSymbol`] for it. The
//! operators `^`, `=>` and `<=>` are written with "and", "or" and "not".
//!
//! # To `.aeon`
//!
//! - A regulation is observable if it is essential. The format cannot express
//!   [`Sign::Dual`] and [`Essentiality::Inessential`], so they are written as unrestricted.
//! - The format allows one regulation for each source and target. When there are several, they are
//!   merged. The result has an unrestricted sign unless all of them have the same one. It is
//!   essential if one of them is, and inessential if all of them are.
//! - AEON needs a regulation for every variable that an update function uses. The missing ones are
//!   added, with an unrestricted sign and essentiality (`a -?? b`).
//! - An input regulates itself, because its update function keeps its level (`$a: a`). AEON then
//!   treats it as a part of the state. Often, an unknown constant is more useful, because AEON
//!   considers all of its values at once. See
//!   [`LogicalModel::turn_inputs_into_unknown_constants`].
//! - A missing update function is also missing in the file, with two exceptions. A variable that no
//!   regulation mentions gets a new uninterpreted function (`$a: f_a`), because it would not be in the
//!   file otherwise. In a multi-valued model, all missing functions are replaced in this way, because
//!   several Boolean variables can depend on the same one. See
//!   [`LogicalModel::turn_unknown_functions_into_symbols`].
//! - The order of the variables follows from the order of the regulations, so it can change.
//!
//! # Codes
//!
//! | code | kind | meaning |
//! | --- | --- | --- |
//! | `annotations-dropped` | report | the common model has other annotations than the format |
//! | `boolean-encoding` | report | Boolean variables or functions replace a multi-valued one, as in [`LogicalModel::boolean_encoding`] |
//! | `comments-dropped` | report | the common model has no comments |
//! | `display-names-dropped` | report | the format has no display names |
//! | `essentiality-changed` | report | an inessential regulation is written as an unrestricted one |
//! | `function-added` | report | a new uninterpreted function replaces a missing update function |
//! | `function-renamed` | report | the format does not allow the name of an uninterpreted function |
//! | `functions-dropped` | report | the format cannot declare an uninterpreted function that is not used |
//! | `initial-levels-dropped` | report | the format has no initial levels |
//! | `operators-replaced` | report | a function has operators that the common model does not have |
//! | `regulations-added` | report | an update function uses variables without a regulation |
//! | `regulations-merged` | report | several regulations have the same source and target |
//! | `renamed` | report | the format does not allow a name |
//! | `sign-changed` | report | a dual sign is written as an unrestricted one |
//! | `function-not-expressible` | error | the format cannot express an update function |
//! | `function-too-large` | error | a function is too large without the operators that the common model does not have |
//! | `invalid-name` | error | the format does not allow a name, and [`Renaming::Allow`] is not set |
//! | `multi-valued-variable` | error | the format is Boolean, and [`Dynamics::Change`] is not set |
//!
//! The errors of [`ValidationIssue`](crate::ValidationIssue) are also possible.
//!
//! [`Dynamics::Change`]: crate::Dynamics::Change

use crate::conversion::boolean::{self, Expansion, Syntax, TooLarge, UnknownFunctions, no_span};
use crate::conversion::log::Log;
use crate::conversion::names::make_valid;
use crate::unique_names::UniqueNames;
use crate::{
    ComparisonOperator, Condition, Conversion, ConversionError, ConversionOptions, Essentiality,
    FunctionSymbol, Level, LevelExpression, LogicalModel, Regulation, Renaming, Sign,
    UpdateFunction, Variable, VariableName,
};
use biodivine_lib_io_aeon as format;
use biodivine_lib_io_aeon::AeonModel;
use biodivine_lib_io_core::Expression;
use std::collections::{HashMap, HashSet};

/// Converts an `.aeon` file to the common model. See the [module](self) for the details.
///
/// # Errors
///
/// Returns a [`ConversionError`] when an update function is too large.
pub fn to_logical(model: &AeonModel) -> Result<Conversion<LogicalModel>, ConversionError> {
    let mut log = Log::default();
    let mut result = LogicalModel::new();
    let mut functions = HashMap::new();
    for function in model.update_functions() {
        functions.insert(function.target(), function.function());
    }
    let names: HashSet<&str> = model
        .variables()
        .map(format::VariableName::as_str)
        .collect();
    let mut expansion = Expansion::new();
    let mut declared = HashSet::new();
    for target in model.variables() {
        let mut variable = Variable::new(name(target.as_str()));
        if let Some(function) = functions.get(target) {
            let mut reader = Reader {
                variables: &names,
                expansion: &mut expansion,
                functions: &mut result.functions,
                declared: &mut declared,
                is_changed: false,
            };
            match reader.read(function) {
                Ok(condition) => variable
                    .set_update_function(Some(UpdateFunction::boolean(condition)))
                    .expect("the variable is Boolean"),
                Err(TooLarge) => {
                    log.error(TooLarge::CODE, Some(variable.name()), TooLarge::MESSAGE);
                }
            }
            if reader.is_changed {
                let message = "`and`, `or` and `not` replace the other operators";
                log.report("operators-replaced", Some(variable.name()), message);
            }
        }
        result.variables.push(variable);
    }
    for regulation in model.regulations() {
        let [source, target] = [regulation.source(), regulation.target()];
        let sign = match regulation.sign() {
            format::Sign::Positive => Sign::Positive,
            format::Sign::Negative => Sign::Negative,
            format::Sign::Unknown => Sign::Unrestricted,
        };
        let essentiality = if regulation.is_observable() {
            Essentiality::Essential
        } else {
            Essentiality::Unrestricted
        };
        let regulation = Regulation::new(name(source.as_str()), name(target.as_str()))
            .with_sign(sign)
            .with_essentiality(essentiality);
        result.regulations.push(regulation);
    }
    log.dropped("comments-dropped", model.comments().count(), "comment");
    let annotations = model.annotations().count();
    log.dropped("annotations-dropped", annotations, "annotation");
    log.finish(result)
}

fn name(name: &str) -> VariableName {
    VariableName::new(name).expect("names in the format are not empty")
}

/// The condition that a Boolean function has the value 1.
fn call(function: &str, arguments: Vec<Condition>) -> Condition {
    let arguments = arguments.into_iter().map(LevelExpression::from_boolean);
    let call = LevelExpression::call(function, arguments);
    Condition::comparison(call, ComparisonOperator::GreaterOrEqual, Level::ONE)
}

struct Reader<'a> {
    variables: &'a HashSet<&'a str>,
    expansion: &'a mut Expansion,
    /// The uninterpreted functions that were found, in the order of their first use.
    functions: &'a mut Vec<FunctionSymbol>,
    /// The names of `functions`.
    declared: &'a mut HashSet<String>,
    /// Whether the function has operators that the common model does not have.
    is_changed: bool,
}

impl Reader<'_> {
    /// This is recursive, so the parts that need more memory are in separate functions.
    fn read(&mut self, expression: &Expression) -> Result<Condition, TooLarge> {
        match expression {
            Expression::Identifier { name, .. } => Ok(self.read_name(name)),
            Expression::Call {
                name, arguments, ..
            } => {
                self.declare(name, arguments.len());
                Ok(call(name, self.read_all(arguments)?))
            }
            Expression::Prefix { operand, .. } => Ok(!self.read(operand)?),
            Expression::Nary { operator, operands } => self.read_nary(operator, operands),
            Expression::Infix {
                left,
                operator,
                right,
            } => self.read_infix(left, operator, right),
            Expression::Literal { .. } | Expression::Conditional { .. } => {
                unreachable!("the format has no such expression")
            }
        }
    }

    fn read_all(&mut self, expressions: &[Expression]) -> Result<Vec<Condition>, TooLarge> {
        let mut result = Vec::with_capacity(expressions.len());
        for expression in expressions {
            result.push(self.read(expression)?);
        }
        Ok(result)
    }

    /// Adds an uninterpreted function to the model. The format ensures that the number of arguments
    /// is always the same.
    fn declare(&mut self, name: &str, arity: usize) {
        if self.declared.insert(name.to_owned()) {
            let function = FunctionSymbol::boolean(name, arity);
            self.functions
                .push(function.expect("names in the format are not empty"));
        }
    }

    fn read_name(&mut self, name: &str) -> Condition {
        match name {
            "true" | "True" | "1" => Condition::True,
            "false" | "False" | "0" => Condition::False,
            name if self.variables.contains(name) => {
                Condition::at_least(&self::name(name), Level::ONE)
            }
            name => {
                self.declare(name, 0);
                call(name, Vec::new())
            }
        }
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

    fn read_infix(
        &mut self,
        left: &Expression,
        operator: &str,
        right: &Expression,
    ) -> Result<Condition, TooLarge> {
        self.is_changed = true;
        let left = self.read(left)?;
        let right = self.read(right)?;
        match operator {
            "^" => self.expansion.exclusive_or(left, right),
            "=>" => Ok(Condition::or([!left, right])),
            _ => self.expansion.equivalence(left, right),
        }
    }
}

/// Converts the common model to an `.aeon` file. See the [module](self) for the details.
///
/// # Errors
///
/// Returns a [`ConversionError`] when the format cannot express the model, and the options do not
/// allow the necessary changes.
pub fn from_logical(
    model: &LogicalModel,
    options: &ConversionOptions,
) -> Result<Conversion<AeonModel>, ConversionError> {
    let mut log = Log::default();
    let unknown = UnknownFunctions::TurnIntoSymbols;
    let mut model = boolean::prepare(model, options, unknown, is_valid_name, &mut log)?;
    write_unmentioned(&mut model, &mut log);
    let function_names = rename_functions(&model, options.renaming(), &mut log);
    log.check()?;
    log.dropped_initial_levels(&model);
    log.dropped_descriptions(&model);

    let regulations = merge_regulations(&model, &mut log);
    for regulation in &regulations {
        if regulation.essentiality() == Essentiality::Inessential {
            let source = regulation.source();
            let message =
                format!("the inessential regulation by `{source}` is written as unrestricted");
            log.report("essentiality-changed", Some(regulation.target()), message);
        }
    }
    let regulations = add_missing_regulations(&model, regulations, &mut log);
    let mut result = AeonModel::new();
    for regulation in &regulations {
        result
            .add_regulation(write_regulation(regulation))
            .expect("the regulations are unique");
    }

    let syntax = Syntax {
        not: "!",
        and: "&",
        or: "|",
        constant: |value| Expression::identifier(if value { "true" } else { "false" }, no_span()),
        function_name: &|name| function_names.get(name).cloned(),
    };
    for variable in model.variables() {
        let Some(function) = variable.update_function() else {
            continue;
        };
        let written = syntax.write(function).map_err(|it| it.message());
        let added = written.and_then(|function| {
            let added = result.add_update_function(write_name(variable.name()), function);
            added.map_err(|error| error.to_string())
        });
        if let Err(message) = added {
            log.error("function-not-expressible", Some(variable.name()), message);
        }
    }
    log.finish(result)
}

/// Gives a function to the variables without one that would not be in the file.
fn write_unmentioned(model: &mut LogicalModel, log: &mut Log) {
    let mut mentioned = Vec::new();
    for regulation in model.regulations() {
        mentioned.extend([regulation.source(), regulation.target()]);
    }
    let functions = model
        .variables()
        .iter()
        .filter_map(Variable::update_function);
    for term in functions.flat_map(UpdateFunction::terms) {
        term.condition().find_variables(&mut mentioned);
    }
    let mentioned: HashSet<VariableName> = mentioned.into_iter().cloned().collect();
    for variable in &mut model.variables {
        if variable.update_function().is_some() {
            continue;
        }
        if variable.max_level() == Level::ZERO {
            // The format has no variables with a single level, so they need a constant function.
            variable
                .set_update_function(Some(variable.identity()))
                .expect("the function selects only levels of the variable");
        } else if !mentioned.contains(variable.name()) {
            let message = "no regulation mentions the variable, so a new uninterpreted function \
                           replaces the missing update function";
            log.report("function-added", Some(variable.name()), message);
        }
    }
    model.turn_into_symbols(|it| !mentioned.contains(it.name()));
}

fn is_valid_name(name: &str) -> bool {
    format::VariableName::new(name).is_ok()
}

fn write_name(name: &VariableName) -> format::VariableName {
    format::VariableName::new(name.as_str()).expect("invalid names were changed")
}

fn write_regulation(regulation: &Regulation) -> format::Regulation {
    let new = match regulation.essentiality() {
        Essentiality::Essential => format::Regulation::new,
        Essentiality::Inessential | Essentiality::Unrestricted => format::Regulation::unobservable,
    };
    let sign = match regulation.sign() {
        Sign::Positive => format::Sign::Positive,
        Sign::Negative => format::Sign::Negative,
        Sign::Dual | Sign::Unrestricted => format::Sign::Unknown,
    };
    let [source, target] = [regulation.source(), regulation.target()].map(write_name);
    new(source, target, sign)
}

/// Chooses the names that are written for the uninterpreted functions. They have to be valid, and
/// different from the names of variables.
fn rename_functions(
    model: &LogicalModel,
    renaming: Renaming,
    log: &mut Log,
) -> HashMap<String, String> {
    let used = model.used_functions();
    let functions = model.functions().iter().map(FunctionSymbol::name);

    let variables: Vec<&str> = model
        .variables()
        .iter()
        .map(|it| it.name().as_str())
        .collect();
    let is_variable: HashSet<&str> = variables.iter().copied().collect();
    let (valid, invalid): (Vec<&str>, Vec<&str>) = functions
        .filter(|name| used.contains(name))
        .partition(|name| is_valid_name(name) && !is_variable.contains(name));
    let mut unique = UniqueNames::new(variables.into_iter().chain(valid.iter().copied()));
    let mut names = HashMap::new();
    for name in valid {
        names.insert(name.to_owned(), name.to_owned());
    }
    for name in invalid {
        if renaming == Renaming::Forbid {
            let message = format!(
                "the format does not allow the name `{name}` of an uninterpreted function, or it \
                 is also the name of a variable"
            );
            log.error("invalid-name", None, message);
        } else {
            let new = unique.create(&make_valid(name, is_valid_name));
            let message = format!("the new name of the uninterpreted function `{name}` is `{new}`");
            log.report("function-renamed", None, message);
            names.insert(name.to_owned(), new);
        }
    }
    names
}

/// The essentiality of two regulations together.
fn merge_essentiality(first: Essentiality, second: Essentiality) -> Essentiality {
    match (first, second) {
        _ if first == second => first,
        (Essentiality::Essential, _) | (_, Essentiality::Essential) => Essentiality::Essential,
        _ => Essentiality::Unrestricted,
    }
}

/// Merges the regulations with the same source and target, at the position of the first one.
fn merge_regulations(model: &LogicalModel, log: &mut Log) -> Vec<Regulation> {
    let mut result: Vec<Regulation> = Vec::new();
    let mut positions = HashMap::new();
    let mut merged = HashSet::new();
    for regulation in model.regulations() {
        let pair = (regulation.source(), regulation.target());
        if regulation.sign() == Sign::Dual {
            let source = regulation.source();
            let message =
                format!("the sign of the regulation by `{source}` is written as unrestricted");
            log.report("sign-changed", Some(regulation.target()), message);
        }
        let position = *positions.entry(pair).or_insert(result.len());
        let Some(first) = result.get_mut(position) else {
            result.push(regulation.clone());
            continue;
        };
        if first.sign() != regulation.sign() {
            *first = first.clone().with_sign(Sign::Unrestricted);
        }
        let essentiality = merge_essentiality(first.essentiality(), regulation.essentiality());
        *first = first.clone().with_essentiality(essentiality);
        if merged.insert(pair) {
            let source = regulation.source();
            let message = format!("several regulations by `{source}` are written as one");
            log.report("regulations-merged", Some(regulation.target()), message);
        }
    }
    result
}

/// Adds a regulation for each variable that is used in an update function without one.
fn add_missing_regulations(
    model: &LogicalModel,
    mut regulations: Vec<Regulation>,
    log: &mut Log,
) -> Vec<Regulation> {
    let mut known: HashSet<(VariableName, VariableName)> = HashSet::new();
    for regulation in &regulations {
        known.insert((regulation.source().clone(), regulation.target().clone()));
    }
    for variable in model.variables() {
        let mut used = Vec::new();
        for term in variable
            .update_function()
            .into_iter()
            .flat_map(|it| it.terms())
        {
            term.condition().find_variables(&mut used);
        }
        let mut sources = Vec::new();
        for source in used {
            if known.insert((source.clone(), variable.name().clone())) {
                sources.push(format!("`{source}`"));
                regulations.push(Regulation::new(source.clone(), variable.name().clone()));
            }
        }
        if !sources.is_empty() {
            let sources = sources.join(", ");
            let message = format!("the update function uses {sources} without a regulation");
            log.report("regulations-added", Some(variable.name()), message);
        }
    }
    regulations
}
