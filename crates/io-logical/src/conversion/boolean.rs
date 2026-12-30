//! Helpers for the formats in which every variable is Boolean and its update function is a single
//! expression.

use crate::conversion::log::Log;
use crate::conversion::names::rename_variables;
use crate::{
    ComparisonOperator, Condition, ConversionError, ConversionOptions, Dynamics, FunctionName,
    FunctionSymbol, Level, LevelExpression, LogicalModel, Regulation, UpdateFunction, Variable,
};
use biodivine_lib_io_core::{Expression, Span};

/// Changes a model so that a Boolean format can express its variables and their names.
///
/// `replace_missing` has to change the missing update functions that the format cannot express. The
/// Boolean encoding does not keep missing functions, so it also has to replace all of them when the
/// model is not [Boolean](is_boolean).
pub(crate) fn prepare(
    model: &LogicalModel,
    options: &ConversionOptions,
    is_valid_name: fn(&str) -> bool,
    replace_missing: fn(&mut LogicalModel, &mut Log),
    log: &mut Log,
) -> Result<LogicalModel, ConversionError> {
    for issue in model.validate_structure() {
        log.error(issue.code(), Some(issue.variable()), issue.to_string());
    }
    log.check()?;
    log.dropped_functions(model);

    let mut model = model.clone();
    model.remove_unused_functions();
    report_encoding(&model, options.dynamics(), log);
    replace_missing(&mut model, log);
    if !is_boolean(&model) {
        log.check()?;
        model = model.boolean_encoding();
    }
    rename_variables(&mut model, options.renaming(), is_valid_name, log);
    log.check()?;
    Ok(model)
}

/// Whether all variables and uninterpreted functions of the model have at most two levels.
pub(crate) fn is_boolean(model: &LogicalModel) -> bool {
    let mut variables = model.variables().iter();
    variables.all(|it| it.max_level() <= Level::ONE)
        && model.functions().iter().all(FunctionSymbol::is_boolean)
}

/// Reports what the Boolean encoding will replace, as errors if it is not allowed for variables.
fn report_encoding(model: &LogicalModel, dynamics: Dynamics, log: &mut Log) {
    for variable in model.variables() {
        let maximum = variable.max_level();
        if maximum <= Level::ONE {
            continue;
        }
        let message = format!("the variable has levels up to {maximum}, but the format is Boolean");
        if dynamics == Dynamics::Preserve {
            log.error("multi-valued-variable", Some(variable.name()), message);
        } else {
            let message = format!("{message}; one Boolean variable for each level replaces it");
            log.report("boolean-encoding", Some(variable.name()), message);
        }
    }
    for function in model.functions().iter().filter(|it| !it.is_boolean()) {
        let name = function.name();
        let message = format!(
            "the uninterpreted function `{name}` has more than two levels; Boolean functions with \
             one argument for each level replace it"
        );
        log.report("boolean-encoding", None, message);
    }
}

/// Turns unknown constants into inputs, and reports an error for every other variable without an
/// update function.
pub(crate) fn require_functions(model: &mut LogicalModel, log: &mut Log) {
    turn_constants_into_inputs(model, log);
    for variable in &model.variables {
        if variable.update_function().is_none() {
            let message = "the variable is regulated, but it has no update function";
            log.error("missing-update-function", Some(variable.name()), message);
        }
    }
}

/// Turns unknown constants into inputs, for formats that have no unknown functions.
pub(crate) fn turn_constants_into_inputs(model: &mut LogicalModel, log: &mut Log) {
    let is_missing = |it: &Variable| it.update_function().is_none();
    let before: Vec<bool> = model.variables.iter().map(is_missing).collect();
    model.turn_unknown_constants_into_inputs();
    for (variable, was_missing) in model.variables.iter().zip(before) {
        // Nothing is unknown about a variable with a single level.
        if was_missing && !is_missing(variable) && variable.max_level() > Level::ZERO {
            let message = "the variable is an unknown constant, which the format cannot express, so \
                           it is written as an input";
            log.report("unknown-constant-as-input", Some(variable.name()), message);
        }
    }
}

/// Reports the regulations of a model, for formats that cannot express them.
pub(crate) fn drop_regulations(regulations: &[Regulation], log: &mut Log) {
    log.dropped("regulations-dropped", regulations.len(), "regulation");
}

/// How a format writes Boolean expressions.
pub(crate) struct Syntax {
    pub(crate) not: &'static str,
    pub(crate) and: &'static str,
    pub(crate) or: &'static str,
    pub(crate) constant: fn(bool) -> Expression,
    /// Whether the format has uninterpreted functions.
    pub(crate) has_functions: bool,
}

/// The format has no uninterpreted functions.
pub(crate) struct UninterpretedFunction(FunctionName);

impl UninterpretedFunction {
    pub(crate) fn message(&self) -> String {
        format!(
            "the format has no uninterpreted functions, such as `{}`",
            self.0
        )
    }
}

impl Syntax {
    /// Writes the update function of a Boolean variable as a single expression.
    pub(crate) fn write(
        &self,
        function: &UpdateFunction,
    ) -> Result<Expression, UninterpretedFunction> {
        self.write_condition(&function.selects_at_least(Level::ONE))
    }

