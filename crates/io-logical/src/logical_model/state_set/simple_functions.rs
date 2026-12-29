//! Simple functions that can be used in place of uninterpreted ones, to show that some choice of them
//! has the necessary properties.

use super::{Bits, Interrupted, StateSet, StateSetManager};
use crate::{ComparisonOperator, FunctionName, Level, LevelExpression, UpdateFunction};
use std::collections::HashMap;

/// The level that a simple function has when one of its parts is true. It is not a fixed level, but
/// represented by bits, like the level of a variable.
type ChosenLevels = HashMap<Part, Bits>;

/// A part of a simple function.
#[derive(Clone, PartialEq, Eq, Hash)]
struct Part {
    function: FunctionName,
    /// The position of the argument, the level that it is compared with, and whether it has to be lower.
    /// `None` for the part that is always true.
    argument: Option<(usize, Level, bool)>,
}

impl StateSetManager<'_> {
    /// Replaces all uninterpreted functions that the update function uses by simple ones. They must be
    /// declared, and their calls must agree with the declarations.
    ///
    /// A simple function has *parts*: each says that an argument has at least some level, or that it
    /// does not, and one more part is always true. A level is chosen for each part, and the result of
    /// the function is the highest level of the parts that are true. For Boolean functions, this
    /// includes the constants, and the "or" of any arguments, each possibly negated.
    ///
    /// All choices are considered at the same time: afterwards, each set describes pairs of a state
    /// and a choice of these functions.
    pub(crate) fn use_simple_functions(
        &mut self,
        function: &UpdateFunction,
    ) -> Result<(), Interrupted> {
        let mut chosen_levels = ChosenLevels::new();
        for term in function.terms() {
            let mut calls = Vec::new();
            term.condition().visit(&mut |it| {
                if let LevelExpression::Call {
                    function,
                    arguments,
                } = it
                {
                    calls.push((it, function, arguments));
                }
            });
            // A call is visited before the calls in its arguments, which have to be replaced first.
            for (call, function, arguments) in calls.into_iter().rev() {
                if !self.replaced.contains_key(call) {
                    let results = self.simple_results(function, arguments, &mut chosen_levels)?;
                    self.replaced.insert(call.clone(), results);
                }
            }
        }
        Ok(())
    }

    /// The states and choices in which the result of the call is at least `1, 2, ...`.
    fn simple_results(
        &mut self,
        function: &FunctionName,
        arguments: &[LevelExpression],
        chosen_levels: &mut ChosenLevels,
    ) -> Result<Vec<StateSet>, Interrupted> {
        let symbol = self.declarations.function(function);
        let symbol = symbol.expect("the function is declared");
        let mut choose = |manager: &mut Self, argument| {
            let function = function.clone();
            let part = Part { function, argument };
            if let Some(bits) = chosen_levels.get(&part) {
                return Ok(*bits);
            }
            let bits = manager.new_bits(symbol.max_level())?;
            chosen_levels.insert(part, bits);
            Ok::<Bits, Interrupted>(bits)
        };
        let mut parts = Vec::new();
        let levels = symbol.argument_levels();
        for (index, (argument, maximum)) in arguments.iter().zip(levels).enumerate() {
            for level in maximum.up_from_one() {
                let holds = self.compare(argument, ComparisonOperator::GreaterOrEqual, level)?;
                for (is_lower, holds) in [(false, holds.clone()), (true, holds.complement())] {
                    let chosen = choose(self, Some((index, level, is_lower)))?;
                    parts.push((chosen, holds));
                }
            }
        }
        parts.push((choose(self, None)?, StateSet::full()));

        let mut results = Vec::new();
        for level in symbol.max_level().up_from_one() {
            let has_level = parts
                .iter()
                .map(|(chosen, holds)| self.intersection(&chosen.at_least(level), holds));
            let has_level = has_level.collect::<Result<Vec<_>, _>>()?;
            let combined = self.combine(has_level, Self::union)?;
            results.push(combined.expect("there is at least one part"));
        }
        Ok(results)
    }
}
