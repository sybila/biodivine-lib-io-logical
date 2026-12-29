mod boolean_encoding;
mod disjoint_terms;
mod state_set;
mod unique_names;
mod unknown_functions;
mod validation;

pub use self::validation::ValidationIssue;

use crate::{
    Annotations, Essentiality, FunctionName, FunctionSymbol, Level, LevelKind, ModelError,
    Regulation, UpdateFunction, Variable, VariableName,
};
use std::collections::{BTreeMap, HashSet};

/// A network of variables that regulate each other.
///
/// The model has a list of [`Variable`]s, each with its levels and its [`UpdateFunction`], and a list
/// of [`Regulation`]s. When update functions use uninterpreted functions, the model has a
/// [`FunctionSymbol`] for each of them. All lists keep the order in which their items were added. The
/// model as a whole can have a name and [`Annotations`].
///
/// # Example
///
/// In this example, `b` is active when `a` is not. The function of `a` is not known.
///
/// ```
/// use biodivine_lib_io_logical::{
///     LogicalModel, Regulation, Sign, UpdateFunction, Variable, condition, variable_name,
/// };
///
/// let [a, b] = [variable_name!("a"), variable_name!("b")];
///
/// let mut model = LogicalModel::new();
/// model.add_variable(Variable::new(a.clone())).expect("a new name");
/// model.add_variable(Variable::new(b.clone())).expect("a new name");
///
/// let regulation = Regulation::new(a.clone(), b.clone()).with_sign(Sign::Negative);
/// model.add_regulation(regulation).expect("both variables exist");
/// let function = UpdateFunction::boolean(condition!(!"a"));
/// model.set_update_function(&b, Some(function)).expect("the variable exists");
///
/// let [a, b] = model.variables() else { panic!("there are two variables") };
/// assert!(!a.is_fully_specified() && b.is_fully_specified());
/// assert!(!model.is_fully_specified());
/// assert_eq!(model.validate(), Ok(vec![]));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct LogicalModel {
    name: Option<String>,
    variables: Vec<Variable>,
    regulations: Vec<Regulation>,
    functions: Vec<FunctionSymbol>,
    annotations: Annotations,
}

impl LogicalModel {
    /// The default limit for the analysis of one update function: the number of *steps* that it can
    /// take.
    ///
    /// [`LogicalModel::validate`] and [`LogicalModel::make_terms_disjoint`] compare the conditions of
    /// an update function in all states. This is fast for functions of published models, but the time
    /// and memory can grow exponentially with the number of variables. The limit prevents that such a
    /// function blocks the program.
    ///
    /// The time and memory are roughly proportional to the number of steps. In the worst case, the
    /// default limit corresponds to about one second and a few hundred megabytes. Most functions need
    /// less than a hundred steps, and the largest one in a collection of over 300 published models
    /// needs two million. A lower limit is useful when there is not much memory, such as in a browser.
    ///
    /// The number of steps does not depend on the computer, so the result for a model is the same
    /// everywhere. However, it can change with a new version of this crate.
    pub const DEFAULT_ANALYSIS_LIMIT: usize = 5_000_000;

    /// Creates an empty model.
    pub fn new() -> Self {
        Self::default()
    }

    /// The name of the model, as text for the reader. It can be any text, and it does not identify the
    /// model.
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// Sets or removes the name of the model.
    pub fn set_name(&mut self, name: Option<String>) {
        self.name = name;
    }

    /// The annotations of the model as a whole.
    pub fn annotations(&self) -> &Annotations {
        &self.annotations
    }

    /// The annotations of the model as a whole, for changing them.
    pub fn annotations_mut(&mut self) -> &mut Annotations {
        &mut self.annotations
    }

    /// The variables, in the order in which they were added.
    pub fn variables(&self) -> &[Variable] {
        &self.variables
    }

    /// The variable with the given name.
    pub fn find_variable(&self, name: &VariableName) -> Option<&Variable> {
        self.variables.iter().find(|it| it.name() == name)
    }

    /// The variable with the given name, for changing it.
    pub fn find_variable_mut(&mut self, name: &VariableName) -> Option<&mut Variable> {
        self.variables.iter_mut().find(|it| it.name() == name)
    }

