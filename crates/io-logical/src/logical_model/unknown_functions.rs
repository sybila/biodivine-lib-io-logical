use crate::logical_model::unique_names::UniqueNames;
use crate::{
    Condition, Essentiality, FunctionName, FunctionSymbol, Level, LevelExpression, LogicalModel,
    Regulation, UpdateFunction, VariableName,
};
use std::collections::{BTreeSet, HashMap};

impl LogicalModel {
    /// Gives every variable without an update function a function that uses a new [`FunctionSymbol`].
    ///
    /// Such a variable depends on its regulators in an unknown way. The new function says the same
    /// explicitly, so other operations can work with its arguments and its result. For a variable `x`,
    /// the function symbol is `f_x` (or `f_x_2`, ..., if this name is already used), and `x` always
    /// tends to the value of `f_x`. The regulations are not changed, and their other requirements still
    /// apply to the function.
    ///
    /// # Arguments
    ///
    /// The arguments contain what the function can know about each regulator. This depends on the
    /// thresholds of its regulations:
    ///
    /// - A regulation without a threshold says that every level can have a different effect. The
    ///   argument is then the level of the regulator, even if other regulations have a threshold.
    /// - A regulation with the threshold `t` only says that there can be a difference between the
    ///   levels below `t` and the other ones. If all regulations of a regulator have a threshold, the
    ///   function must not distinguish any other levels. There is then one argument for each threshold:
    ///   the condition that the level is at least `t`.
    /// - If there is a threshold for every level above 0, the function can distinguish all levels, so
    ///   the only argument is again the level of the regulator.
    /// - [Inessential](Essentiality::Inessential) regulations have no effect, so they are skipped. If a
    ///   variable has no other regulations, the function has no arguments. It is then an unknown
    ///   constant.
    ///
    /// For example, these are the possible functions of a variable `x` with a single regulator `a`,
    /// which has the levels 0 to 3:
    ///
    /// | thresholds of the regulations | function | levels of `a` that can have different effects |
    /// | --- | --- | --- |
    /// | none | `f_x(a)` | 0, 1, 2, 3 |
    /// | 2 | `f_x(a >= 2)` | 0-1, 2-3 |
    /// | 1 and 3 | `f_x(a >= 1, a >= 3)` | 0, 1-2, 3 |
    /// | 1, 2 and 3 | `f_x(a)` | 0, 1, 2, 3 |
    /// | 2, and another regulation without a threshold | `f_x(a)` | 0, 1, 2, 3 |
    /// | 1, and an inessential regulation with 3 | `f_x(a >= 1)` | 0, 1-3 |
    ///
    /// # Example
    ///
    /// ```
    /// use biodivine_lib_io_logical::{Level, LogicalModel, Regulation, Variable, variable_name};
    ///
    /// let [a, x] = [variable_name!("a"), variable_name!("x")];
    /// let mut model = LogicalModel::new();
    /// for name in [&a, &x] {
    ///     let mut variable = Variable::new(name.clone());
    ///     variable.set_max_level(2).expect("valid");
    ///     model.add_variable(variable).expect("a new name");
    /// }
    /// model.add_regulation(Regulation::new(a, x)).expect("both variables exist");
    ///
    /// model.turn_unknown_functions_into_symbols();
    /// let [constant, function] = model.functions() else { panic!("there are two functions") };
    /// assert_eq!((constant.name().as_str(), constant.arity()), ("f_a", 0));
    /// assert_eq!(function.name().as_str(), "f_x");
    /// assert_eq!(function.argument_levels(), [Level::new(2)]);
    /// assert_eq!(function.max_level(), Level::new(2));
    /// ```
    pub fn turn_unknown_functions_into_symbols(&mut self) {
        let mut regulations: HashMap<&VariableName, Vec<&Regulation>> = HashMap::new();
        for regulation in &self.regulations {
            let of_target = regulations.entry(regulation.target()).or_default();
            of_target.push(regulation);
        }
        let levels = self.variables.iter().map(|it| (it.name(), it.max_level()));
        let max_levels: HashMap<&VariableName, Level> = levels.collect();
        let variables = self.variables.iter().map(|it| it.name().as_str());
        let functions = self.functions.iter().map(|it| it.name().as_str());
        let mut names = UniqueNames::new(variables.chain(functions));

        let mut changes = Vec::new();
        for (index, variable) in self.variables.iter().enumerate() {
            if variable.update_function().is_some() {
                continue;
            }
            let regulations = regulations.get(variable.name());
            let regulations = regulations.map_or(&[][..], Vec::as_slice);
            let arguments = create_arguments(regulations, &max_levels);
            let (arguments, levels): (Vec<_>, Vec<_>) = arguments.into_iter().unzip();
            let name = names.create(&format!("f_{}", variable.name()));
            let name = FunctionName::new(name).expect("the name is not empty");
            let call = LevelExpression::call(name.clone(), arguments);
            let symbol = FunctionSymbol::new(name, levels, variable.max_level());
            let function = UpdateFunction::from_expression(call, variable.max_level());
            let valid = "the level of the variable is valid";
            changes.push((index, symbol.expect(valid), function.expect(valid)));
        }
        for (index, symbol, function) in changes {
            self.functions.push(symbol);
            self.variables[index]
                .set_update_function(Some(function))
                .expect("the function selects only levels of the variable");
        }
    }
}

/// The arguments of the function for a variable with the given regulations, with their highest
/// levels.
fn create_arguments(
    regulations: &[&Regulation],
    max_levels: &HashMap<&VariableName, Level>,
) -> Vec<(LevelExpression, Level)> {
    let mut sources = Vec::new();
    let mut thresholds: HashMap<&VariableName, Vec<Option<Level>>> = HashMap::new();
    for regulation in regulations {
        if regulation.essentiality() == Essentiality::Inessential {
            continue;
        }
        let of_source = thresholds.entry(regulation.source()).or_default();
        if of_source.is_empty() {
            sources.push(regulation.source());
        }
        of_source.push(regulation.effective_threshold());
    }
    let mut arguments = Vec::new();
    for source in sources {
        // The source can be missing when the model is not valid.
        let max_level = max_levels.get(source).copied().unwrap_or(Level::ONE);
        let thresholds: Option<BTreeSet<Level>> = thresholds[source].iter().copied().collect();
        match thresholds {
            Some(thresholds) if !max_level.up_from_one().all(|it| thresholds.contains(&it)) => {
                let create = |level| (Condition::at_least(source, level).into(), Level::ONE);
                arguments.extend(thresholds.into_iter().map(create));
            }
            _ => arguments.push((source.clone().into(), max_level)),
        }
    }
    arguments
}
