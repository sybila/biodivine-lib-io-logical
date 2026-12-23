//! The conditions of update functions: [`PyCondition`] and [`PyComparisonOperator`].

use crate::convert::{name, unwrap_all, wrap_all};
use crate::errors::model_error;
use crate::macros::{class, enumeration};
use biodivine_lib_io_core::Expression;
use biodivine_lib_io_logical::{ComparisonOperator, Condition, Level};
use pyo3::prelude::*;

enumeration! {
    /// How the level of a variable is compared with a fixed level.
    "ComparisonOperator", PyComparisonOperator(ComparisonOperator) {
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
}

class! {
    /// A condition on the levels of variables, which is either true or false in each state.
    ///
    /// The static methods create conditions. They keep them simple: nested "and" and "or" are
    /// merged, constants are evaluated, and a double negation is removed. The depth of a condition
    /// is limited to 500.
    ///
    /// The attribute `kind` says which other attributes have a value.
    frozen "Condition", PyCondition(Condition);
    repr |it| format!("{:?}", it);
    properties {
        /// The kind of the condition: `"true"`, `"false"`, `"comparison"`, `"and"`, `"or"`, `"not"`
        /// or `"call"`.
        kind: &'static str = |it| match it {
            Condition::True => "true",
            Condition::False => "false",
            Condition::Comparison { .. } => "comparison",
            Condition::And(_) => "and",
            Condition::Or(_) => "or",
            Condition::Not(_) => "not",
            Condition::Call { .. } => "call",
        };
        /// The name of the compared variable, or `None` when this is not a comparison.
        variable: Option<&str> = |it| match it {
            Condition::Comparison { variable, .. } => Some(variable.as_str()),
            _ => None,
        };
        /// The operator of a comparison, or `None` when this is not a comparison.
        operator: Option<PyComparisonOperator> = |it| match it {
            Condition::Comparison { operator, .. } => Some((*operator).into()),
            _ => None,
        };
        /// The fixed level of a comparison, or `None` when this is not a comparison.
        level: Option<u32> = |it| match it {
            Condition::Comparison { level, .. } => Some(level.value()),
            _ => None,
        };
        /// The name of the called function, or `None` when this is not a call.
        function: Option<&str> =
            |it| match it { Condition::Call { function, .. } => Some(function), _ => None, };
        /// The direct parts: the parts of "and", "or" and "not", and the arguments of a call.
        children: Vec<PyCondition> = |it| wrap_all(it.children());
    }

    #[staticmethod]
    fn true_condition() -> Self {
        Condition::True.into()
    }

    #[staticmethod]
    fn false_condition() -> Self {
        Condition::False.into()
    }

    /// Compares the level of a variable with a fixed level.
    #[staticmethod]
    fn comparison(variable: &str, operator: PyComparisonOperator, level: u32) -> PyResult<Self> {
        let level = Level::new(level);
        Ok(Condition::comparison(name(variable)?, operator.into(), level).into())
    }

    /// True when all given conditions are true, which includes the case when there are none.
    #[staticmethod]
    fn and_condition(conditions: Vec<PyCondition>) -> PyResult<Self> {
        limit_depth(Condition::and(unwrap_all::<_, Condition>(conditions)))
    }

    /// True when at least one of the given conditions is true.
    #[staticmethod]
    fn or_condition(conditions: Vec<PyCondition>) -> PyResult<Self> {
        limit_depth(Condition::or(unwrap_all::<_, Condition>(conditions)))
    }

    #[staticmethod]
    fn not_condition(condition: PyCondition) -> PyResult<Self> {
        limit_depth(!condition.inner)
    }

    /// The value of an uninterpreted function.
    #[staticmethod]
    fn call(function: String, arguments: Vec<PyCondition>) -> PyResult<Self> {
        limit_depth(Condition::Call {
            function,
            arguments: unwrap_all(arguments),
        })
    }
}

/// The code that works with conditions is recursive, so a very deep condition would exceed the
/// stack. The parsers have the same limit for expressions.
pub(super) fn limit_depth(condition: Condition) -> PyResult<PyCondition> {
    fn depth(condition: &Condition) -> usize {
        1 + condition.children().iter().map(depth).max().unwrap_or(0)
    }
    if depth(&condition) > Expression::MAX_DEPTH {
        let limit = Expression::MAX_DEPTH;
        return Err(model_error(format!(
            "more than {limit} conditions contain each other"
        )));
    }
    Ok(condition.into())
}
