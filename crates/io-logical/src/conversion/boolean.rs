//! Helpers for the formats in which every variable is Boolean and its update function is a single
//! expression.

use crate::conversion::log::Log;
use crate::conversion::names::rename_variables;
use crate::{
    ComparisonOperator, Condition, ConversionError, ConversionOptions, Dynamics, Level,
    LogicalModel, Regulation, UpdateFunction, VariableName,
};
use biodivine_lib_io_core::{Expression, Span};
use std::collections::HashSet;

/// Changes a model so that a Boolean format can express its variables and their names.
pub(crate) fn prepare(
    model: &LogicalModel,
    options: &ConversionOptions,
    is_valid_name: fn(&str) -> bool,
    log: &mut Log,
) -> Result<LogicalModel, ConversionError> {
    log.check_structure(model)?;
    let mut multi_valued = model
        .variables()
        .iter()
        .filter(|it| it.max_level() > Level::ONE)
        .peekable();
    let is_boolean = multi_valued.peek().is_none();
    for variable in multi_valued {
        let maximum = variable.max_level();
        let message = format!("the variable has levels up to {maximum}, but the format is Boolean");
        if options.dynamics() == Dynamics::Preserve {
            log.error("multi-valued-variable", Some(variable.name()), message);
        } else {
            let input = match model.is_input(variable.name()) {
                true => ", with update functions that keep the level of the input",
                false => "",
            };
            let message =
                format!("{message}; one Boolean variable for each level replaces it{input}");
            log.report("boolean-encoding", Some(variable.name()), message);
        }
    }
    if !is_boolean {
        // The encoded model has no regulations, so these variables would become inputs.
        let regulated: HashSet<_> = model.regulations().iter().map(|it| it.target()).collect();
        let is_missing =
            |it: &&crate::Variable| it.update_function().is_none() && regulated.contains(it.name());
        for variable in model.variables().iter().filter(is_missing) {
            let message = "the variable is regulated, but it has no update function, which is not \
                           possible in a model with Boolean variables for each level";
            log.error("missing-update-function", Some(variable.name()), message);
        }
    }
    log.check()?;
    let mut result = if is_boolean {
        model.clone()
    } else {
        log.dropped(
            "regulations-dropped",
            model.regulations().len(),
            "regulation",
        );
        // These are the descriptions of the variables that are replaced.
        let encoded = model.boolean_encoding();
        let mut replaced = model.clone();
        let is_kept = |it: &crate::Variable| encoded.find_variable(it.name()).is_none();
        replaced.variables.retain(is_kept);
        *replaced.annotations_mut() = crate::Annotations::new();
        log.dropped_descriptions(&replaced);
        encoded
    };
    rename_variables(&mut result, options.renaming(), is_valid_name, log);
    log.check()?;
    Ok(result)
}

/// Turns inputs into identities, and reports an error for every other variable without an update
/// function.
pub(crate) fn require_functions(model: &mut LogicalModel, log: &mut Log) {
    let missing = |it: &&crate::Variable| it.update_function().is_none();
    let before: Vec<_> = model.variables().iter().filter(missing).cloned().collect();
    model.turn_inputs_into_identities();
    let after: HashSet<_> = model
        .variables()
        .iter()
        .filter(missing)
        .map(|it| it.name())
        .collect();
    for input in before.iter().filter(|it| !after.contains(it.name())) {
        let message = "the format has no inputs, so its update function keeps its level";
        log.report("input-as-identity", Some(input.name()), message);
    }
    check_functions(model, log);
}

/// Reports an error for every variable without an update function.
pub(crate) fn check_functions(model: &LogicalModel, log: &mut Log) {
    for variable in model.variables() {
        if variable.update_function().is_none() {
            let message = "the variable is regulated, but it has no update function";
            log.error("missing-update-function", Some(variable.name()), message);
        }
    }
}

/// Reports the regulations of a model, for formats that cannot express them.
pub(crate) fn drop_regulations(regulations: &[Regulation], log: &mut Log) {
    log.dropped("regulations-dropped", regulations.len(), "regulation");
}

/// How a format writes Boolean expressions.
pub(crate) struct Syntax<'a> {
    pub(crate) not: &'static str,
    pub(crate) and: &'static str,
    pub(crate) or: &'static str,
    pub(crate) constant: fn(bool) -> Expression,
    /// The name that is written for an uninterpreted function, or `None` when the format has no
    /// such functions.
    pub(crate) function_name: &'a dyn Fn(&str) -> Option<String>,
}

/// Writes the comparison of a variable with a level.
pub(crate) type WriteComparison<'a> =
    &'a dyn Fn(&VariableName, ComparisonOperator, Level) -> Expression;

/// The format has no uninterpreted functions.
pub(crate) struct UninterpretedFunction(String);

impl UninterpretedFunction {
    pub(crate) fn message(&self) -> String {
        format!(
            "the format has no uninterpreted functions, such as `{}`",
            self.0
        )
    }
}

