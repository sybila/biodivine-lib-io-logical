//! Helpers for the formats in which every variable is Boolean and its update function is a single
//! expression.

use crate::conversion::log::Log;
use crate::conversion::names::rename_variables;
use crate::{
    ComparisonOperator, Condition, ConversionError, ConversionOptions, Dynamics, FunctionName,
    FunctionSymbol, Level, LevelExpression, LogicalModel, Regulation, UpdateFunction, Variable,
    VariableName,
};
use biodivine_lib_io_core::{Expression, Span};
use std::collections::HashSet;

/// What to do with variables that have no update function.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum UnknownFunctions {
    /// The format cannot express them. Only unknown constants are allowed, which become inputs.
    Forbid,
    /// New uninterpreted functions replace them if the model has to be changed to a Boolean one.
    TurnIntoSymbols,
}

/// Changes a model so that a Boolean format can express its variables and their names.
pub(crate) fn prepare(
    model: &LogicalModel,
    options: &ConversionOptions,
    unknown_functions: UnknownFunctions,
    is_valid_name: fn(&str) -> bool,
    log: &mut Log,
) -> Result<LogicalModel, ConversionError> {
    log.check_structure(model)?;
    let mut multi_valued = model
        .variables()
        .iter()
        .filter(|it| it.max_level() > Level::ONE)
        .peekable();
    let mut is_boolean = multi_valued.peek().is_none();
    for variable in multi_valued {
        let maximum = variable.max_level();
        let message = format!("the variable has levels up to {maximum}, but the format is Boolean");
        if options.dynamics() == Dynamics::Preserve {
            log.error("multi-valued-variable", Some(variable.name()), message);
        } else {
            let message = format!("{message}; one Boolean variable for each level replaces it");
            log.report("boolean-encoding", Some(variable.name()), message);
        }
    }
    let is_multi_valued = |it: &&FunctionSymbol| !it.is_boolean();
    for function in model.functions().iter().filter(is_multi_valued) {
        is_boolean = false;
        let name = function.name();
        let message = format!(
            "the uninterpreted function `{name}` has more than two levels; Boolean functions with \
             one argument for each level replace it"
        );
        log.report("boolean-encoding", None, message);
    }
    let mut model = model.clone();
    if !is_boolean && unknown_functions == UnknownFunctions::Forbid {
        // The encoding would replace them.
        require_functions(&mut model, log);
    } else if !is_boolean {
        for variable in &model.variables {
            if variable.update_function().is_none() {
                let message = "a new uninterpreted function replaces the missing update function";
                log.report("function-added", Some(variable.name()), message);
            }
        }
    }
    log.check()?;
    let mut result = if is_boolean {
        model
    } else {
        // These are the descriptions of the variables that are replaced.
        let encoded = model.boolean_encoding();
        log.dropped_details(&find_replaced(&model, &encoded), 0);
        encoded
    };
    rename_variables(&mut result, options.renaming(), is_valid_name, log);
    log.check()?;
    if unknown_functions == UnknownFunctions::Forbid {
        require_functions(&mut result, log);
    }
    Ok(result)
}

/// The variables, regulations and functions that are not in the encoded model.
fn find_replaced(model: &LogicalModel, encoded: &LogicalModel) -> LogicalModel {
    let variables: HashSet<_> = encoded.variables.iter().map(Variable::name).collect();
    let functions: HashSet<_> = encoded.functions.iter().map(FunctionSymbol::name).collect();
    let is_kept = |it: &&Regulation| {
        [it.source(), it.target()]
            .iter()
            .all(|it| variables.contains(it))
    };
    let mut result = LogicalModel::new();
    result.variables = model
        .variables
        .iter()
        .filter(|it| !variables.contains(it.name()))
        .cloned()
        .collect();
    result.regulations = model
        .regulations
        .iter()
        .filter(|it| !is_kept(it))
        .cloned()
        .collect();
    result.functions = model
        .functions
        .iter()
        .filter(|it| !functions.contains(it.name()))
        .cloned()
        .collect();
    result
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
pub(crate) struct Syntax<'a> {
    pub(crate) not: &'static str,
    pub(crate) and: &'static str,
    pub(crate) or: &'static str,
    pub(crate) constant: fn(bool) -> Expression,
    /// The name that is written for an uninterpreted function, or `None` when the format has no
    /// such functions.
    pub(crate) function_name: &'a dyn Fn(&FunctionName) -> Option<String>,
}

