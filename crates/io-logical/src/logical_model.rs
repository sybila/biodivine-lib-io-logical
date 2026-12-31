mod boolean_encoding;
pub(crate) mod declarations;
pub(crate) mod disjoint_terms;
pub(crate) mod state_set;
pub(crate) mod unique_names;
mod unknown_functions;
pub(crate) mod validation;

pub use self::validation::ValidationIssue;

use crate::{
    Annotations, Essentiality, FunctionName, FunctionSymbol, Level, LevelExpression, ModelError,
    ModelHistory, Regulation, UpdateFunction, Variable, VariableName,
};
use std::collections::{BTreeMap, HashSet};

/// A network of variables that regulate each other.
///
/// The model has a list of [`Variable`]s, each with its levels and its [`UpdateFunction`], and a list
/// of [`Regulation`]s. When update functions use uninterpreted functions, the model has a
/// [`FunctionSymbol`] for each of them. All lists keep the order in which their items were added. The
/// model as a whole can have a name, a [`ModelHistory`] and [`Annotations`].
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
    // The conversions add many items at once, and their names are already unique.
    pub(crate) variables: Vec<Variable>,
    pub(crate) regulations: Vec<Regulation>,
    pub(crate) functions: Vec<FunctionSymbol>,
    history: ModelHistory,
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

    /// Who created the model, and when.
    pub fn history(&self) -> &ModelHistory {
        &self.history
    }

    /// Who created the model, and when, for changing it.
    pub fn history_mut(&mut self) -> &mut ModelHistory {
        &mut self.history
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

    fn find_variable_mut(&mut self, name: &VariableName) -> Result<&mut Variable, ModelError> {
        self.variables
            .iter_mut()
            .find(|it| it.name() == name)
            .ok_or_else(|| ModelError::UnknownVariable { name: name.clone() })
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
            variable.map_conditions(|condition| condition.rename(&rename, &FunctionName::clone));
        }
        for regulation in &mut self.regulations {
            regulation.rename(rename);
        }
        Ok(())
    }

    /// Sets or removes the display name of a variable.
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::UnknownVariable`] when there is no such variable.
    pub fn set_display_name(
        &mut self,
        name: &VariableName,
        display_name: Option<String>,
    ) -> Result<(), ModelError> {
        self.find_variable_mut(name)?.set_display_name(display_name);
        Ok(())
    }

    /// Sets the highest level of a variable.
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::UnknownVariable`] when there is no such variable, and
    /// [`ModelError::LevelTooHigh`] when the initial level or a level of the update function is
    /// higher, or when the level is higher than [`Variable::HIGHEST_MAX_LEVEL`].
    pub fn set_max_level(
        &mut self,
        name: &VariableName,
        max_level: impl Into<Level>,
    ) -> Result<(), ModelError> {
        self.find_variable_mut(name)?.set_max_level(max_level)
    }

    /// Sets or removes the initial level of a variable.
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::UnknownVariable`] when there is no such variable, and
    /// [`ModelError::LevelTooHigh`] when the level is higher than the maximum level.
    pub fn set_initial_level(
        &mut self,
        name: &VariableName,
        initial_level: Option<Level>,
    ) -> Result<(), ModelError> {
        self.find_variable_mut(name)?
            .set_initial_level(initial_level)
    }

    /// The annotations of the variable with the given name, for changing them. Returns `None` when
    /// there is no such variable.
    pub fn variable_annotations_mut(&mut self, name: &VariableName) -> Option<&mut Annotations> {
        let variable = self.find_variable_mut(name).ok()?;
        Some(variable.annotations_mut())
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
        self.find_variable_mut(name)?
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

    /// The regulation with the given source and target. There is at most one.
    pub fn find_regulation(
        &self,
        source: &VariableName,
        target: &VariableName,
    ) -> Option<&Regulation> {
        let index = self.regulation_index(source, target)?;
        self.regulations.get(index)
    }

    fn regulation_index(&self, source: &VariableName, target: &VariableName) -> Option<usize> {
        let mut regulations = self.regulations.iter();
        regulations.position(|it| it.source() == source && it.target() == target)
    }

    /// Adds a regulation to the end of the list.
    ///
    /// There is at most one regulation with the same source and target. When the effect is positive in
    /// some states and negative in others, use [`Sign::Dual`](crate::Sign::Dual).
    ///
    /// # Errors
    ///
    /// - [`ModelError::UnknownVariable`] when the source or the target is not in the model.
    /// - [`ModelError::DuplicateRegulation`] when there already is a regulation with this source and
    ///   target.
    pub fn add_regulation(&mut self, regulation: Regulation) -> Result<(), ModelError> {
        let (source, target) = (regulation.source(), regulation.target());
        self.check_variable(source)?;
        self.check_variable(target)?;
        if self.find_regulation(source, target).is_some() {
            return Err(ModelError::DuplicateRegulation {
                source_name: source.clone(),
                target: target.clone(),
            });
        }
        self.regulations.push(regulation);
        Ok(())
    }

    /// Removes the regulation with the given source and target, and returns it.
    pub fn remove_regulation(
        &mut self,
        source: &VariableName,
        target: &VariableName,
    ) -> Option<Regulation> {
        let index = self.regulation_index(source, target)?;
        Some(self.regulations.remove(index))
    }

    /// The annotations of the regulation with the given source and target, for changing them.
    pub fn regulation_annotations_mut(
        &mut self,
        source: &VariableName,
        target: &VariableName,
    ) -> Option<&mut Annotations> {
        let index = self.regulation_index(source, target)?;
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

    /// Changes the names of uninterpreted functions, in the whole model. `names` gives the new name
    /// for each old one; the other names stay.
    ///
    /// All names are changed at once, so two functions can also exchange their names.
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::DuplicateFunction`] when two functions would have the same name. The
    /// model is not changed in this case.
    pub fn rename_functions(
        &mut self,
        names: &BTreeMap<FunctionName, FunctionName>,
    ) -> Result<(), ModelError> {
        let rename = |name: &FunctionName| names.get(name).unwrap_or(name).clone();
        let mut used = HashSet::new();
        for function in &self.functions {
            let name = rename(function.name());
            if !used.insert(name.clone()) {
                return Err(ModelError::DuplicateFunction { name });
            }
        }
        for function in &mut self.functions {
            function.set_name(rename(function.name()));
        }
        for variable in &mut self.variables {
            variable.map_conditions(|condition| condition.rename(&VariableName::clone, &rename));
        }
        Ok(())
    }

    /// The names of all uninterpreted functions that are used.
    pub(crate) fn used_functions(&self) -> HashSet<&FunctionName> {
        let mut result = HashSet::new();
        for function in self.variables.iter().filter_map(Variable::update_function) {
            function.visit(&mut |expression| {
                if let LevelExpression::Call { function, .. } = expression {
                    result.insert(function);
                }
            });
        }
        result
    }

    /// Removes the uninterpreted functions that are declared, but not used.
    pub(crate) fn remove_unused_functions(&mut self) {
        let used = self.used_functions();
        let is_used: Vec<bool> = self
            .functions
            .iter()
            .map(|it| used.contains(it.name()))
            .collect();
        let mut is_used = is_used.into_iter();
        self.functions.retain(|_| is_used.next() == Some(true));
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
