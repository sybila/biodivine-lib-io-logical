use crate::{FunctionName, Level, LevelExpression, VariableName};
use std::fmt::{self, Display};
use std::ops::Not;

/// How the value of a [`LevelExpression`] is compared with a fixed level.
///
/// ```
/// use biodivine_lib_io_logical::{ComparisonOperator, Level};
///
/// assert!(ComparisonOperator::Less.holds(Level::ZERO, Level::ONE));
/// assert_eq!(ComparisonOperator::GreaterOrEqual.to_string(), ">=");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ComparisonOperator {
    /// The level is lower than the fixed one.
    Less,
    /// The level is not higher than the fixed one.
    LessOrEqual,
    /// The levels are the same.
    Equal,
    /// The level is not lower than the fixed one.
    GreaterOrEqual,
    /// The level is higher than the fixed one.
    Greater,
}

impl ComparisonOperator {
    /// The result of the comparison `left operator right`.
    pub fn holds(self, left: impl Into<Level>, right: impl Into<Level>) -> bool {
        let (left, right) = (left.into(), right.into());
        match self {
            ComparisonOperator::Less => left < right,
            ComparisonOperator::LessOrEqual => left <= right,
            ComparisonOperator::Equal => left == right,
            ComparisonOperator::GreaterOrEqual => left >= right,
            ComparisonOperator::Greater => left > right,
        }
    }

    /// The levels for which the comparison with `level` holds: the ones that are at least the first
    /// result, but not at least the second one.
    pub(crate) fn range(self, level: Level) -> (Level, Option<Level>) {
        let next = Level::new(level.value().saturating_add(1));
        match self {
            ComparisonOperator::Less => (Level::ZERO, Some(level)),
            ComparisonOperator::LessOrEqual => (Level::ZERO, Some(next)),
            ComparisonOperator::Equal => (level, Some(next)),
            ComparisonOperator::GreaterOrEqual => (level, None),
            ComparisonOperator::Greater => (next, None),
        }
    }
}

impl Display for ComparisonOperator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ComparisonOperator::Less => "<",
            ComparisonOperator::LessOrEqual => "<=",
            ComparisonOperator::Equal => "=",
            ComparisonOperator::GreaterOrEqual => ">=",
            ComparisonOperator::Greater => ">",
        })
    }
}

/// A condition on the levels of variables, which is either true or false in each state.
///
/// The macro [`condition!`](crate::condition!) creates short conditions. In other code, conditions
/// are created with [`Condition::comparison`], [`Condition::and`], [`Condition::or`] and the
/// operator `!`. These keep the condition simple: nested "and" and "or" are merged, constants are
/// evaluated, and a double negation is removed.
///
/// There are no variants for other operators, so code that reads a condition only has to handle a
/// few cases. [`Condition::implies`], [`Condition::iff`] and [`Condition::xor`] create them from
/// "and", "or" and "not".
///
/// All methods of this type are recursive, so code that nests conditions in a loop must take care
/// of the depth. Conditions that are created from files are never too deep, because the parsers
/// limit the depth of expressions.
///
/// Only the comparisons use levels: each compares a [`LevelExpression`], which is usually a variable,
/// with a fixed level.
///
/// ```
/// use biodivine_lib_io_logical::{Condition, condition};
///
/// let Condition::And(parts) = condition!("a" & !"b") else {
///     panic!("the condition has two parts");
/// };
/// assert_eq!(parts[0], condition!("a" >= 1));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Condition {
    /// Always true.
    True,
    /// Always false.
    False,
    /// A comparison of a level with a fixed one.
    Comparison {
        /// The variable or function whose level is compared.
        expression: LevelExpression,
        /// The kind of the comparison.
        operator: ComparisonOperator,
        /// The fixed level.
        level: Level,
    },
    /// True when all parts are true.
    And(Vec<Condition>),
    /// True when at least one part is true.
    Or(Vec<Condition>),
    /// True when the inner condition is false.
    Not(Box<Condition>),
}