    /// This is recursive, so the parts that need more memory are in separate functions.
    fn write_condition(&self, condition: &Condition) -> Result<Expression, UninterpretedFunction> {
        match condition {
            Condition::True => Ok((self.constant)(true)),
            Condition::False => Ok((self.constant)(false)),
            Condition::Comparison {
                expression,
                operator,
                level,
            } => self.write_comparison(expression, *operator, *level),
            Condition::And(parts) => self.write_nary(self.and, parts, true),
            Condition::Or(parts) => self.write_nary(self.or, parts, false),
            Condition::Not(inner) => {
                let inner = self.write_condition(inner)?;
                Ok(Expression::prefix(self.not, inner))
            }
        }
    }

    fn write_comparison(
        &self,
        expression: &LevelExpression,
        operator: ComparisonOperator,
        level: Level,
    ) -> Result<Expression, UninterpretedFunction> {
        let holds = |value| operator.holds(value, level);
        match (holds(Level::ZERO), holds(Level::ONE)) {
            (false, true) => self.write_level(expression),
            (true, false) => Ok(Expression::prefix(self.not, self.write_level(expression)?)),
            (always, _) => Ok((self.constant)(always)),
        }
    }

    /// Writes an expression that has only the levels 0 and 1.
    fn write_level(
        &self,
        expression: &LevelExpression,
    ) -> Result<Expression, UninterpretedFunction> {
        match expression {
            LevelExpression::Variable(name) => Ok(Expression::identifier(name.as_str(), no_span())),
            LevelExpression::Call {
                function,
                arguments,
            } => self.write_call(function, arguments),
            LevelExpression::Condition(condition) => self.write_condition(condition),
        }
    }

    /// Writes "and" or "or". The value of the condition is `empty` when there are no parts.
    fn write_nary(
        &self,
        operator: &str,
        parts: &[Condition],
        empty: bool,
    ) -> Result<Expression, UninterpretedFunction> {
        let mut written = Vec::with_capacity(parts.len());
        for part in parts {
            written.push(self.write_condition(part)?);
        }
        Ok(Expression::nary(operator, written).unwrap_or_else(|| (self.constant)(empty)))
    }

    fn write_call(
        &self,
        function: &FunctionName,
        arguments: &[LevelExpression],
    ) -> Result<Expression, UninterpretedFunction> {
        if !self.has_functions {
            return Err(UninterpretedFunction(function.clone()));
        }
        if arguments.is_empty() {
            return Ok(Expression::identifier(function.as_str(), no_span()));
        }
        let mut written = Vec::with_capacity(arguments.len());
        for argument in arguments {
            written.push(self.write_level(argument)?);
        }
        Ok(Expression::call(function.as_str(), written, no_span()))
    }
}

/// The span of an expression that is not from a file.
pub(crate) fn no_span() -> Span {
    Span::new(0, 0)
}

/// Creates conditions for operators that the common model does not have.
///
/// The operands are repeated in the result, so nested operators can need an exponential amount of
/// memory. This type limits the size of all repeated operands in one model.
pub(crate) struct Expansion {
    remaining: usize,
}

/// The conditions would be too large.
#[derive(Debug)]
pub(crate) struct TooLarge;

impl TooLarge {
    pub(crate) const CODE: &'static str = "function-too-large";
    pub(crate) const MESSAGE: &'static str = "the common model does not have some operators of the \
         function, and the function is too large to write it without them";
}

impl Expansion {
    /// The number of parts of conditions that can be repeated.
    const LIMIT: usize = 1_000_000;

    pub(crate) fn new() -> Self {
        Self {
            remaining: Self::LIMIT,
        }
    }

    fn count(&mut self, repeated: &Condition) -> Result<(), TooLarge> {
        let remaining = self.remaining.checked_sub(repeated.size());
        self.remaining = remaining.ok_or(TooLarge)?;
        Ok(())
    }

    fn repeat(&mut self, condition: &Condition) -> Result<Condition, TooLarge> {
        self.count(condition)?;
        Ok(condition.clone())
    }

    /// The condition that exactly one of the operands holds.
    pub(crate) fn exclusive_or(
        &mut self,
        left: Condition,
        right: Condition,
    ) -> Result<Condition, TooLarge> {
        self.count(&left)?;
        self.count(&right)?;
        Ok(Condition::xor(left, right))
    }

    /// The condition that both operands hold, or none of them.
    pub(crate) fn equivalence(
        &mut self,
        left: Condition,
        right: Condition,
    ) -> Result<Condition, TooLarge> {
        self.count(&left)?;
        self.count(&right)?;
        Ok(Condition::iff(left, right))
    }

    /// The condition that `on_true` holds if `condition` does, and `on_false` otherwise.
    pub(crate) fn conditional(
        &mut self,
        condition: Condition,
        on_true: Condition,
        on_false: Condition,
    ) -> Result<Condition, TooLarge> {
        let when_true = Condition::and([self.repeat(&condition)?, on_true]);
        let when_false = Condition::and([!condition, on_false]);
        Ok(Condition::or([when_true, when_false]))
    }

    /// The condition that at least `count` of the operands hold.
    pub(crate) fn at_least(
        &mut self,
        count: usize,
        operands: &[Condition],
    ) -> Result<Condition, TooLarge> {
        if count == 0 {
            return Ok(Condition::True);
        }
        if count > operands.len() {
            return Ok(Condition::False);
        }
        let all: Result<Vec<_>, _> = operands.iter().map(|it| self.repeat(it)).collect();
        if count == operands.len() {
            return Ok(Condition::and(all?));
        }
        if count == 1 {
            return Ok(Condition::or(all?));
        }
        let first = self.repeat(&operands[0])?;
        let with_first = Condition::and([first, self.at_least(count - 1, &operands[1..])?]);
        Ok(Condition::or([
            with_first,
            self.at_least(count, &operands[1..])?,
        ]))
    }
}
