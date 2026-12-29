//! Simple functions that can be used in place of uninterpreted ones, to show that some choice of them
//! has the necessary properties.

use super::{Bits, Interrupted, StateSet, StateSetManager};
use crate::{ComparisonOperator, FunctionName, Level, LevelExpression};
use std::collections::HashMap;

/// Describes many simple functions at the same time.
///
/// A simple function has *parts*: each says that an argument has at least some level, or that it does
/// not, and one more part is always true. A level is chosen for each part, and the result of the
/// function is the highest level of the parts that are true. For Boolean functions, this includes the
/// constants, and the "or" of any arguments, each possibly negated.
///
/// The chosen levels are represented by bits, like the levels of variables. The sets of states
/// therefore also depend on the choice of the functions.
#[derive(Default)]
pub(super) struct SimpleFunctions {
    chosen_levels: HashMap<Part, Bits>,
    /// For each call, the states in which the result is at least `1, 2, ...`.
    results: HashMap<LevelExpression, Vec<StateSet>>,
}

#[derive(PartialEq, Eq, Hash)]
struct Part {
    function: FunctionName,
    /// The position of the argument, the level that it is compared with, and whether it has to be lower.
    /// `None` for the part that is always true.
    argument: Option<(usize, Level, bool)>,
}

impl StateSetManager<'_> {
    /// The states and simple functions for which the comparison of the result holds.
    pub(super) fn compare_simple(
        &mut self,
        function: &FunctionName,
        arguments: &[LevelExpression],
        operator: ComparisonOperator,
        level: Level,
    ) -> Result<StateSet, Interrupted> {
        let results = self.simple_results(function, arguments)?;
        let at_least = |level: Level| {
            if level == Level::ZERO {
                return StateSet::full();
            }
            let index = super::to_usize(level) - 1;
            results.get(index).cloned().unwrap_or_else(StateSet::empty)
        };
        let next = Level::new(level.value().saturating_add(1));
        match operator {
            ComparisonOperator::GreaterOrEqual => Ok(at_least(level)),
            ComparisonOperator::Greater => Ok(at_least(next)),
            ComparisonOperator::Less => Ok(at_least(level).complement()),
            ComparisonOperator::LessOrEqual => Ok(at_least(next).complement()),
            ComparisonOperator::Equal => self.difference(&at_least(level), &at_least(next)),
        }
    }

    fn simple_results(
        &mut self,
        function: &FunctionName,
        arguments: &[LevelExpression],
    ) -> Result<Vec<StateSet>, Interrupted> {
        let call = LevelExpression::call(function.clone(), arguments.iter().cloned());
        let functions = self.simple_functions.get_or_insert_default();
        if let Some(results) = functions.results.get(&call) {
            return Ok(results.clone());
        }
        let symbol = self.levels.function(function);
        let symbol = symbol.expect("the function is declared");
        let mut parts = Vec::new();
        let levels = symbol.argument_levels();
        for (index, (argument, maximum)) in arguments.iter().zip(levels).enumerate() {
            for level in maximum.up_from_one() {
                let holds = self.compare(argument, ComparisonOperator::GreaterOrEqual, level)?;
                for (is_lower, holds) in [(false, holds.clone()), (true, holds.complement())] {
                    let argument = Some((index, level, is_lower));
                    let chosen = self.chosen_level(function, argument, symbol.max_level())?;
                    parts.push((chosen, holds));
                }
            }
        }
        let chosen = self.chosen_level(function, None, symbol.max_level())?;
        parts.push((chosen, StateSet::full()));

        let mut results = Vec::new();
        for level in symbol.max_level().up_from_one() {
            let has_level = parts.iter().map(|(chosen, holds)| {
                let is_chosen = StateSet(chosen.at_least(level));
                self.intersection(&is_chosen, holds)
            });
            let has_level = has_level.collect::<Result<Vec<_>, _>>()?;
            let combined = self.combine(has_level, Self::union)?;
            results.push(combined.expect("there is at least one part"));
        }
        let functions = self.simple_functions.get_or_insert_default();
        functions.results.insert(call, results.clone());
        Ok(results)
    }

    fn chosen_level(
        &mut self,
        function: &FunctionName,
        argument: Option<(usize, Level, bool)>,
        max_level: Level,
    ) -> Result<Bits, Interrupted> {
        let part = Part {
            function: function.clone(),
            argument,
        };
        let functions = self.simple_functions.get_or_insert_default();
        if let Some(bits) = functions.chosen_levels.get(&part) {
            return Ok(*bits);
        }
        let bits = self.new_bits(max_level)?;
        let functions = self.simple_functions.get_or_insert_default();
        functions.chosen_levels.insert(part, bits);
        Ok(bits)
    }
}
