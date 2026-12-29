use crate::conversion::log::Log;
use crate::logical_model::unique_names::UniqueNames;
use crate::{LogicalModel, Renaming, VariableName};
use std::collections::BTreeMap;

/// Changes `name` to a valid one: `_` replaces every character that cannot be a part of a name, and
/// is added to the start when this is not enough.
pub(crate) fn make_valid(name: &str, is_valid: fn(&str) -> bool) -> String {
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
    let (valid, invalid): (Vec<&str>, Vec<&str>) = names.partition(|name| is_valid(name));
    let mut unique = UniqueNames::new(valid);
    let mut changes = BTreeMap::new();
    for old in invalid {
        let name = VariableName::new(old).expect("names of variables are not empty");
        match renaming {
            Renaming::Forbid => {
                let message = "the format does not allow this name";
                log.error("invalid-name", Some(&name), message);
            }
            Renaming::Allow => {
                let new = unique.create(&make_valid(old, is_valid));
                log.report("renamed", Some(&name), format!("the new name is `{new}`"));
                let new = VariableName::new(new).expect("valid names are not empty");
                changes.insert(name, new);
            }
        }
    }
    if !changes.is_empty() {
        model
            .rename_variables(&changes)
            .expect("the new names are unique");
    }
}
