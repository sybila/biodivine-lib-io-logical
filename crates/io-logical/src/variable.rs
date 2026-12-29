use crate::{
    Annotations, ComparisonOperator, Condition, Level, LevelKind, ModelError, Term, UpdateFunction,
    VariableName,
};

/// A variable of a [`LogicalModel`](crate::LogicalModel).
///
/// A new variable is Boolean and has no update function. The setters keep the levels consistent:
/// the initial level and the levels of the update function are never higher than the maximum level.
///
/// ```
/// use biodivine_lib_io_logical::{Level, Variable, variable_name};
///
/// let mut variable = Variable::new(variable_name!("cI"));
/// assert_eq!(variable.max_level(), Level::ONE);
/// assert!(variable.set_initial_level(Some(Level::new(2))).is_err());
///
/// variable.set_max_level(2).expect("valid");
/// variable.set_initial_level(Some(Level::new(2))).expect("valid");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Variable {
    name: VariableName,
    display_name: Option<String>,
    max_level: Level,
    initial_level: Option<Level>,
    annotations: Annotations,
    update_function: Option<UpdateFunction>,
}

impl Variable {
    /// The highest maximum level of a variable. Real models use much lower levels; the limit
    /// protects against models that would need too much memory, for example after
    /// [`LogicalModel::boolean_encoding`](crate::LogicalModel::boolean_encoding).
    pub const HIGHEST_MAX_LEVEL: Level = Level::new(100);

    /// Creates a Boolean variable without an update function.
    pub fn new(name: VariableName) -> Self {
        Self {
            name,
            display_name: None,
            max_level: Level::ONE,
            initial_level: None,
            annotations: Annotations::new(),
            update_function: None,
        }
    }

    /// The name that identifies the variable.
    ///
    /// Other parts of a model refer to this name, so it can only be changed in the whole model, with
    /// [`LogicalModel::rename_variables`](crate::LogicalModel::rename_variables).
    pub fn name(&self) -> &VariableName {
        &self.name
    }

    pub(crate) fn set_name(&mut self, name: VariableName) {
        self.name = name;
    }

    /// The name for people, if it is different from [`Variable::name`].
    pub fn display_name(&self) -> Option<&str> {
        self.display_name.as_deref()
    }

    /// Sets or removes the name for people.
    pub fn set_display_name(&mut self, display_name: Option<String>) {
        self.display_name = display_name;
    }

    /// The highest level of the variable. All levels from zero to this one are possible.
    pub fn max_level(&self) -> Level {
        self.max_level
    }

    /// Sets the highest level of the variable.
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::LevelTooHigh`] when the initial level or a level of the update
    /// function is higher, or when the level is higher than [`Variable::HIGHEST_MAX_LEVEL`].
    pub fn set_max_level(&mut self, max_level: impl Into<Level>) -> Result<(), ModelError> {
        let max_level = max_level.into();
        LevelKind::Maximum.check(max_level, Self::HIGHEST_MAX_LEVEL)?;
        if let Some(initial) = self.initial_level {
            LevelKind::Initial.check(initial, max_level)?;
        }
        if let Some(function) = &self.update_function {
            LevelKind::Function.check(function.highest_level(), max_level)?;
        }
        self.max_level = max_level;
        Ok(())
    }

    /// The level at the start of a simulation, if the model gives one.
    pub fn initial_level(&self) -> Option<Level> {
        self.initial_level
    }

    /// Sets or removes the initial level.
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::LevelTooHigh`] when it is higher than the maximum level.
    pub fn set_initial_level(&mut self, initial_level: Option<Level>) -> Result<(), ModelError> {
        if let Some(initial) = initial_level {
            LevelKind::Initial.check(initial, self.max_level)?;
        }
        self.initial_level = initial_level;
        Ok(())
    }

    /// The annotations of the variable.
    pub fn annotations(&self) -> &Annotations {
        &self.annotations
    }

    /// The annotations of the variable, for changing them.
    pub fn annotations_mut(&mut self) -> &mut Annotations {
        &mut self.annotations
    }

    /// The update function, or `None` when it is not known. The variable then depends on its
    /// regulators in an unknown way. When there are none, it is an unknown constant.
    pub fn update_function(&self) -> Option<&UpdateFunction> {
        self.update_function.as_ref()
    }

    /// Sets or removes the update function.
    ///
    /// The function can use variables that are not in the model yet. When the model is complete,
    /// [`LogicalModel::validate`](crate::LogicalModel::validate) reports the ones that are missing.
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::LevelTooHigh`] when the function selects a level that is higher than
    /// the maximum level.
    pub fn set_update_function(
        &mut self,
        update_function: Option<UpdateFunction>,
    ) -> Result<(), ModelError> {
        if let Some(function) = &update_function {
            LevelKind::Function.check(function.highest_level(), self.max_level)?;
        }
        self.update_function = update_function;
        Ok(())
    }

    /// Replaces all conditions in the update function.
    pub(crate) fn map_conditions(&mut self, map: impl Fn(&Condition) -> Condition) {
        self.update_function = self
            .update_function
            .as_ref()
            .map(|it| it.map_conditions(map));
    }

    /// Whether the model fully describes how the variable changes: it has an update function, and the
    /// function does not use uninterpreted functions. Otherwise, the variable is *partially
    /// specified*.
    ///
    /// ```
    /// use biodivine_lib_io_logical::{UpdateFunction, Variable, condition, variable_name};
    ///
    /// let mut variable = Variable::new(variable_name!("a"));
    /// assert!(!variable.is_fully_specified());
    ///
    /// variable.set_update_function(Some(UpdateFunction::boolean(condition!("b")))).expect("valid");
    /// assert!(variable.is_fully_specified());
    /// ```
    pub fn is_fully_specified(&self) -> bool {
        self.update_function.as_ref().is_some_and(|function| {
            let mut terms = function.terms().iter();
            !terms.any(|it| it.condition().has_calls())
        })
    }

    /// Whether the variable is an *input*: its update function always selects its current level, so
    /// the level never changes.
    ///
    /// This only recognizes the form of the function that
    /// [`LogicalModel::turn_unknown_constants_into_inputs`](crate::LogicalModel::turn_unknown_constants_into_inputs)
    /// creates.
    pub fn is_input(&self) -> bool {
        self.update_function.as_ref() == Some(&self.identity())
    }

    /// The function that keeps the level of this variable unchanged. At most one of its terms holds in
    /// each state.
    pub(crate) fn identity(&self) -> UpdateFunction {
        let levels = self.max_level.up_from_one().rev();
        let terms = levels.map(|level| {
            let operator = if level == self.max_level {
                ComparisonOperator::GreaterOrEqual
            } else {
                ComparisonOperator::Equal
            };
            let condition = Condition::comparison(self.name.clone(), operator, level);
            Term::new(level, condition)
        });
        UpdateFunction::new(terms.collect(), Level::ZERO)
    }
}
