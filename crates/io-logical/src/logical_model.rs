//! The semantic model: variables with their update functions and the regulations between them.

use crate::error::{LevelContext, ModelError};
use crate::name::VariableName;
use crate::regulation::Regulation;
use crate::update::UpdateFunction;
use crate::variable::Variable;

/// A logical model: an ordered list of variables and an ordered list of regulations between
/// them. This is the common intermediate model every format converts through.
///
/// The model is *multi-valued*: every variable has levels `0..=maximum level`, and an update
/// function selects one level per step. Boolean models are the special case where every maximum
/// level is `1` (a Boolean variable's levels are `0` and `1`); nothing in the model assumes it.
///
/// # Order is deterministic
///
/// Variables and regulations keep the order of their source (or of the edits that added them).
/// No iteration order in this crate depends on a hash map, so converting the same model twice
/// gives the same result.
///
/// # Unknown update functions
///
/// A variable whose update function is [`UpdateFunction::Unknown`] is an *input* when nothing
/// regulates it and only *partially specified* when something does;
/// [`is_input`](LogicalModel::is_input) and
/// [`is_partially_specified`](LogicalModel::is_partially_specified) tell the two apart.
///
/// ```
/// use biodivine_lib_io_logical::{
///     ComparisonOperator, Condition, Level, LogicalModel, Regulation, Sign, Term,
///     UpdateFunction, Variable, VariableName,
/// };
///
/// let a = VariableName::new("a").unwrap();
/// let b = VariableName::new("b").unwrap();
///
/// let mut model = LogicalModel::new();
/// model.add_variable(Variable::new(a.clone())).unwrap();
/// let mut b_variable = Variable::new(b.clone());
/// b_variable.set_max_level(Level::new(1)).unwrap();
/// model.add_variable(b_variable).unwrap();
/// model
///     .add_regulation(Regulation::new(a.clone(), b.clone()).with_sign(Sign::Positive))
///     .unwrap();
/// model
///     .set_update_function(
///         &b,
///         UpdateFunction::Specified {
///             terms: vec![Term::new(
///                 Level::new(1),
///                 Condition::comparison(a.clone(), ComparisonOperator::GreaterOrEqual, Level::new(1)),
///             )],
///             default_level: Level::new(0),
///         },
///     )
///     .unwrap();
///
/// // `a` has no update function and nothing regulates it: it is an input.
/// assert!(model.is_input(&a));
/// // `b` has an update function, so it is neither.
/// assert!(!model.is_partially_specified(&b));
/// assert_eq!(model.variables().len(), 2);
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct LogicalModel {
    variables: Vec<Variable>,
    regulations: Vec<Regulation>,
}

impl LogicalModel {
    /// An empty model.
    pub fn new() -> Self {
        LogicalModel::default()
    }

    /// The variables, in source order.
    pub fn variables(&self) -> &[Variable] {
        &self.variables
    }

    /// Mutable access to the variables, keeping their order. Crate-internal: the name
    /// rewriting uses it.
    pub(crate) fn variables_mut(&mut self) -> &mut [Variable] {
        &mut self.variables
    }

    /// Mutable access to the regulations, keeping their order. Crate-internal: the name
    /// rewriting uses it.
    pub(crate) fn regulations_mut(&mut self) -> &mut [Regulation] {
        &mut self.regulations
    }

    /// The variable named `name`, if the model has one.
    pub fn find_variable(&self, name: &VariableName) -> Option<&Variable> {
        self.variables.iter().find(|v| v.identifier() == name)
    }

    /// The variable named `name`, mutably, if the model has one.
    pub fn find_variable_mut(&mut self, name: &VariableName) -> Option<&mut Variable> {
        self.variables.iter_mut().find(|v| v.identifier() == name)
    }

