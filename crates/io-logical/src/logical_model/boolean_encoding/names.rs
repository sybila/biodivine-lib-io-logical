use crate::logical_model::unique_names::UniqueNames;
use crate::{FunctionName, FunctionSymbol, Level, LogicalModel, Variable, VariableName};
use std::collections::HashMap;

/// The names of the Boolean variables and functions that replace the multi-valued ones.
///
/// Each list has one name for each level above zero, in increasing order. The variables and
/// functions that keep their names are not here.
pub(super) struct Names<'a> {
    pub(super) variables: HashMap<&'a VariableName, Vec<VariableName>>,
    pub(super) functions: HashMap<&'a FunctionName, Vec<FunctionName>>,
}

impl<'a> Names<'a> {
    pub(super) fn new(model: &'a LogicalModel) -> Self {
        let mut unique = UniqueNames::new(model.variables().iter().map(|it| it.name().as_str()));
        let is_multi_valued = |it: &&Variable| it.max_level() > Level::ONE;
        let mut variables = HashMap::new();
        for variable in model.variables().iter().filter(is_multi_valued) {
            let names = create(&mut unique, variable.name().as_str(), variable.max_level());
            let names = names.map(|it| VariableName::new(it).expect("the name is not empty"));
            variables.insert(variable.name(), names.collect());
        }
        let mut unique = UniqueNames::new(model.functions().iter().map(|it| it.name().as_str()));
        let is_multi_valued = |it: &&FunctionSymbol| it.max_level() > Level::ONE;
        let mut functions = HashMap::new();
        for function in model.functions().iter().filter(is_multi_valued) {
            let names = create(&mut unique, function.name().as_str(), function.max_level());
            let names = names.map(|it| FunctionName::new(it).expect("the name is not empty"));
            functions.insert(function.name(), names.collect());
        }
        Self {
            variables,
            functions,
        }
    }
}

fn create(unique: &mut UniqueNames, name: &str, max_level: Level) -> impl Iterator<Item = String> {
    let levels = max_level.up_from_one();
    levels.map(move |level| unique.create(&format!("{name}_b{level}")))
}
