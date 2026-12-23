use crate::{ComparisonOperator, Condition, Level, VariableName};

/// An expression whose value is a level: a variable, or the result of an uninterpreted function.
///
/// Level expressions are compared with a fixed level in a [`Condition::Comparison`], and they are
/// the arguments of functions. In this way, the condition `f(x, y > 0) >= 2` uses a function whose
/// arguments are the level of `x` and the value of another condition.
///
/// A Boolean value can have several forms. For example, the level of a Boolean variable `a` is the
/// same as the value of the condition `a >= 1`. The preferred form is the shortest one, which is the
/// variable.
///
/// ```
/// use biodivine_lib_io_logical::{
///     ComparisonOperator, Condition, Level, LevelExpression, VariableName,
/// };
///
/// let [x, y] = ["x", "y"].map(|name| VariableName::new(name).expect("not empty"));
/// let y_is_active = Condition::comparison(y, ComparisonOperator::Greater, Level::ZERO);
/// let call = LevelExpression::call("f", [x.into(), y_is_active.into()]);
/// let condition = Condition::comparison(call, ComparisonOperator::GreaterOrEqual, Level::new(2));
/// assert!(matches!(condition, Condition::Comparison { .. }));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum LevelExpression {
    /// The level of a variable.
    Variable(VariableName),
    /// The value of an *uninterpreted* function: the model says which arguments it can depend on,
    /// but not how. The function is declared by a [`FunctionSymbol`](crate::FunctionSymbol).
    Call {
        /// The name of the function.
        function: String,
        /// The arguments of the function, as many as its declaration says.
        arguments: Vec<LevelExpression>,
    },
    /// The level 1 when the condition is true, and 0 when it is false.
    Condition(Box<Condition>),
}

impl LevelExpression {
    /// The value of an uninterpreted function for the given arguments.
    pub fn call(
        function: impl Into<String>,
        arguments: impl IntoIterator<Item = LevelExpression>,
    ) -> Self {
        LevelExpression::Call {
            function: function.into(),
            arguments: arguments.into_iter().collect(),
        }
    }

    /// Calls `visit` for this expression, and for all expressions in its arguments and conditions.
    pub(crate) fn visit<'a>(&'a self, visit: &mut dyn FnMut(&'a LevelExpression)) {
        visit(self);
        match self {
            LevelExpression::Variable(_) => {}
            LevelExpression::Call { arguments, .. } => {
                for argument in arguments {
                    argument.visit(visit);
                }
            }
            LevelExpression::Condition(condition) => condition.visit(visit),
        }
    }

    /// The value of a condition in a model in which all variables and functions are Boolean. This
    /// is the preferred form: the level of `x` instead of the condition `x >= 1`.
    pub(crate) fn from_boolean(condition: Condition) -> Self {
        match condition {
            Condition::Comparison {
                expression,
                operator: ComparisonOperator::GreaterOrEqual,
                level: Level::ONE,
            } => expression,
            other => other.into(),
        }
    }

    /// The variable, when the model has no uninterpreted functions, and
    /// [`Condition::simplify_levels`] was used.
    pub(crate) fn expect_variable(&self) -> &VariableName {
        match self {
            LevelExpression::Variable(name) => name,
            _ => unreachable!("only variables are compared"),
        }
    }

    /// The number of expressions and conditions in this one, including itself.
    pub(crate) fn size(&self) -> usize {
        1 + match self {
            LevelExpression::Variable(_) => 0,
            LevelExpression::Call { arguments, .. } => {
                arguments.iter().map(LevelExpression::size).sum()
            }
            LevelExpression::Condition(condition) => condition.size(),
        }
    }

    /// Changes the names of all variables.
    pub(crate) fn rename_variables(
        &self,
        rename: &impl Fn(&VariableName) -> VariableName,
    ) -> LevelExpression {
        match self {
            LevelExpression::Variable(name) => LevelExpression::Variable(rename(name)),
            LevelExpression::Call {
                function,
                arguments,
            } => {
                let arguments = arguments.iter().map(|it| it.rename_variables(rename));
                LevelExpression::call(function, arguments)
            }
            LevelExpression::Condition(condition) => condition.rename_variables(rename).into(),
        }
    }
}

impl From<VariableName> for LevelExpression {
    fn from(name: VariableName) -> Self {
        LevelExpression::Variable(name)
    }
}

impl From<Condition> for LevelExpression {
    fn from(condition: Condition) -> Self {
        LevelExpression::Condition(Box::new(condition))
    }
}
