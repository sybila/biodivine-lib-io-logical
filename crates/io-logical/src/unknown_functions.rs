use crate::unique_names::UniqueNames;
use crate::{
    Condition, Essentiality, FunctionSymbol, Level, LevelExpression, LogicalModel, Regulation,
    UpdateFunction, VariableName,
};
use std::collections::{BTreeSet, HashMap};

impl LogicalModel {
    /// Gives every variable that has regulations but no update function a function that uses a new
    /// [`FunctionSymbol`].
    ///
    /// Such a variable depends on its regulators in an unknown way. The new function says the same
    /// explicitly, so other operations can work with its arguments and its result. For a variable `x`,
    /// the function symbol is `f_x` (or `f_x_2`, ..., if this name is already used), and `x` always
    /// tends to the value of `f_x`. Its arguments are the regulators:
    ///
    /// - Normally, the argument is the level of the regulator.
    /// - When all regulations of a regulator have a threshold, there is one argument for each
    ///   threshold `t`: the condition that the level is at least `t`. If there is a threshold for every
    ///   level, this is the same as the level itself, which is then the only argument.
    /// - A regulator is left out when all of its regulations are
    ///   [inessential](Essentiality::Inessential).
    ///
    /// The regulations are not changed. Their other requirements still apply to the function. Inputs
    /// are not changed either, because their level is not given by a function.
    ///
    /// # Example
    ///
    /// ```
    /// use biodivine_lib_io_logical::{Level, LogicalModel, Regulation, Variable, VariableName};
    ///
    /// let [a, x] = ["a", "x"].map(|name| VariableName::new(name).expect("not empty"));
    /// let mut model = LogicalModel::new();
    /// for name in [&a, &x] {
    ///     let mut variable = Variable::new(name.clone());
    ///     variable.set_max_level(Level::new(2)).expect("valid");
    ///     model.add_variable(variable).expect("a new name");
    /// }
    /// model.add_regulation(Regulation::new(a, x)).expect("both variables exist");
    ///
    /// model.turn_unknown_functions_into_symbols();
    /// let [function] = model.functions() else { panic!("there is one unknown function") };
    /// assert_eq!(function.name(), "f_x");
    /// assert_eq!(function.argument_levels(), [Level::new(2)]);
    /// assert_eq!(function.max_level(), Level::new(2));
    /// ```
    pub fn turn_unknown_functions_into_symbols(&mut self) {
        self.turn_into_symbols(false);
    }

    /// The same as [`LogicalModel::turn_unknown_functions_into_symbols`]. When `keep_boolean` is set,
    /// the variables that are Boolean and have only Boolean regulators are not changed.
    pub(crate) fn turn_into_symbols(&mut self, keep_boolean: bool) {
        let mut regulations: HashMap<&VariableName, Vec<&Regulation>> = HashMap::new();
        for regulation in &self.regulations {
            let of_target = regulations.entry(regulation.target()).or_default();
            of_target.push(regulation);
        }
        let levels = self.variables.iter().map(|it| (it.name(), it.max_level()));
        let max_levels: HashMap<&VariableName, Level> = levels.collect();
        let variables = self.variables.iter().map(|it| it.name().as_str());
        let functions = self.functions.iter().map(FunctionSymbol::name);
        let mut names = UniqueNames::new(variables.chain(functions));

        let mut changes = Vec::new();
        for (index, variable) in self.variables.iter().enumerate() {
            let Some(regulations) = regulations.get(variable.name()) else {
                continue;
            };
            if variable.update_function().is_some() {
                continue;
            }
            let is_boolean = |name| max_levels.get(name).is_none_or(|it| *it <= Level::ONE);
            let mut related = regulations.iter().map(|it| it.source());
            if keep_boolean && is_boolean(variable.name()) && related.all(is_boolean) {
                continue;
            }
            let arguments = create_arguments(regulations, &max_levels);
            let (arguments, levels): (Vec<_>, Vec<_>) = arguments.into_iter().unzip();
            let name = names.create(&format!("f_{}", variable.name()));
            let call = LevelExpression::call(&name, arguments);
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