impl Condition {
    /// Compares the level of a variable, or the value of another expression, with a fixed level.
    ///
    /// When the expression is a [`LevelExpression::Condition`], the result is this condition, its
    /// negation, or a constant.
    pub fn comparison(
        expression: impl Into<LevelExpression>,
        operator: ComparisonOperator,
        level: impl Into<Level>,
    ) -> Self {
        let level = level.into();
        match expression.into() {
            LevelExpression::Condition(condition) => {
                let results = [Level::ZERO, Level::ONE].map(|it| operator.holds(it, level));
                match results {
                    [false, false] => Condition::False,
                    [false, true] => *condition,
                    [true, false] => !*condition,
                    [true, true] => Condition::True,
                }
            }
            expression => Condition::Comparison {
                expression,
                operator,
                level,
            },
        }
    }

    /// Calls `visit` for all level expressions in this condition, including the arguments of
    /// functions.
    pub(crate) fn visit<'a>(&'a self, visit: &mut dyn FnMut(&'a LevelExpression)) {
        if let Condition::Comparison { expression, .. } = self {
            expression.visit(visit);
        }
        for child in self.children() {
            child.visit(visit);
        }
    }

    /// The same condition without comparisons of other conditions, such as `(x > 0) = 1`. Then, only
    /// variables and calls of uninterpreted functions are compared.
    pub(crate) fn simplify_levels(&self) -> Condition {
        self.map_comparisons(&|expression, operator, level| match expression {
            LevelExpression::Condition(condition) => {
                Condition::comparison(condition.simplify_levels(), operator, level)
            }
            other => Condition::comparison(other.clone(), operator, level),
        })
    }

    /// The name of an uninterpreted function that is used in the condition.
    pub(crate) fn find_call(&self) -> Option<&FunctionName> {
        let mut result = None;
        self.visit(&mut |expression| {
            if let LevelExpression::Call { function, .. } = expression {
                result.get_or_insert(function);
            }
        });
        result
    }

    /// The condition that `variable` has at least the given level.
    pub(crate) fn at_least(variable: &VariableName, level: Level) -> Self {
        Self::comparison(variable.clone(), ComparisonOperator::GreaterOrEqual, level)
    }

    /// True when all given conditions are true, which includes the case when there are none.
    ///
    /// The parts of a nested [`Condition::And`] are added directly. [`Condition::True`] is left
    /// out, and [`Condition::False`] is the whole result when it is one of the conditions.
    pub fn and(conditions: impl IntoIterator<Item = Condition>) -> Self {
        let mut parts = Vec::new();
        for condition in conditions {
            match condition {
                Condition::True => {}
                Condition::False => return Condition::False,
                Condition::And(inner) => parts.extend(inner),
                other => parts.push(other),
            }
        }
        match parts.len() {
            0 => Condition::True,
            1 => parts.remove(0),
            _ => Condition::And(parts),
        }
    }

    /// True when at least one of the given conditions is true. Without any, the result is
    /// [`Condition::False`].
    ///
    /// The parts of a nested [`Condition::Or`] are added directly. [`Condition::False`] is left
    /// out, and [`Condition::True`] is the whole result when it is one of the conditions.
    pub fn or(conditions: impl IntoIterator<Item = Condition>) -> Self {
        let mut parts = Vec::new();
        for condition in conditions {
            match condition {
                Condition::False => {}
                Condition::True => return Condition::True,
                Condition::Or(inner) => parts.extend(inner),
                other => parts.push(other),
            }
        }
        match parts.len() {
            0 => Condition::False,
            1 => parts.remove(0),
            _ => Condition::Or(parts),
        }
    }

    /// True when `conclusion` is true, or `premise` is false. The result is `!premise | conclusion`.
    ///
    /// ```
    /// use biodivine_lib_io_logical::{Condition, condition};
    ///
    /// let implication = Condition::implies(condition!("a"), condition!("b"));
    /// assert_eq!(implication, condition!(!"a" | "b"));
    /// ```
    pub fn implies(premise: Condition, conclusion: Condition) -> Self {
        Self::or([!premise, conclusion])
    }

