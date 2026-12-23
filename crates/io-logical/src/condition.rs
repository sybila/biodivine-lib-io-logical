use crate::{Level, VariableName};
use std::fmt::{self, Display};
use std::ops::Not;

/// How the level of a variable is compared with a fixed level.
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
    pub fn holds(self, left: Level, right: Level) -> bool {
        match self {
            ComparisonOperator::Less => left < right,
            ComparisonOperator::LessOrEqual => left <= right,
            ComparisonOperator::Equal => left == right,
            ComparisonOperator::GreaterOrEqual => left >= right,
            ComparisonOperator::Greater => left > right,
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
/// Conditions are usually created with [`Condition::comparison`], [`Condition::and`],
/// [`Condition::or`] and the operator `!`. These keep the condition simple: nested "and" and "or"
/// are merged, constants are evaluated, and a double negation is removed.
///
/// All methods of this type are recursive, so code that nests conditions in a loop must take care
/// of the depth. Conditions that are created from files are never too deep, because the parsers
/// limit the depth of expressions.
///
/// ```
/// use biodivine_lib_io_logical::{ComparisonOperator, Condition, Level, VariableName};
///
/// let is_active = |name: &str| {
///     let name = VariableName::new(name).expect("not empty");
///     Condition::comparison(name, ComparisonOperator::GreaterOrEqual, Level::ONE)
/// };
/// let condition = Condition::and([is_active("a"), !is_active("b")]);
/// let Condition::And(parts) = condition else {
///     panic!("the condition has two parts");
/// };
/// assert_eq!(parts[0], is_active("a"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Condition {
    /// Always true.
    True,
    /// Always false.
    False,
    /// A comparison of the level of a variable with a fixed level.
    Comparison {
        /// The variable whose level is compared.
        variable: VariableName,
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
    /// The value of an *uninterpreted* function: the model says which arguments it can depend on,
    /// but not how. The function is declared by a [`FunctionSymbol`](crate::FunctionSymbol).
    Call {
        /// The name of the function.
        function: String,
        /// The arguments of the function, as many as its declaration says.
        arguments: Vec<Condition>,
    },
}

impl Condition {
    /// Compares the level of a variable with a fixed level.
    pub fn comparison(variable: VariableName, operator: ComparisonOperator, level: Level) -> Self {
        Condition::Comparison {
            variable,
            operator,
            level,
        }
    }

    /// Adds the name and the number of arguments of each call to the list, including the calls in
    /// arguments of other ones.
    pub(crate) fn find_calls<'a>(&'a self, calls: &mut Vec<(&'a str, usize)>) {
        if let Condition::Call {
            function,
            arguments,
        } = self
        {
            calls.push((function, arguments.len()));
        }
        for child in self.children() {
            child.find_calls(calls);
        }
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

    /// The direct parts of this condition: the parts of "and", "or" and "not", and the arguments
    /// of a call.
    pub fn children(&self) -> &[Condition] {
        match self {
            Condition::True | Condition::False | Condition::Comparison { .. } => &[],
            Condition::And(parts) | Condition::Or(parts) => parts,
            Condition::Not(inner) => std::slice::from_ref(inner),
            Condition::Call { arguments, .. } => arguments,
        }
    }

    /// The number of conditions in this one, including itself.
    pub(crate) fn size(&self) -> usize {
        1 + self.children().iter().map(Condition::size).sum::<usize>()
    }

    /// Finds the variables that are compared, in the order of the condition. They can repeat.
    pub(crate) fn find_variables<'a>(&'a self, variables: &mut Vec<&'a VariableName>) {
        if let Condition::Comparison { variable, .. } = self {
            variables.push(variable);
        }
        for child in self.children() {
            child.find_variables(variables);
        }
    }

    /// Replaces every comparison with the result of `replace`.
    pub(crate) fn map_comparisons(
        &self,
        replace: &impl Fn(&VariableName, ComparisonOperator, Level) -> Condition,
    ) -> Condition {
        let map_all = |parts: &[Condition]| -> Vec<Condition> {
            let mapped = parts.iter().map(|part| part.map_comparisons(replace));
            mapped.collect()
        };
        match self {
            Condition::True => Condition::True,
            Condition::False => Condition::False,
            Condition::Comparison {
                variable,
                operator,
                level,
            } => replace(variable, *operator, *level),
            Condition::And(parts) => Condition::and(map_all(parts)),
            Condition::Or(parts) => Condition::or(map_all(parts)),
            Condition::Not(inner) => !inner.map_comparisons(replace),
            Condition::Call {
                function,
                arguments,
            } => Condition::Call {
                function: function.clone(),
                arguments: map_all(arguments),
            },
        }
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
