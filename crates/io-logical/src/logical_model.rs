//! The semantic model: variables with their update functions and the regulations between them.

use crate::annotations::Annotations;
use crate::condition::{ComparisonOperator, Condition};
use crate::error::{LevelContext, ModelError};
use crate::name::{Level, VariableName};
use crate::regulation::Regulation;
use crate::update::{Term, UpdateFunction};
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
    annotations: Annotations,
}

impl LogicalModel {
    /// An empty model.
    pub fn new() -> Self {
        LogicalModel::default()
    }

    /// The annotations of the model as a whole: its qualifier–resource pairs, notes, creators,
    /// contributors and dates. A format that carries model-level metadata reads it here; a
    /// variable's own annotations are on the [`Variable`].
    pub fn annotations(&self) -> &Annotations {
        &self.annotations
    }

    /// Sets the annotations of the model as a whole.
    pub fn set_annotations(&mut self, annotations: Annotations) {
        self.annotations = annotations;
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

    /// Adds several variables at the end, keeping their order. Crate-internal: the Boolean
    /// encoding builds its result this way, with names it has already checked to be unique.
    pub(crate) fn push_variables(&mut self, variables: impl IntoIterator<Item = Variable>) {
        self.variables.extend(variables);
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

    /// Gives every input the identity update function.
    ///
    /// An *input* is a variable whose update function is unknown and that nothing regulates
    /// ([`is_input`](LogicalModel::is_input)); its level never changes on its own. Some file
    /// formats have no way to write "no update function" and instead write the identity function
    /// `x` (selecting level 1 exactly when the variable is already at level 1, and level 0
    /// otherwise), which leaves the level unchanged too. This method makes that rewrite explicit:
    /// after it, every input has the identity update function
    /// instead of [`UpdateFunction::Unknown`], and so is no longer an input by the model's own
    /// definition — the two representations are interchangeable, and this is the one that turns
    /// into text in the Boolean formats.
    ///
    /// The inverse operation is [`turn_identities_into_inputs`](Self::turn_identities_into_inputs).
    /// Converting a model to a Boolean format calls this on a copy, so the caller's model keeps
    /// its inputs.
    pub fn turn_inputs_into_identities(&mut self) {
        let inputs: Vec<VariableName> = self
            .variables
            .iter()
            .filter(|variable| self.is_input(variable.identifier()))
            .map(|variable| variable.identifier().clone())
            .collect();
        for name in inputs {
            if let Some(variable) = self.find_variable_mut(&name) {
                let function =
                    Self::identity_update_function(variable.identifier(), variable.max_level());
                // The identity function never exceeds the variable's maximum level, so this
                // cannot fail; the variable is right here in the model.
                let _ = variable.set_update_function(function);
            }
        }
    }

    /// Turns every identity update function back into an unknown one.
    ///
    /// The inverse of [`turn_inputs_into_identities`](Self::turn_inputs_into_identities): every
    /// variable whose update function is exactly the identity function for its maximum level
    /// gets [`UpdateFunction::Unknown`] again. A variable that nothing then regulates is an input
    /// again; one that something regulates becomes partially specified. Variables whose function
    /// is not the identity are left alone.
    pub fn turn_identities_into_inputs(&mut self) {
        let identities: Vec<VariableName> = self
            .variables
            .iter()
            .filter(|variable| {
                Self::is_identity_update_function(
                    variable.update_function(),
                    variable.identifier(),
                    variable.max_level(),
                )
            })
            .map(|variable| variable.identifier().clone())
            .collect();
        for name in identities {
            if let Some(variable) = self.find_variable_mut(&name) {
                *variable.update_function_mut() = UpdateFunction::Unknown;
            }
        }
    }

    /// The identity update function of `name` over levels `0..=max_level`: the terms select the
    /// variable's current level, from the highest down (the first matching term wins), so the
    /// function selects exactly the level the variable already has.
    fn identity_update_function(name: &VariableName, max_level: Level) -> UpdateFunction {
        let mut terms = Vec::new();
        let mut level = max_level;
        while level.value() > 0 {
            terms.push(Term::new(
                level,
                Condition::comparison(name.clone(), ComparisonOperator::GreaterOrEqual, level),
            ));
            level = Level::new(level.value() - 1);
        }
        UpdateFunction::Specified {
            terms,
            default_level: Level::new(0),
        }
    }

    /// Whether `function` is the identity update function of `name` over `max_level`: for every
    /// level `k` from the maximum down to `1`, the term `(k, name >= k)` is present and in that
    /// order, and the default level is `0`.
    fn is_identity_update_function(
        function: &UpdateFunction,
        name: &VariableName,
        max_level: Level,
    ) -> bool {
        let UpdateFunction::Specified {
            terms,
            default_level,
        } = function
        else {
            return false;
        };
        if *default_level != Level::new(0) {
            return false;
        }
        let expected_count = usize::try_from(max_level.value()).ok();
        if expected_count != Some(terms.len()) {
            return false;
        }
        for (index, term) in terms.iter().enumerate() {
            // The (index)-th term from the front must select level `max_level - index`.
            let Ok(index_u32) = u32::try_from(index) else {
                return false;
            };
            let Some(expected_level) = max_level.value().checked_sub(index_u32) else {
                return false;
            };
            if term.level() != Level::new(expected_level) {
                return false;
            }
            if !matches!(
                term.condition(),
                Condition::Comparison {
                    variable,
                    operator: ComparisonOperator::GreaterOrEqual,
                    level,
                } if variable == name && *level == Level::new(expected_level)
            ) {
                return false;
            }
        }
        true
    }
}
