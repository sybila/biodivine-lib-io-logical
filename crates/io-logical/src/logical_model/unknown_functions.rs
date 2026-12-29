use crate::logical_model::declarations::Declarations;
use crate::logical_model::unique_names::UniqueNames;
use crate::{
    Essentiality, FunctionName, FunctionSymbol, Level, LevelExpression, LogicalModel, Regulation,
    UpdateFunction, Variable, VariableName,
};
use std::collections::HashMap;

impl LogicalModel {
    /// Gives every variable without an update function a function that uses a new [`FunctionSymbol`].
    ///
    /// Such a variable depends on its regulators in an unknown way. The new function says the same
    /// explicitly, so other operations can work with its arguments and its result. For a variable `x`,
    /// the function symbol is `f_x` (or `f_x_2`, ..., if this name is already used), and `x` always
    /// tends to the value of `f_x`.
    ///
    /// The arguments are the levels of the regulators. [Inessential](Essentiality::Inessential)
    /// regulations have no effect, so they are skipped. If a variable has no other regulations, the
    /// function has no arguments. It is then an unknown constant.
    ///
    /// The regulations are not changed, and their other requirements still apply to the function.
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
        self.turn_into_symbols(|_| true);
    }

    /// The same as [`LogicalModel::turn_unknown_functions_into_symbols`], but only for some variables.
    pub(crate) fn turn_into_symbols(&mut self, is_selected: impl Fn(&Variable) -> bool) {
        let mut regulations: HashMap<&VariableName, Vec<&Regulation>> = HashMap::new();
        for regulation in &self.regulations {
            let of_target = regulations.entry(regulation.target()).or_default();
            of_target.push(regulation);
        }
        let declarations = Declarations::new(self);
        // Some formats do not distinguish the names of variables and functions, so the new names are
        // different from both.
        let variables = self.variables.iter().map(|it| it.name().as_str());
        let functions = self.functions.iter().map(|it| it.name().as_str());
        let mut names = UniqueNames::new(variables.chain(functions));

        let mut changes = Vec::new();
        for (index, variable) in self.variables.iter().enumerate() {
            if variable.update_function().is_some() || !is_selected(variable) {
                continue;
            }
            let regulations = regulations.get(variable.name());
            let regulations = regulations.map_or(&[][..], Vec::as_slice);
            let arguments = create_arguments(regulations, &declarations);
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
    declarations: &Declarations<'_>,
) -> Vec<(LevelExpression, Level)> {
    let is_inessential = |it: &&&Regulation| it.essentiality() == Essentiality::Inessential;
    let relevant = regulations.iter().filter(|it| !is_inessential(it));
    let create = |regulation: &&Regulation| {
        let source = regulation.source();
        let max_level = declarations.level_of_variable(source);
        let max_level = max_level.expect("regulations use variables of the model");
        (source.clone().into(), max_level)
    };
    relevant.map(create).collect()
}
