//! The conditions of update functions: [`PyCondition`], [`PyComparisonOperator`] and
//! [`PyLevelExpression`].

use crate::convert::{unwrap_all, wrap_all};
use crate::errors::model_error;
use crate::macros::{class, enumeration};
use biodivine_lib_io_core::Expression;
use biodivine_lib_io_logical::{ComparisonOperator, Condition, Level, LevelExpression};
use pyo3::prelude::*;

enumeration! {
    /// How the value of a level expression is compared with a fixed level.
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
        /// The kind of the condition: `"true"`, `"false"`, `"comparison"`, `"and"`, `"or"` or
        /// `"not"`.
        kind: &'static str = |it| match it {
            Condition::True => "true",
            Condition::False => "false",
            Condition::Comparison { .. } => "comparison",
            Condition::And(_) => "and",
            Condition::Or(_) => "or",
            Condition::Not(_) => "not",
        };
        /// What is compared with the level, or `None` when this is not a comparison.
        expression: Option<PyLevelExpression> = |it| match it {
            Condition::Comparison { expression, .. } => Some(expression.clone().into()),
            _ => None,
        };
        /// The name of the compared variable, or `None` when no variable is compared.
        variable: Option<&str> = |it| match it {
            Condition::Comparison { expression: LevelExpression::Variable(name), .. } => {
                Some(name.as_str())
            }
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
        /// The conditions that "and", "or" and "not" consist of. The list is empty for the others.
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

    /// Compares the level of a variable, or the value of another expression, with a fixed level.
    #[staticmethod]
    fn comparison(
        expression: LevelArgument,
        operator: PyComparisonOperator,
        level: u32,
    ) -> PyResult<Self> {
        let (expression, operator) = (expression.into_expression()?, operator.into());
        limit_depth(Condition::comparison(expression, operator, Level::new(level)))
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

    /// True when the first condition is false or the second one is true.
    #[staticmethod]
    fn implies(premise: PyCondition, conclusion: PyCondition) -> PyResult<Self> {
        limit_depth(Condition::implies(premise.inner, conclusion.inner))
    }

    /// True when both conditions have the same value. The result contains each of them twice.
    #[staticmethod]
    fn iff(first: PyCondition, second: PyCondition) -> PyResult<Self> {
        limit_depth(Condition::iff(first.inner, second.inner))
    }

    /// True when the conditions have different values. The result contains each of them twice.
    #[staticmethod]
    fn xor(first: PyCondition, second: PyCondition) -> PyResult<Self> {
        limit_depth(Condition::xor(first.inner, second.inner))
    }
}

class! {
    /// An expression whose value is a level: a variable, the result of an uninterpreted function, or
    /// a condition, which has the level 1 or 0.
    ///
    /// Methods with an argument of this type also accept the name of a variable and a `Condition`.
    ///
    /// The attribute `kind` says which other attributes have a value.
    frozen "LevelExpression", PyLevelExpression(LevelExpression);
    repr |it| format!("{:?}", it);
    properties {
        /// The kind of the expression: `"variable"`, `"call"` or `"condition"`.
        kind: &'static str = |it| match it {
            LevelExpression::Variable(_) => "variable",
            LevelExpression::Call { .. } => "call",
            LevelExpression::Condition(_) => "condition",
        };
        /// The name of the variable, or `None`.
        variable: Option<&str> = |it| match it {
            LevelExpression::Variable(name) => Some(name.as_str()),
            _ => None,
        };
        /// The name of the called function, or `None`.
        function: Option<&str> = |it| match it {
            LevelExpression::Call { function, .. } => Some(function.as_str()),
            _ => None,
        };
        /// The arguments of a call. The list is empty for the others.
        arguments: Vec<PyLevelExpression> = |it| match it {
            LevelExpression::Call { arguments, .. } => wrap_all(arguments),
            _ => Vec::new(),
        };
        /// The condition, or `None`.
        condition: Option<PyCondition> = |it| match it {
            LevelExpression::Condition(condition) => Some(condition.as_ref().clone().into()),
            _ => None,
        };
    }

    #[staticmethod]
    fn variable_level(name: &str) -> PyResult<Self> {
        Ok(LevelExpression::Variable(crate::convert::name(name)?).into())
    }

    /// The value of an uninterpreted function for the given arguments.
    #[staticmethod]
    fn call(function: &str, arguments: Vec<LevelArgument>) -> PyResult<Self> {
        let arguments = arguments.into_iter().map(LevelArgument::into_expression);
        let arguments = arguments.collect::<PyResult<Vec<_>>>()?;
        limit_level_depth(LevelExpression::call(crate::convert::name(function)?, arguments))
    }

    /// The level 1 when the condition is true, and 0 when it is false.
    #[staticmethod]
    fn condition_value(condition: PyCondition) -> Self {
        LevelExpression::from(condition.inner).into()
    }
}

/// An argument of a method that needs a level expression.
#[derive(FromPyObject)]
pub(super) enum LevelArgument {
    Expression(PyLevelExpression),
    Condition(PyCondition),
    Variable(String),
}

impl LevelArgument {
    pub(super) fn into_expression(self) -> PyResult<LevelExpression> {
        match self {
            LevelArgument::Expression(expression) => Ok(expression.inner),
            LevelArgument::Condition(condition) => Ok(condition.inner.into()),
            LevelArgument::Variable(name) => {
                Ok(LevelExpression::Variable(crate::convert::name(&name)?))
            }
        }
    }
}

/// The code that works with conditions is recursive, so a very deep condition would exceed the
/// stack. The parsers have the same limit for expressions.
pub(super) fn limit_depth(condition: Condition) -> PyResult<PyCondition> {
    check_depth(depth(&condition))?;
    Ok(condition.into())
}

fn limit_level_depth(expression: LevelExpression) -> PyResult<PyLevelExpression> {
    // The expression can be used only inside of a comparison.
    check_depth(level_depth(&expression) + 1)?;
    Ok(expression.into())
}

fn check_depth(depth: usize) -> PyResult<()> {
    let limit = Expression::MAX_DEPTH;
    if depth > limit {
        let message = format!("more than {limit} conditions and functions contain each other");
        return Err(model_error(message));
    }
    Ok(())
}

fn depth(condition: &Condition) -> usize {
    let own = match condition {
        Condition::Comparison { expression, .. } => level_depth(expression),
        _ => 0,
    };
    1 + own.max(condition.children().iter().map(depth).max().unwrap_or(0))
}

fn level_depth(expression: &LevelExpression) -> usize {
    match expression {
        LevelExpression::Variable(_) => 0,
        LevelExpression::Call { arguments, .. } => {
            1 + arguments.iter().map(level_depth).max().unwrap_or(0)
        }
        LevelExpression::Condition(condition) => depth(condition),
    }
}