    fn check_variable(&self, name: &VariableName) -> Result<&Variable, ModelError> {
        self.find_variable(name)
            .ok_or_else(|| ModelError::UnknownVariable { name: name.clone() })
    }

    /// Adds a variable to the end of the list.
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::DuplicateVariable`] when there already is a variable with this name.
    pub fn add_variable(&mut self, variable: Variable) -> Result<(), ModelError> {
        if self.find_variable(variable.name()).is_some() {
            let name = variable.name().clone();
            return Err(ModelError::DuplicateVariable { name });
        }
        self.variables.push(variable);
        Ok(())
    }

    /// Removes a variable and all of its regulations, and returns the variable.
    ///
    /// The update functions of other variables are not changed. When they use the removed variable,
    /// [`LogicalModel::validate`] reports it.
    pub fn remove_variable(&mut self, name: &VariableName) -> Option<Variable> {
        let index = self.variables.iter().position(|it| it.name() == name)?;
        self.regulations
            .retain(|it| it.source() != name && it.target() != name);
        Some(self.variables.remove(index))
    }

    /// Changes the names of variables, in the whole model. `names` gives the new name for each old
    /// one; the other names stay.
    ///
    /// All names are changed at once, so two variables can also exchange their names.
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::DuplicateVariable`] when two variables would have the same name. The
    /// model is not changed in this case.
    pub fn rename_variables(
        &mut self,
        names: &BTreeMap<VariableName, VariableName>,
    ) -> Result<(), ModelError> {
        let rename = |name: &VariableName| names.get(name).unwrap_or(name).clone();
        let mut used = HashSet::new();
        for variable in &self.variables {
            let name = rename(variable.name());
            if !used.insert(name.clone()) {
                return Err(ModelError::DuplicateVariable { name });
            }
        }
        for variable in &mut self.variables {
            variable.set_name(rename(variable.name()));
            variable.map_conditions(|condition| condition.rename_variables(&rename));
        }
        for regulation in &mut self.regulations {
            regulation.rename(rename);
        }
        Ok(())
    }

    /// Sets or removes the update function of a variable.
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::UnknownVariable`] when there is no such variable, and
    /// [`ModelError::LevelTooHigh`] when the function selects a level that the variable does not
    /// have.
    pub fn set_update_function(
        &mut self,
        name: &VariableName,
        update_function: Option<UpdateFunction>,
    ) -> Result<(), ModelError> {
        self.find_variable_mut(name)
            .ok_or_else(|| ModelError::UnknownVariable { name: name.clone() })?
            .set_update_function(update_function)
    }

    /// The regulations, in the order in which they were added.
    pub fn regulations(&self) -> &[Regulation] {
        &self.regulations
    }

    /// The regulations of the given target, in the order in which they were added.
    pub fn regulations_of(&self, target: &VariableName) -> impl Iterator<Item = &Regulation> {
        self.regulations
            .iter()
            .filter(move |it| it.target() == target)
    }

    /// The regulation with the given source, target and threshold. There is at most one.
    ///
    /// Without a threshold, this only finds a regulation that has none. Use
    /// [`LogicalModel::regulations_of`] to find all regulations of a target.
    pub fn find_regulation(
        &self,
        source: &VariableName,
        target: &VariableName,
        threshold: Option<Level>,
    ) -> Option<&Regulation> {
        let index = self.regulation_index(source, target, threshold)?;
        self.regulations.get(index)
    }

    fn regulation_index(
        &self,
        source: &VariableName,
        target: &VariableName,
        threshold: Option<Level>,
    ) -> Option<usize> {
        self.regulations.iter().position(|it| {
            it.source() == source && it.target() == target && it.threshold() == threshold
        })
    }

    /// Adds a regulation to the end of the list.
    ///
    /// There can be several regulations with the same source and target when each has a different
    /// threshold. For example, a variable can have a positive effect from its level 1, and a negative
    /// one from its level 2. A regulation without a threshold is about all levels, so it must be the
    /// only one. When an effect is both positive and negative, use [`Sign::Dual`](crate::Sign::Dual).
    ///
    /// # Errors
    ///
    /// - [`ModelError::UnknownVariable`] when the source or the target is not in the model.
    /// - [`ModelError::LevelTooHigh`] when the source does not have the level of the threshold.
    /// - [`ModelError::ZeroThreshold`] when the threshold is 0. Every level reaches it, so it would
    ///   not say anything.
    /// - [`ModelError::DuplicateRegulation`] when there is a regulation with the same source and
    ///   target, and both have the same threshold, or one of them has none.
    pub fn add_regulation(&mut self, regulation: Regulation) -> Result<(), ModelError> {
        let (source, target) = (regulation.source(), regulation.target());
        let max_level = self.check_variable(source)?.max_level();
        self.check_variable(target)?;
        let threshold = regulation.threshold();
        if let Some(threshold) = threshold {
            LevelKind::Threshold.check(threshold, max_level)?;
            if threshold == Level::ZERO {
                let (source_name, target) = (source.clone(), target.clone());
                return Err(ModelError::ZeroThreshold {
                    source_name,
                    target,
                });
            }
        }
        let overlaps = |it: &&Regulation| {
            let is_same = it.threshold() == threshold;
            let is_about_all_levels = it.threshold().is_none() || threshold.is_none();
            it.source() == source && (is_same || is_about_all_levels)
        };
        if let Some(existing) = self.regulations_of(target).find(overlaps) {
            return Err(ModelError::DuplicateRegulation {
                source_name: source.clone(),
                target: target.clone(),
                threshold: existing.threshold(),
            });
        }
        self.regulations.push(regulation);
        Ok(())
    }

    /// Removes the regulation that [`LogicalModel::find_regulation`] finds, and returns it.
    pub fn remove_regulation(
        &mut self,
        source: &VariableName,
        target: &VariableName,
        threshold: Option<Level>,
    ) -> Option<Regulation> {
        let index = self.regulation_index(source, target, threshold)?;
        Some(self.regulations.remove(index))
    }

    /// The annotations of the regulation that [`LogicalModel::find_regulation`] finds, for changing
    /// them.
    pub fn regulation_annotations_mut(
        &mut self,
        source: &VariableName,
        target: &VariableName,
        threshold: Option<Level>,
    ) -> Option<&mut Annotations> {
        let index = self.regulation_index(source, target, threshold)?;
        self.regulations
            .get_mut(index)
            .map(Regulation::annotations_mut)
    }

    /// The uninterpreted functions, in the order in which they were added.
    pub fn functions(&self) -> &[FunctionSymbol] {
        &self.functions
    }

    /// The uninterpreted function with the given name.
    pub fn find_function(&self, name: &FunctionName) -> Option<&FunctionSymbol> {
        self.functions.iter().find(|it| it.name() == name)
    }

    /// The annotations of the uninterpreted function with the given name, for changing them. Returns
    /// `None` when there is no such function.
    pub fn function_annotations_mut(&mut self, name: &FunctionName) -> Option<&mut Annotations> {
        self.functions
            .iter_mut()
            .find(|it| it.name() == name)
            .map(FunctionSymbol::annotations_mut)
    }

    /// Declares an uninterpreted function, which conditions can then use.
    ///
    /// This is also possible after the function is used. [`LogicalModel::validate`] reports the
    /// functions that are used without a declaration, or with other arguments.
    ///
    /// ```
    /// use biodivine_lib_io_logical::{
    ///     FunctionSymbol, LevelExpression, LogicalModel, UpdateFunction, Variable, function_name,
    ///     variable_name,
    /// };
    ///
    /// let a = variable_name!("a");
    /// let f = function_name!("f");
    /// let call = LevelExpression::call(f.clone(), []);
    /// let function = UpdateFunction::from_expression(call, 1).expect("valid");
    /// let mut variable = Variable::new(a.clone());
    /// variable.set_update_function(Some(function)).expect("valid");
    /// let mut model = LogicalModel::new();
    /// model.add_variable(variable).expect("a new name");
    ///
    /// let issues = model.validate().expect("not cancelled");
    /// assert_eq!(issues[0].code(), "unknown-function");
    ///
    /// model.add_function(FunctionSymbol::boolean(f, 0)).expect("a new name");
    /// assert_eq!(model.validate(), Ok(vec![]));
    /// assert!(!model.is_fully_specified());
    /// ```
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::DuplicateFunction`] when there already is a function with this name.
    pub fn add_function(&mut self, function: FunctionSymbol) -> Result<(), ModelError> {
        if self.find_function(function.name()).is_some() {
            let name = function.name().clone();
            return Err(ModelError::DuplicateFunction { name });
        }
        self.functions.push(function);
        Ok(())
    }

    /// Removes the declaration of an uninterpreted function, and returns it.
    ///
    /// The update functions are not changed. When they use the function, [`LogicalModel::validate`]
    /// reports it.
    pub fn remove_function(&mut self, name: &FunctionName) -> Option<FunctionSymbol> {
        let index = self.functions.iter().position(|it| it.name() == name)?;
        Some(self.functions.remove(index))
    }

    /// Whether all variables are [fully specified](Variable::is_fully_specified). The model is
    /// *partially specified* when some of them are not.
    ///
    /// Only the update functions are important. The result can also be `true` when the model declares
    /// uninterpreted functions, but does not use them.
    pub fn is_fully_specified(&self) -> bool {
        self.variables.iter().all(Variable::is_fully_specified)
    }

    /// Turns every *unknown constant* into an [input](Variable::is_input).
    ///
    /// An unknown constant is a variable that has no update function, and that nothing regulates
    /// (except for [inessential](Essentiality::Inessential) regulations). Such a variable tends to a
    /// level that is not known. As an input, it keeps the level that it has in the initial state.
    ///
    /// This changes the meaning of the model, but the long-term behavior for all possible constants is
    /// the same as the one for all initial levels of the input. It is useful for file formats and
    /// tools that support inputs, but not unknown functions. The opposite operation is
    /// [`LogicalModel::turn_inputs_into_unknown_constants`].
    ///
    /// # Example
    ///
    /// ```
    /// use biodivine_lib_io_logical::{LogicalModel, Variable, variable_name};
    ///
    /// let mut model = LogicalModel::new();
    /// model.add_variable(Variable::new(variable_name!("a"))).expect("a new name");
    /// assert!(!model.is_fully_specified());
    ///
    /// model.turn_unknown_constants_into_inputs();
    /// assert!(model.is_fully_specified() && model.variables()[0].is_input());
    /// ```
    pub fn turn_unknown_constants_into_inputs(&mut self) {
        let is_inessential = |it: &&Regulation| it.essentiality() == Essentiality::Inessential;
        let relevant = self.regulations.iter().filter(|it| !is_inessential(it));
        let regulated: HashSet<&VariableName> = relevant.map(Regulation::target).collect();
        let mut changed = HashSet::new();
        for variable in &mut self.variables {
            if variable.update_function().is_none() && !regulated.contains(variable.name()) {
                variable
                    .set_update_function(Some(variable.identity()))
                    .expect("the function selects only levels of the variable");
                changed.insert(variable.name());
            }
        }
        // An input depends on itself, so such a regulation cannot be inessential.
        self.regulations
            .retain(|it| it.source() != it.target() || !changed.contains(it.target()));
    }

    /// Turns every [input](Variable::is_input) into an *unknown constant*, which is a variable
    /// without an update function and without regulators.
    ///
    /// This is the opposite of [`LogicalModel::turn_unknown_constants_into_inputs`]. It is useful for
    /// tools that work with all possible update functions at once, because inputs are then not a part
    /// of the state. The regulations of the inputs are removed, unless they are
    /// [inessential](Essentiality::Inessential).
    pub fn turn_inputs_into_unknown_constants(&mut self) {
        let mut changed = HashSet::new();
        for variable in &mut self.variables {
            if variable.is_input() {
                variable
                    .set_update_function(None)
                    .expect("a missing function is always valid");
                changed.insert(variable.name());
            }
        }
        self.regulations.retain(|it| {
            it.essentiality() == Essentiality::Inessential || !changed.contains(it.target())
        });
    }
}