/// Writes the comparison of a variable with a level.
pub(crate) type WriteComparison<'a> =
    &'a dyn Fn(&VariableName, ComparisonOperator, Level) -> Expression;

/// The format has no uninterpreted functions.
pub(crate) struct UninterpretedFunction(FunctionName);

impl UninterpretedFunction {
    pub(crate) fn new(name: &FunctionName) -> Self {
        Self(name.clone())
    }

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
        let write_comparison = |variable: &VariableName, operator: ComparisonOperator, level| {
            let holds = |value| operator.holds(value, level);
            let variable = Expression::identifier(variable.as_str(), no_span());
            match (holds(Level::ZERO), holds(Level::ONE)) {
                (false, true) => variable,
                (true, false) => Expression::prefix(self.not, variable),
                (always, _) => (self.constant)(always),
            }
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
                expression,
                operator,
                level,
            } => self.compare(expression, *operator, *level, write_comparison),
            Condition::And(parts) => self.write_nary(self.and, parts, true, write_comparison),
            Condition::Or(parts) => self.write_nary(self.or, parts, false, write_comparison),
            Condition::Not(inner) => {
                let inner = self.write_condition(inner, write_comparison)?;
                Ok(self.negate(inner))
            }
        }
    }

    /// Writes a comparison. Functions and conditions have only the levels 0 and 1.
    fn compare(
        &self,
        expression: &LevelExpression,
        operator: ComparisonOperator,
        level: Level,
        write_comparison: WriteComparison<'_>,
    ) -> Result<Expression, UninterpretedFunction> {
        if let LevelExpression::Variable(name) = expression {
            return Ok(write_comparison(name, operator, level));
        }
        let holds = |value| operator.holds(value, level);
        match (holds(Level::ZERO), holds(Level::ONE)) {
            (false, true) => self.write_level(expression, write_comparison),
            (true, false) => {
                let expression = self.write_level(expression, write_comparison)?;
                Ok(self.negate(expression))
            }
            (always, _) => Ok((self.constant)(always)),
        }
    }

    /// Writes an expression that has only the levels 0 and 1.
    fn write_level(
        &self,
        expression: &LevelExpression,
        write_comparison: WriteComparison<'_>,
    ) -> Result<Expression, UninterpretedFunction> {
        match expression {
            LevelExpression::Variable(name) => Ok(write_comparison(
                name,
                ComparisonOperator::GreaterOrEqual,
                Level::ONE,
            )),
            LevelExpression::Call {
                function,
                arguments,
            } => self.write_call(function, arguments, write_comparison),
            LevelExpression::Condition(condition) => {
                self.write_condition(condition, write_comparison)
            }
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
        let mut written = Vec::with_capacity(parts.len());
        for part in parts {
            written.push(self.write_condition(part, write_comparison)?);
        }
        Ok(Expression::nary(operator, written).unwrap_or_else(|| (self.constant)(empty)))
    }

    fn write_call(
        &self,
        function: &FunctionName,
        arguments: &[LevelExpression],
        write_comparison: WriteComparison<'_>,
    ) -> Result<Expression, UninterpretedFunction> {
        let Some(name) = (self.function_name)(function) else {
            return Err(UninterpretedFunction::new(function));
        };
        if arguments.is_empty() {
            return Ok(Expression::identifier(name, no_span()));
        }
        let mut written = Vec::with_capacity(arguments.len());
        for argument in arguments {
            written.push(self.write_level(argument, write_comparison)?);
        }
        Ok(Expression::call(name, written, no_span()))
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
        self.spend(left.size())?;
        self.spend(right.size())?;
        Ok(Condition::xor(left, right))
    }

    /// The condition that both operands hold, or none of them.
    pub(crate) fn equivalence(
        &mut self,
        left: Condition,
        right: Condition,
    ) -> Result<Condition, TooLarge> {
        self.spend(left.size())?;
        self.spend(right.size())?;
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
