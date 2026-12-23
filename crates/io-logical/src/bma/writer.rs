//! Writes conditions as arithmetic functions of the format.

use super::without_covered;
use crate::conversion::boolean::{Expansion, TooLarge};
use crate::conversion::regulations::merge_signs;
use crate::{ComparisonOperator, Condition, Level, Sign, UpdateFunction, Variable, VariableName};
use biodivine_lib_io_bma::update_function::{AggregateFn, ArithOp, BmaUpdateFunction};
use std::collections::{BTreeSet, HashMap};

/// Writes the update function of one variable after another.
pub(super) struct Writer<'a> {
    /// The id and the maximum level of each variable.
    pub(super) variables: HashMap<&'a VariableName, (u32, Level)>,
    pub(super) expansion: Expansion,
}

/// The effect of the variables that a function uses.
pub(super) type Signs = HashMap<VariableName, Sign>;

impl Writer<'_> {
    /// Writes the update function of `target`. It must not use uninterpreted functions.
    pub(super) fn write(
        &mut self,
        function: &UpdateFunction,
        target: &Variable,
    ) -> Result<(BmaUpdateFunction, Signs), TooLarge> {
        let mut signs = Signs::new();
        let maximum = target.max_level();
        if *function == target.identity() && maximum > Level::ZERO {
            signs.insert(target.name().clone(), Sign::Positive);
            let (id, _) = self.variables[target.name()];
            return Ok((BmaUpdateFunction::mk_variable(id), signs));
        }
        let function = function.map_conditions(|condition| {
            let condition = condition.simplify_levels();
            condition.map_comparisons(&|expression, operator, level| {
                self.simplify(expression.expect_variable(), operator, level)
            })
        });
        let conditions = function.terms().iter().map(|it| it.condition());
        let size: usize = conditions.map(Condition::size).sum();
        let mut levels: BTreeSet<Level> = function.terms().iter().map(|it| it.level()).collect();
        levels.insert(function.default_level());
        levels.remove(&Level::ZERO);
        let repeated = levels.len().saturating_sub(1);
        self.expansion.spend(size.saturating_mul(repeated))?;

        // The function is the highest level whose condition holds.
        let mut parts = Vec::new();
        let mut higher = Condition::False;
        for level in levels.into_iter().rev() {
            let condition = function.selects_at_least(level);
            let part = without_covered(condition.clone(), &higher);
            higher = condition;
            if part != Condition::False {
                find_signs(&part, Sign::Positive, &mut signs);
                parts.push(times(self.write_condition(&part, maximum), level));
            }
        }
        Ok((aggregate(AggregateFn::Max, parts, 0), signs))
    }

    /// Writes the comparison with "at least" only.
    fn simplify(
        &self,
        variable: &VariableName,
        operator: ComparisonOperator,
        level: Level,
    ) -> Condition {
        let (_, maximum) = self.variables[variable];
        let at_least = |level: Level| {
            if level == Level::ZERO {
                Condition::True
            } else if level > maximum {
                Condition::False
            } else {
                Condition::at_least(variable, level)
            }
        };
        let next = Level::new(level.value().saturating_add(1));
        match operator {
            ComparisonOperator::Less => !at_least(level),
            ComparisonOperator::LessOrEqual => !at_least(next),
            ComparisonOperator::Equal => Condition::and([at_least(level), !at_least(next)]),
            ComparisonOperator::GreaterOrEqual => at_least(level),
            ComparisonOperator::Greater => at_least(next),
        }
    }

    /// Creates a function that is 1 when the condition holds, and 0 otherwise.
    fn write_condition(&self, condition: &Condition, target: Level) -> BmaUpdateFunction {
        match condition {
            Condition::True => constant(1),
            Condition::False => constant(0),
            Condition::Comparison {
                expression, level, ..
            } => self.write_at_least(expression.expect_variable(), *level, target),
            Condition::And(parts) => aggregate(AggregateFn::Min, self.write_all(parts, target), 1),
            Condition::Or(parts) => aggregate(AggregateFn::Max, self.write_all(parts, target), 0),
            Condition::Not(inner) => minus(&constant(1), &self.write_condition(inner, target)),
        }
    }

    fn write_all(&self, conditions: &[Condition], target: Level) -> Vec<BmaUpdateFunction> {
        let mut result = Vec::with_capacity(conditions.len());
        for condition in conditions {
            result.push(self.write_condition(condition, target));
        }
        result
    }

    /// The format scales the levels of `variable` to the range of `target`. The scaled level is
    /// multiplied by the maximum level of `variable`, so that the result is an integer.
    fn write_at_least(
        &self,
        variable: &VariableName,
        level: Level,
        target: Level,
    ) -> BmaUpdateFunction {
        let (id, maximum) = self.variables[variable];
        let mut value = BmaUpdateFunction::mk_variable(id);
        // The value for each level of the variable is a multiple of this.
        let mut unit = Level::ONE;
        if maximum != target {
            value = times(value, maximum);
            unit = target;
        }
        if level > Level::ONE {
            let below = (level.value() - 1) * unit.value();
            value = minus(&value, &constant(below));
            value = aggregate(AggregateFn::Max, vec![value, constant(0)], 0);
        }
        // Without a higher level or a larger unit, the value is at most 1.
        if level < maximum || unit > Level::ONE {
            value = aggregate(AggregateFn::Min, vec![value, constant(1)], 0);
        }
        value
    }
}

fn constant(value: u32) -> BmaUpdateFunction {
    let value = i32::try_from(value).expect("products of two levels are small");
    BmaUpdateFunction::mk_constant(value)
}

fn minus(left: &BmaUpdateFunction, right: &BmaUpdateFunction) -> BmaUpdateFunction {
    BmaUpdateFunction::mk_arithmetic(ArithOp::Minus, left, right)
}

fn times(value: BmaUpdateFunction, factor: Level) -> BmaUpdateFunction {
    if factor == Level::ONE {
        return value;
    }
    let factor = constant(factor.value());
    BmaUpdateFunction::mk_arithmetic(ArithOp::Mult, &factor, &value)
}

/// The result is `empty` when there are no arguments.
fn aggregate(
    function: AggregateFn,
    mut arguments: Vec<BmaUpdateFunction>,
    empty: u32,
) -> BmaUpdateFunction {
    match arguments.len() {
        0 => constant(empty),
        1 => arguments.remove(0),
        _ => BmaUpdateFunction::mk_aggregation(function, &arguments),
    }
}

/// Finds the effects of variables from the comparisons, which all have the form "at least". `sign`
/// is the effect of the whole condition.
fn find_signs(condition: &Condition, sign: Sign, signs: &mut Signs) {
    if let Condition::Comparison { expression, .. } = condition {
        let variable = expression.expect_variable();
        let merged = signs
            .get(variable)
            .map_or(sign, |it| merge_signs(*it, sign));
        signs.insert(variable.clone(), merged);
    }
    let sign = match (condition, sign) {
        (Condition::Not(_), Sign::Positive) => Sign::Negative,
        (Condition::Not(_), _) => Sign::Positive,
        _ => sign,
    };
    for child in condition.children() {
        find_signs(child, sign, signs);
    }
}