impl Syntax<'_> {
    /// Writes the update function of a Boolean variable as a single expression.
    pub(crate) fn write(
        &self,
        function: &UpdateFunction,
    ) -> Result<Expression, UninterpretedFunction> {
        let write_comparison = |variable: &VariableName, operator, level| {
            self.write_comparison(variable, operator, level)
        };
        self.write_condition(&function.selects_at_least(Level::ONE), &write_comparison)
    }

    /// Writes a condition with the given function for comparisons.
    ///
    /// This is recursive, so the parts that need more memory are in separate functions.
    pub(crate) fn write_condition(
        &self,
        condition: &Condition,
        write_comparison: WriteComparison<'_>,
    ) -> Result<Expression, UninterpretedFunction> {
        match condition {
            Condition::True => Ok((self.constant)(true)),
            Condition::False => Ok((self.constant)(false)),
            Condition::Comparison {
                variable,
                operator,
                level,
            } => Ok(write_comparison(variable, *operator, *level)),
            Condition::And(parts) => self.write_nary(self.and, parts, true, write_comparison),
            Condition::Or(parts) => self.write_nary(self.or, parts, false, write_comparison),
            Condition::Not(inner) => {
                let inner = self.write_condition(inner, write_comparison)?;
                Ok(self.negate(inner))
            }
            Condition::Call {
                function,
                arguments,
            } => self.write_call(function, arguments, write_comparison),
        }
    }

    fn write_comparison(
        &self,
        variable: &VariableName,
        operator: ComparisonOperator,
        level: Level,
    ) -> Expression {
        let holds = |value| operator.holds(value, level);
        let variable = Expression::identifier(variable.as_str(), no_span());
        match (holds(Level::ZERO), holds(Level::ONE)) {
            (false, true) => variable,
            (true, false) => Expression::prefix(self.not, variable),
            (always, _) => (self.constant)(always),
        }
    }

    /// Uses the opposite operator for a comparison. `!x >= 2` would be confusing, and the official
    /// parser of TabularQual does not accept it.
    fn negate(&self, expression: Expression) -> Expression {
        let Expression::Infix {
            left,
            operator,
            right,
        } = expression
        else {
            return Expression::prefix(self.not, expression);
        };
        let opposite = match operator.as_str() {
            "<" => ">=",
            "<=" => ">",
            "=" => "!=",
            "!=" => "=",
            ">=" => "<",
            ">" => "<=",
            _ => unreachable!("only comparisons are written with these operators"),
        };
        Expression::infix(*left, opposite, *right)
    }

    /// Writes "and" or "or". The value of the condition is `empty` when there are no parts.
    fn write_nary(
        &self,
        operator: &str,
        parts: &[Condition],
        empty: bool,
        write_comparison: WriteComparison<'_>,
    ) -> Result<Expression, UninterpretedFunction> {
        let parts = self.write_all(parts, write_comparison)?;
        Ok(Expression::nary(operator, parts).unwrap_or_else(|| (self.constant)(empty)))
    }

    fn write_call(
        &self,
        function: &str,
        arguments: &[Condition],
        write_comparison: WriteComparison<'_>,
    ) -> Result<Expression, UninterpretedFunction> {
        let Some(name) = (self.function_name)(function) else {
            return Err(UninterpretedFunction(function.to_owned()));
        };
        let arguments = self.write_all(arguments, write_comparison)?;
        Ok(if arguments.is_empty() {
            Expression::identifier(name, no_span())
        } else {
            Expression::call(name, arguments, no_span())
        })
    }

    fn write_all(
        &self,
        parts: &[Condition],
        write_comparison: WriteComparison<'_>,
    ) -> Result<Vec<Expression>, UninterpretedFunction> {
        let mut result = Vec::with_capacity(parts.len());
        for part in parts {
            result.push(self.write_condition(part, write_comparison)?);
        }
        Ok(result)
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

    /// The number of parts that can still be added.
    pub(crate) fn remaining(&mut self) -> &mut usize {
        &mut self.remaining
    }

    /// Counts work or memory that is not proportional to the size of the model.
    pub(crate) fn spend(&mut self, amount: usize) -> Result<(), TooLarge> {
        self.remaining = self.remaining.checked_sub(amount).ok_or(TooLarge)?;
        Ok(())
    }

    pub(crate) fn repeat(&mut self, condition: &Condition) -> Result<Condition, TooLarge> {
        self.spend(condition.size())?;
        Ok(condition.clone())
    }

    /// The condition that exactly one of the operands holds.
    pub(crate) fn exclusive_or(
        &mut self,
        left: Condition,
        right: Condition,
    ) -> Result<Condition, TooLarge> {
        let only_left = Condition::and([self.repeat(&left)?, !self.repeat(&right)?]);
        Ok(Condition::or([only_left, Condition::and([!left, right])]))
    }

    /// The condition that both operands hold, or none of them.
    pub(crate) fn equivalence(
        &mut self,
        left: Condition,
        right: Condition,
    ) -> Result<Condition, TooLarge> {
        let both = Condition::and([self.repeat(&left)?, self.repeat(&right)?]);
        Ok(Condition::or([both, Condition::and([!left, !right])]))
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
