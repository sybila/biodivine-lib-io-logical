use super::names::Names;
use crate::{
    ComparisonOperator, Condition, FunctionName, FunctionSymbol, Level, LevelExpression,
    LogicalModel,
};
use std::collections::HashMap;

/// Rewrites conditions so that they use the Boolean variables and functions.
pub(super) struct Encoder<'a> {
    names: &'a Names<'a>,
    functions: HashMap<&'a FunctionName, &'a FunctionSymbol>,
}

impl<'a> Encoder<'a> {
    pub(super) fn new(model: &'a LogicalModel, names: &'a Names<'a>) -> Self {
        let functions = model.functions().iter().map(|it| (it.name(), it));
        Self {
            names,
            functions: functions.collect(),
        }
    }

    /// The declarations of the functions that replace the given one.
    pub(super) fn encode_symbol(&self, symbol: &FunctionSymbol) -> Vec<FunctionSymbol> {
        if symbol.is_boolean() {
            return vec![symbol.clone()];
        }
        let mut argument_levels = Vec::new();
        for level in symbol.argument_levels() {
            match *level {
                level if level <= Level::ONE => argument_levels.push(level),
                level => argument_levels.extend(level.up_from_one().map(|_| Level::ONE)),
            }
        }
        let create = |name: &FunctionName, max_level| {
            let symbol = FunctionSymbol::new(name.clone(), argument_levels.clone(), max_level);
            symbol.expect("the levels are valid")
        };
        match self.names.functions.get(symbol.name()) {
            Some(names) => names.iter().map(|name| create(name, Level::ONE)).collect(),
            None => {
                // Only the arguments are different.
                let mut result = create(symbol.name(), symbol.max_level());
                *result.annotations_mut() = symbol.annotations().clone();
                vec![result]
            }
        }
    }

    pub(super) fn encode_condition(&self, condition: &Condition) -> Condition {
        condition.map_comparisons(&|expression, operator, level| {
            self.encode_comparison(expression, operator, level)
        })
    }

    fn encode_comparison(
        &self,
        expression: &LevelExpression,
        operator: ComparisonOperator,
        level: Level,
    ) -> Condition {
        let bits: Vec<LevelExpression> = match expression {
            LevelExpression::Variable(name) => match self.names.variables.get(name) {
                Some(names) => names.iter().cloned().map(Into::into).collect(),
                None => return Condition::comparison(expression.clone(), operator, level),
            },
            LevelExpression::Call {
                function,
                arguments,
            } => {
                let arguments = self.encode_arguments(function, arguments);
                match self.names.functions.get(function) {
                    Some(names) => {
                        let call = |name: &FunctionName| {
                            LevelExpression::call(name.clone(), arguments.iter().cloned())
                        };
                        names.iter().map(call).collect()
                    }
                    None => {
                        let call = LevelExpression::call(function.clone(), arguments);
                        return Condition::comparison(call, operator, level);
                    }
                }
            }
            LevelExpression::Condition(condition) => {
                return Condition::comparison(self.encode_condition(condition), operator, level);
            }
        };
        let at_least = |level: u32| all_active(&bits, level);
        let level = level.value();
        let next = level.saturating_add(1);
        match operator {
            ComparisonOperator::GreaterOrEqual => at_least(level),
            ComparisonOperator::Greater => at_least(next),
            ComparisonOperator::Less => !at_least(level),
            ComparisonOperator::LessOrEqual => !at_least(next),
            ComparisonOperator::Equal => Condition::and([at_least(level), !at_least(next)]),
        }
    }

    /// An argument with more than two levels is replaced by one argument for each level above zero.
    /// It says if the level is at least this one, so a function never gets arguments that do not
    /// represent a level.
    fn encode_arguments(
        &self,
        function: &FunctionName,
        arguments: &[LevelExpression],
    ) -> Vec<LevelExpression> {
        let symbol = self.functions.get(function);
        let mut result = Vec::new();
        for (index, argument) in arguments.iter().enumerate() {
            // The declaration can be missing when the model is not valid.
            let max_level = symbol.and_then(|it| it.argument_levels().get(index));
            let max_level = max_level.copied().unwrap_or(Level::ONE).max(Level::ONE);
            for level in max_level.up_from_one() {
                let operator = ComparisonOperator::GreaterOrEqual;
                let condition = self.encode_comparison(argument, operator, level);
                result.push(shortest_form(condition));
            }
        }
        result
    }
}

/// The condition that the level is at least `level`: the variables or functions for this level and
/// all lower ones are active.
fn all_active(bits: &[LevelExpression], level: u32) -> Condition {
    let count = usize::try_from(level).unwrap_or(usize::MAX);
    match bits.get(..count) {
        Some(bits) => {
            let is_active = |bit: &LevelExpression| {
                let operator = ComparisonOperator::GreaterOrEqual;
                Condition::comparison(bit.clone(), operator, Level::ONE)
            };
            Condition::and(bits.iter().map(is_active))
        }
        None => Condition::False,
    }
}

/// The value of the condition. In a Boolean model, `x >= 1` is the same as the level of `x`.
fn shortest_form(condition: Condition) -> LevelExpression {
    match condition {
        Condition::Comparison {
            expression,
            operator: ComparisonOperator::GreaterOrEqual,
            level: Level::ONE,
        } => expression,
        other => other.into(),
    }
}