    /// Adds a variable at the end, keeping the order in which variables are added. Fails with
    /// [`ModelError::DuplicateVariable`] when the model already has a variable with the same
    /// identifier.
    ///
    /// Conditions inside the variable's update function may refer to variables that are not in
    /// the model yet — they are added later — and to names no variable will ever define; finding
    /// such names is a validation step of its own.
    pub fn add_variable(&mut self, variable: Variable) -> Result<(), ModelError> {
        if self.find_variable(variable.identifier()).is_some() {
            return Err(ModelError::DuplicateVariable {
                name: variable.identifier().clone(),
            });
        }
        self.variables.push(variable);
        Ok(())
    }

    /// Removes the variable named `name` together with every regulation that mentions it.
    /// Fails with [`ModelError::UnknownVariable`] when the model has no such variable.
    ///
    /// Conditions of other update functions that referred to the variable keep the name;
    /// finding such names is a validation step of its own.
    pub fn remove_variable(&mut self, name: &VariableName) -> Result<(), ModelError> {
        let index = self
            .variables
            .iter()
            .position(|v| v.identifier() == name)
            .ok_or_else(|| ModelError::UnknownVariable { name: name.clone() })?;
        self.variables.remove(index);
        self.regulations
            .retain(|r| r.source() != name && r.target() != name);
        Ok(())
    }

    /// The regulations, in source order.
    pub fn regulations(&self) -> &[Regulation] {
        &self.regulations
    }

    /// The regulations whose target is `name`, in source order.
    pub fn regulations_of<'a>(
        &'a self,
        name: &'a VariableName,
    ) -> impl Iterator<Item = &'a Regulation> + 'a {
        self.regulations.iter().filter(move |r| r.target() == name)
    }

    /// Adds a regulation. Fails with [`ModelError::UnknownVariable`] when either endpoint is not
    /// a variable of the model, and with [`ModelError::InvalidLevel`] when the threshold exceeds
    /// the maximum level of the source variable.
    pub fn add_regulation(&mut self, regulation: Regulation) -> Result<(), ModelError> {
        let source =
            self.find_variable(regulation.source())
                .ok_or_else(|| ModelError::UnknownVariable {
                    name: regulation.source().clone(),
                })?;
        if self.find_variable(regulation.target()).is_none() {
            return Err(ModelError::UnknownVariable {
                name: regulation.target().clone(),
            });
        }
        if let Some(threshold) = regulation
            .threshold()
            .filter(|threshold| *threshold > source.max_level())
        {
            return Err(ModelError::InvalidLevel {
                context: LevelContext::Threshold,
                level: threshold,
                maximum: source.max_level(),
            });
        }
        self.regulations.push(regulation);
        Ok(())
    }

    /// Whether something regulates `name`.
    pub fn has_regulators(&self, name: &VariableName) -> bool {
        self.regulations.iter().any(|r| r.target() == name)
    }

    /// Whether `name` is an input: its update function is unknown and nothing regulates it.
    /// Its level therefore never changes on its own. Returns `false` for a name the model does
    /// not have.
    pub fn is_input(&self, name: &VariableName) -> bool {
        self.find_variable(name)
            .is_some_and(|v| v.update_function().is_unknown())
            && !self.has_regulators(name)
    }

    /// Whether `name` is only partially specified: its update function is unknown, but something
    /// regulates it, so some states have no selected level. Returns `false` for a name the model
    /// does not have.
    pub fn is_partially_specified(&self, name: &VariableName) -> bool {
        self.find_variable(name)
            .is_some_and(|v| v.update_function().is_unknown())
            && self.has_regulators(name)
    }

    /// Sets the update function of `name`. Fails with [`ModelError::UnknownVariable`] when the
    /// model has no such variable, and with [`ModelError::InvalidLevel`] when a term level or
    /// the default level exceeds the variable's maximum level.
    pub fn set_update_function(
        &mut self,
        name: &VariableName,
        update_function: UpdateFunction,
    ) -> Result<(), ModelError> {
        self.find_variable_mut(name)
            .ok_or_else(|| ModelError::UnknownVariable { name: name.clone() })?
            .set_update_function(update_function)
    }
}
