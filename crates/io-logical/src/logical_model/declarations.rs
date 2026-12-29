use crate::{FunctionName, FunctionSymbol, Level, LevelExpression, LogicalModel, VariableName};
use std::collections::HashMap;

/// What a model says about the names in its conditions: the highest levels of the variables, and the
/// declarations of the uninterpreted functions.
pub(crate) struct Declarations<'a> {
    variables: HashMap<&'a VariableName, Level>,
    functions: HashMap<&'a FunctionName, &'a FunctionSymbol>,
}

impl<'a> Declarations<'a> {
    pub(crate) fn new(model: &'a LogicalModel) -> Self {
        let variables = model.variables().iter();
        let functions = model.functions().iter();
        Self {
            variables: variables.map(|it| (it.name(), it.max_level())).collect(),
            functions: functions.map(|it| (it.name(), it)).collect(),
        }
    }

    /// The highest level of a variable, or `None` when it is not in the model.
    pub(crate) fn level_of_variable(&self, name: &VariableName) -> Option<Level> {
        self.variables.get(name).copied()
    }

    /// The declaration of an uninterpreted function.
    pub(crate) fn function(&self, name: &FunctionName) -> Option<&'a FunctionSymbol> {
        self.functions.get(name).copied()
    }

    /// The highest level of a variable or call, or `None` when it is not in the model.
    pub(crate) fn highest_level(&self, expression: &LevelExpression) -> Option<Level> {
        match expression {
            LevelExpression::Variable(name) => self.level_of_variable(name),
            LevelExpression::Call { function, .. } => {
                self.function(function).map(FunctionSymbol::max_level)
            }
            LevelExpression::Condition(_) => Some(Level::ONE),
        }
    }
}
