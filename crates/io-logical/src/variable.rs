//! One variable of a logical model.

use crate::annotations::Annotations;
use crate::error::{LevelContext, ModelError};
use crate::name::{Level, Position, VariableName};
use crate::update::UpdateFunction;

/// One variable of a logical model: an identifier, a range of levels, an optional initial level,
/// an optional position, annotations, and an update function.
///
/// A new variable is Boolean with an unknown update function. *Boolean* means its levels are `0`
/// and `1`, that is its [maximum level](Variable::max_level) is `1`; a variable that can only
/// take level `0` has maximum level `0`. The setters return a [`ModelError`] when they would
/// break an invariant — for example when a level does not fit under the maximum level.
///
/// ```
/// use biodivine_lib_io_logical::{
///     ComparisonOperator, Condition, Level, Term, UpdateFunction, Variable, VariableName,
/// };
///
/// let mut x = Variable::new(VariableName::new("x").unwrap());
/// x.set_max_level(Level::new(2)).unwrap();
/// x.set_initial_level(Level::new(1)).unwrap();
/// let y = VariableName::new("y").unwrap();
/// x.set_update_function(UpdateFunction::Specified {
///     terms: vec![Term::new(
///         Level::new(2),
///         Condition::comparison(y, ComparisonOperator::GreaterOrEqual, Level::new(1)),
///     )],
///     default_level: Level::new(0),
/// })
/// .unwrap();
/// assert_eq!(x.max_level(), Level::new(2));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Variable {
    identifier: VariableName,
    display_name: Option<String>,
    max_level: Level,
    initial_level: Option<Level>,
    position: Option<Position>,
    annotations: Annotations,
    update_function: UpdateFunction,
}

impl Variable {
    /// A variable named `identifier`, Boolean (its levels are `0` and `1`, so its maximum level
    /// is `1`), without initial level, position, annotations, and with an unknown update
    /// function.
    pub fn new(identifier: VariableName) -> Self {
        Variable {
            identifier,
            display_name: None,
            max_level: Level::new(1),
            initial_level: None,
            position: None,
            annotations: Annotations::new(),
            update_function: UpdateFunction::Unknown,
        }
    }

    /// The identifier: the name the source file uses for this variable.
    pub fn identifier(&self) -> &VariableName {
        &self.identifier
    }

    /// Sets the identifier. Crate-internal: the name rewriting uses it after the injectivity of
    /// the rewrite makes a duplicate impossible.
    pub(crate) fn set_identifier(&mut self, identifier: VariableName) {
        self.identifier = identifier;
    }

    /// The display name, if the source gives one: a human-readable name that may differ from
    /// the identifier.
    pub fn display_name(&self) -> Option<&str> {
        self.display_name.as_deref()
    }

    /// Sets the display name.
    pub fn set_display_name(&mut self, display_name: impl Into<String>) {
        self.display_name = Some(display_name.into());
    }

    /// The highest level the variable can take; its levels are `0..=max_level`.
    pub fn max_level(&self) -> Level {
        self.max_level
    }

    /// Sets the maximum level. Fails with [`ModelError::InvalidLevel`] when the initial level
    /// or the level of any term or the default level of the update function would exceed it.
    pub fn set_max_level(&mut self, max_level: Level) -> Result<(), ModelError> {
        if let Some(initial) = self.initial_level.filter(|initial| *initial > max_level) {
            return Err(ModelError::InvalidLevel {
                context: LevelContext::InitialLevel,
                level: initial,
                maximum: max_level,
            });
        }
        if let UpdateFunction::Specified {
            terms,
            default_level,
        } = &self.update_function
        {
            for term in terms {
                if term.level() > max_level {
                    return Err(ModelError::InvalidLevel {
                        context: LevelContext::TermLevel,
                        level: term.level(),
                        maximum: max_level,
                    });
                }
            }
            if *default_level > max_level {
                return Err(ModelError::InvalidLevel {
                    context: LevelContext::DefaultLevel,
                    level: *default_level,
                    maximum: max_level,
                });
            }
        }
        self.max_level = max_level;
        Ok(())
    }

    /// The initial level, if the source gives one.
    pub fn initial_level(&self) -> Option<Level> {
        self.initial_level
    }

    /// Sets the initial level. Fails with [`ModelError::InvalidLevel`] when it exceeds the
    /// maximum level.
    pub fn set_initial_level(&mut self, initial_level: Level) -> Result<(), ModelError> {
        if initial_level > self.max_level {
            return Err(ModelError::InvalidLevel {
                context: LevelContext::InitialLevel,
                level: initial_level,
                maximum: self.max_level,
            });
        }
        self.initial_level = Some(initial_level);
        Ok(())
    }

    /// The position of the variable in a linear order defined by its source, if the source has
    /// one.
    pub fn position(&self) -> Option<Position> {
        self.position
    }

    /// Sets the position.
    pub fn set_position(&mut self, position: Position) {
        self.position = Some(position);
    }

    /// The annotations of the variable.
    pub fn annotations(&self) -> &Annotations {
        &self.annotations
    }

    /// Sets the annotations.
    pub fn set_annotations(&mut self, annotations: Annotations) {
        self.annotations = annotations;
    }

    /// The update function of the variable.
    pub fn update_function(&self) -> &UpdateFunction {
        &self.update_function
    }

    /// Mutable access to the update function. Crate-internal: the name rewriting uses it.
    pub(crate) fn update_function_mut(&mut self) -> &mut UpdateFunction {
        &mut self.update_function
    }

    /// Sets the update function. Fails with [`ModelError::InvalidLevel`] when a term level or
    /// the default level exceeds the maximum level.
    pub fn set_update_function(
        &mut self,
        update_function: UpdateFunction,
    ) -> Result<(), ModelError> {
        if let UpdateFunction::Specified {
            terms,
            default_level,
        } = &update_function
        {
            for term in terms {
                if term.level() > self.max_level {
                    return Err(ModelError::InvalidLevel {
                        context: LevelContext::TermLevel,
                        level: term.level(),
                        maximum: self.max_level,
                    });
                }
            }
            if *default_level > self.max_level {
                return Err(ModelError::InvalidLevel {
                    context: LevelContext::DefaultLevel,
                    level: *default_level,
                    maximum: self.max_level,
                });
            }
        }
        self.update_function = update_function;
        Ok(())
    }

    /// A variable whose levels deliberately break the invariant that every level fits under the
    /// maximum level. Test-only: every public setter refuses such a variable, so this is the one
    /// way a test can show that the validation of a model reports what the setters prevent.
    #[cfg(test)]
    pub(crate) fn new_with_broken_levels(
        identifier: VariableName,
        max_level: Level,
        initial_level: Option<Level>,
        update_function: UpdateFunction,
    ) -> Self {
        Variable {
            identifier,
            display_name: None,
            max_level,
            initial_level,
            position: None,
            annotations: Annotations::new(),
            update_function,
        }
    }
}