    /// True when both conditions are true, or both are false ("if and only if"). The result is
    /// `(first & second) | (!first & !second)`.
    ///
    /// The result has two copies of both conditions, so its size doubles with each level when these
    /// operations are nested. Avoid it for long chains.
    ///
    /// ```
    /// use biodivine_lib_io_logical::{Condition, condition};
    ///
    /// let equivalence = Condition::iff(condition!("a"), condition!("b"));
    /// assert_eq!(equivalence, condition!(("a" & "b") | (!"a" & !"b")));
    /// ```
    pub fn iff(first: Condition, second: Condition) -> Self {
        let both = Self::and([first.clone(), second.clone()]);
        Self::or([both, Self::and([!first, !second])])
    }

    /// True when exactly one of the conditions is true ("exclusive or"). The result is
    /// `(first & !second) | (!first & second)`.
    ///
    /// The result has two copies of both conditions, so its size doubles with each level when these
    /// operations are nested. Avoid it for long chains.
    ///
    /// ```
    /// use biodivine_lib_io_logical::{Condition, condition};
    ///
    /// let exclusive = Condition::xor(condition!("a"), condition!("b"));
    /// assert_eq!(exclusive, condition!(("a" & !"b") | (!"a" & "b")));
    /// ```
    pub fn xor(first: Condition, second: Condition) -> Self {
        let only_first = Self::and([first.clone(), !second.clone()]);
        Self::or([only_first, Self::and([!first, second])])
    }

    /// The conditions that this one directly consists of: the parts of "and", "or" and "not". A
    /// comparison has none, even if it uses a function with conditions as arguments.
    pub fn children(&self) -> &[Condition] {
        match self {
            Condition::True | Condition::False | Condition::Comparison { .. } => &[],
            Condition::And(parts) | Condition::Or(parts) => parts,
            Condition::Not(inner) => std::slice::from_ref(inner),
        }
    }

    /// The number of conditions and level expressions in this one, including itself.
    pub(crate) fn size(&self) -> usize {
        let own = match self {
            Condition::Comparison { expression, .. } => expression.size(),
            _ => 0,
        };
        1 + own + self.children().iter().map(Condition::size).sum::<usize>()
    }

    /// Finds the variables that are used, in the order of the condition. They can repeat.
    pub(crate) fn find_variables<'a>(&'a self, variables: &mut Vec<&'a VariableName>) {
        self.visit(&mut |expression| {
            if let LevelExpression::Variable(name) = expression {
                variables.push(name);
            }
        });
    }

    /// Replaces every comparison with the result of `replace`.
    pub(crate) fn map_comparisons(
        &self,
        replace: &impl Fn(&LevelExpression, ComparisonOperator, Level) -> Condition,
    ) -> Condition {
        let map_all = |parts: &[Condition]| -> Vec<Condition> {
            let mapped = parts.iter().map(|part| part.map_comparisons(replace));
            mapped.collect()
        };
        match self {
            Condition::True => Condition::True,
            Condition::False => Condition::False,
            Condition::Comparison {
                expression,
                operator,
                level,
            } => replace(expression, *operator, *level),
            Condition::And(parts) => Condition::and(map_all(parts)),
            Condition::Or(parts) => Condition::or(map_all(parts)),
            Condition::Not(inner) => !inner.map_comparisons(replace),
        }
    }

    /// Changes the names of all variables and uninterpreted functions.
    pub(crate) fn rename(
        &self,
        rename_variable: &impl Fn(&VariableName) -> VariableName,
        rename_function: &impl Fn(&FunctionName) -> FunctionName,
    ) -> Condition {
        self.map_comparisons(&|expression, operator, level| {
            let expression = expression.rename(rename_variable, rename_function);
            Condition::comparison(expression, operator, level)
        })
    }
}

impl Not for Condition {
    type Output = Condition;

    /// Negates the condition. The result for a constant is the other constant, and a double
    /// negation is removed.
    fn not(self) -> Condition {
        match self {
            Condition::True => Condition::False,
            Condition::False => Condition::True,
            Condition::Not(inner) => *inner,
            other => Condition::Not(Box::new(other)),
        }
    }
}
