use crate::conversion::log::Log;
use crate::logical_model::unique_names::UniqueNames;
use crate::{FunctionName, LogicalModel, Renaming, VariableName};
use std::collections::{BTreeMap, HashSet};

/// Changes `name` to a valid one: `_` replaces every character that cannot be a part of a name, and
/// is added to the start when this is not enough.
fn make_valid(name: &str, is_valid: fn(&str) -> bool) -> String {
    let replace = |c: char| if is_valid(&format!("a{c}")) { c } else { '_' };
    let replaced: String = name.chars().map(replace).collect();
    if is_valid(&replaced) {
        replaced
    } else {
        format!("_{replaced}")
    }
}

/// Keeps the names that [`rename_variables`] would change as display names, for formats that have
/// them. A variable that already has a display name keeps it.
pub(crate) fn keep_as_display_names(model: &mut LogicalModel, is_valid: fn(&str) -> bool) {
    for variable in &mut model.variables {
        let name = variable.name().as_str();
        if variable.display_name().is_none() && !is_valid(name) {
            let name = name.to_owned();
            variable.set_display_name(Some(name));
        }
    }
}

/// Chooses a new name for each name that is not valid. The new names are different from all names of
/// the list, and from the `reserved` ones.
fn choose_names<'a>(
    names: impl Iterator<Item = &'a str>,
    reserved: &[&'a str],
    is_valid: fn(&str) -> bool,
) -> Vec<(&'a str, String)> {
    let is_reserved: HashSet<&str> = reserved.iter().copied().collect();
    let is_free = |name: &&str| is_valid(name) && !is_reserved.contains(name);
    let (valid, invalid): (Vec<&str>, Vec<&str>) = names.partition(is_free);
    let mut unique = UniqueNames::new(valid.into_iter().chain(reserved.iter().copied()));
    let choose = |name| (name, unique.create(&make_valid(name, is_valid)));
    invalid.into_iter().map(choose).collect()
}

/// Changes the names of variables that are not valid in the target format, or reports them as
/// errors when the options do not allow it.
///
/// A name that consists of `_`, letters `a-z` and digits, and starts with `_` must be valid.
pub(crate) fn rename_variables(
    model: &mut LogicalModel,
    renaming: Renaming,
    is_valid: fn(&str) -> bool,
    log: &mut Log,
) {
    let names = model.variables().iter().map(|it| it.name().as_str());
    let mut changes = BTreeMap::new();
    for (old, new) in choose_names(names, &[], is_valid) {
        let old = VariableName::new(old).expect("names of variables are not empty");
        match renaming {
            Renaming::Forbid => {
                let message = "the format does not allow this name";
                log.error("invalid-name", Some(&old), message);
            }
            Renaming::Allow => {
                log.report("renamed", Some(&old), format!("the new name is `{new}`"));
                let new = VariableName::new(new).expect("valid names are not empty");
                changes.insert(old, new);
            }
        }
    }
    if !changes.is_empty() {
        let result = model.rename_variables(&changes);
        result.expect("the new names are unique");
    }
}

/// The same as [`rename_variables`], but for uninterpreted functions. Their names must also be
/// different from the names of variables.
pub(crate) fn rename_functions(
    model: &mut LogicalModel,
    renaming: Renaming,
    is_valid: fn(&str) -> bool,
    log: &mut Log,
) {
    let names = model.functions().iter().map(|it| it.name().as_str());
    let variables = model.variables().iter().map(|it| it.name().as_str());
    let variables: Vec<&str> = variables.collect();
    let mut changes = BTreeMap::new();
    for (old, new) in choose_names(names, &variables, is_valid) {
        match renaming {
            Renaming::Forbid => {
                let message = format!(
                    "the format does not allow the name `{old}` of an uninterpreted function, or \
                     it is also the name of a variable"
                );
                log.error("invalid-name", None, message);
            }
            Renaming::Allow => {
                let message =
                    format!("the new name of the uninterpreted function `{old}` is `{new}`");
                log.report("function-renamed", None, message);
                let [old, new] = [old, &new]
                    .map(|it| FunctionName::new(it).expect("names of functions are not empty"));
                changes.insert(old, new);
            }
        }
    }
    if !changes.is_empty() {
        let result = model.rename_functions(&changes);
        result.expect("the new names are unique");
    }
}
