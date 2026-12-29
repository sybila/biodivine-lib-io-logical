//! Small random models for the tests that compare a model with a changed version of it.

use super::{call, function_name, model};
use crate::ComparisonOperator::{Equal, Greater, GreaterOrEqual, Less, LessOrEqual};
use crate::{Condition, Level, LevelExpression, LogicalModel, UpdateFunction};

/// A simple generator of random numbers, so that the tests always do the same.
pub(crate) struct Random(u64);

impl Random {
    pub(crate) fn new(seed: u64) -> Self {
        Self(seed * 2 + 1)
    }

    fn below(&mut self, limit: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        u32::try_from((self.0 >> 20) % u64::from(limit)).expect("lower than the limit")
    }

    fn condition(&mut self, names: &[&str], depth: u32) -> Condition {
        let parts = |random: &mut Self| {
            let count = 2 + random.below(2);
            (0..count)
                .map(|_| random.condition(names, depth - 1))
                .collect::<Vec<_>>()
        };
        match if depth == 0 { 0 } else { self.below(10) } {
            0..=3 => {
                let name = names[usize::try_from(self.below(3)).expect("small")];
                let operators = [Less, LessOrEqual, Equal, GreaterOrEqual, Greater];
                let operator = operators[usize::try_from(self.below(5)).expect("small")];
                Condition::comparison(super::name(name), operator, Level::new(self.below(4)))
            }
            4 => {
                // The first argument has three levels when it is the result of the same function.
                let mut create = || {
                    let argument = LevelExpression::from(self.condition(names, 0));
                    let second = LevelExpression::from(self.condition(names, depth - 1));
                    LevelExpression::call(function_name("m"), [argument, second])
                };
                let [inner, outer] = [create(), create()];
                let second =
                    LevelExpression::from(!Condition::comparison(outer, Equal, Level::ONE));
                let call = LevelExpression::call(function_name("m"), [inner, second]);
                let operators = [Less, LessOrEqual, Equal, GreaterOrEqual, Greater];
                let operator = operators[usize::try_from(self.below(5)).expect("small")];
                Condition::comparison(call, operator, Level::new(self.below(4)))
            }
            5 | 6 => Condition::And(parts(self)),
            7 => Condition::Or(parts(self)),
            8 => Condition::Not(Box::new(self.condition(names, depth - 1))),
            _ => {
                let arguments = parts(self);
                call(&format!("f{}", arguments.len()), &arguments)
            }
        }
    }

    pub(crate) fn choose<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        let count = u32::try_from(items.len()).expect("small");
        &items[usize::try_from(self.below(count)).expect("small")]
    }

    /// A condition on the Boolean variables `a` and `b` and the variable `x` with three levels. It can
    /// use the Boolean functions `f1` and `f2`, which have one and two arguments.
    pub(crate) fn partial_condition(&mut self, depth: u32) -> Condition {
        let part = |random: &mut Self| random.partial_condition(depth - 1);
        match if depth == 0 { 0 } else { self.below(8) } {
            0 | 1 => match self.below(4) {
                0 => super::at_least("a", 1),
                1 => super::at_least("b", 1),
                level => super::at_least("x", level - 1),
            },
            2 => call("f1", &[part(self)]),
            3 => call("f2", &[part(self), part(self)]),
            4 | 5 => Condition::and([part(self), part(self)]),
            6 => Condition::or([part(self), part(self)]),
            _ => !part(self),
        }
    }

    fn function(&mut self, names: &[&str], max_level: u32) -> Option<UpdateFunction> {
        let count = self.below(5);
        let terms: Vec<_> = (0..count)
            .map(|_| (self.below(max_level + 1), self.condition(names, 2)))
            .collect();
        let default = self.below(max_level + 1);
        (self.below(8) > 0).then(|| super::function(&terms, default))
    }

    /// A model with three variables that have at most four levels.
    pub(crate) fn model(&mut self) -> LogicalModel {
        let names = ["x", "y", "z"];
        let variables = names.map(|name| {
            let max_level = self.below(4);
            (name, max_level, self.function(&names, max_level))
        });
        let mut result = model(&variables);
        result.turn_unknown_constants_into_inputs();
        result
    }
}
