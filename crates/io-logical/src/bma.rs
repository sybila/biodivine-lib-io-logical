//! Conversions between [`LogicalModel`] and the format of the BioModelAnalyzer (BMA), which is
//! supported by the crate `biodivine-lib-io-bma`.
//!
//! # Example
//!
//! In this model, `b` has the levels 0 to 2, and its update function is a number that depends on
//! the levels of `a` and `b`. The conversion describes it with conditions.
//!
//! ```
//! use biodivine_lib_io_bma::BmaModel;
//! use biodivine_lib_io_logical::{ConversionOptions, VariableName, bma, bnet};
//!
//! let file = r#"{"Model": {
//!     "Variables": [
//!         {"Id": 1, "Name": "a", "RangeFrom": 0, "RangeTo": 1, "Formula": "var(1)"},
//!         {"Id": 2, "Name": "b", "RangeFrom": 0, "RangeTo": 2, "Formula": "var(1) - var(2)"}
//!     ],
//!     "Relationships": [
//!         {"Id": 1, "FromVariable": 1, "ToVariable": 1, "Type": "Activator"},
//!         {"Id": 2, "FromVariable": 1, "ToVariable": 2, "Type": "Activator"},
//!         {"Id": 3, "FromVariable": 2, "ToVariable": 2, "Type": "Inhibitor"}
//!     ]
//! }}"#;
//! let file = BmaModel::from_json_string(file).expect("valid");
//! let model = bma::to_logical(&file).expect("the functions are small").into_value();
//!
//! // Level 2 is selected for `a >= 1 & !(b >= 1)`, and level 1 for `a >= 1 & !(b >= 2)`.
//! let b = model.find_variable(&VariableName::new("b").expect("not empty")).expect("it exists");
//! assert_eq!(b.update_function().expect("it has a function").terms().len(), 2);
//!
//! let options = ConversionOptions::default();
//! let written = bma::from_logical(&model, &options).expect("all functions are known");
//! let network = written.value().network();
//! assert_eq!(network.relationships(), file.network().relationships());
//! assert_eq!(network.variables()[0].formula_string(), "var(1)");
//! ```
//!
//! # Levels and steps
//!
//! In both models, an update function gives the level that the variable tends to. BMA changes the
//! level of a variable by at most one in each step, and it updates all variables at the same time.
//! The common model does not describe this (see [the crate documentation](crate)), so it is not a
//! part of the conversion. A tool that lets a variable jump to the selected level can therefore
//! show a different behavior for variables with more than two levels.
//!
//! # From BMA
//!
//! - The update functions of the format are arithmetic: the levels of the regulators are scaled to
//!   the range of the variable, and the result is rounded and limited to this range. The conversion
//!   finds the conditions under which the result reaches each level, so the functions select the
//!   same levels. The minimum, the maximum and `1 - x` become "and", "or" and "not".
//! - A variable without an update function has the default one of BMA: the average of the activators
//!   minus the average of the inhibitors. Without activators, this is a constant, so there are no
//!   inputs. A function that keeps the level is an update function as well;
//!   [`LogicalModel::turn_identities_into_inputs`] can remove it.
//! - The levels of the common model start at zero, so other ranges are shifted. A variable with a
//!   single level has the maximum level 0 and a constant update function.
//! - Names in the format can be empty or repeated, because each variable also has a number (its id).
//!   Such names are changed. A repeated name is kept as the display name.
//! - An activator and an inhibitor with the same variables are one regulation with [`Sign::Dual`].
//! - The descriptions of the variables and of the model are notes.
//!
//! # To BMA
//!
//! - An update function is written as the highest level whose condition holds, and a condition is a
//!   number that is 0 or 1. When all variables are Boolean, `min(var(1), 1 - var(2))` means that the
//!   first variable is active and the second one is not. When the ranges are different, the function
//!   also reverses the scaling of the levels, as in `min(2 * var(3), 1)`.
//! - The update function of an input keeps its level, and the input is its own activator.
//! - The format has only activators and inhibitors. A regulation with [`Sign::Dual`] is written as
//!   both. An unrestricted sign is replaced by the one that follows from the form of the update function.
//!   When the function does not use the variable, it is written as an activator.
//! - BMA needs a relationship for every variable that an update function uses, so the missing ones
//!   are added in the same way.
//! - The notes of a variable or of the model are written as one description.
//! - BMA does not show models without a layout, so the variables are placed in a grid inside one
//!   container.
//!
//! # Codes
//!
//! | code | kind | meaning |
//! | --- | --- | --- |
//! | `annotations-dropped` | report | the format has only notes, but no other annotations |
//! | `display-names-dropped` | report | the format has one name for each variable |
//! | `essentiality-dropped` | report | the format does not say if a regulation is essential |
//! | `functions-dropped` | report | the format cannot declare an uninterpreted function that is not used |
//! | `initial-levels-dropped` | report | the format has no initial levels |
//! | `input-as-identity` | report | the update function of an input keeps its level |
//! | `layout-dropped` | report | the common model has no layout |
//! | `metadata-dropped` | report | the common model has no other data of the file |
//! | `model-name-dropped` | report | the common model has no name of the whole model |
//! | `range-shifted` | report | the levels of a variable do not start at zero |
//! | `regulations-added` | report | an update function uses variables without a regulation |
//! | `regulations-merged` | report | several regulations have the same source and target |
//! | `renamed` | report | a name is empty or repeated |
//! | `sign-changed` | report | the sign of a regulation is not known |
//! | `thresholds-dropped` | report | the format has no thresholds of regulations |
//! | `duplicate-variable` | error | several variables have the same id |
//! | `evaluation-failed` | error | an update function has no value, for example because it divides by zero |
//! | `function-not-expressible` | error | the format has no uninterpreted functions |
//! | `function-too-large` | error | the conditions or the arithmetic for an update function are too large |
//! | `invalid-function` | error | the text of an update function is not valid |
//! | `invalid-range` | error | the lowest level of a variable is higher than the highest one |
//! | `missing-update-function` | error | a variable is regulated, but has no update function |
//! | `too-many-levels` | error | the range of a variable is larger than [`Variable::HIGHEST_MAX_LEVEL`] |
//! | `unknown-variable` | error | an update function or a relationship uses an id that does not exist |
//!
//! The errors of [`ValidationIssue`](crate::ValidationIssue) are also possible.

mod reader;
mod writer;

use crate::bma::reader::{Problem, Reader, Steps};
use crate::bma::writer::Writer;
use crate::conversion::boolean::{Expansion, TooLarge, require_functions};
use crate::conversion::log::Log;
use crate::conversion::names::UniqueNames;
use crate::conversion::regulations::{add_missing_regulations, merge_regulations};
use crate::{
    Condition, Conversion, ConversionError, ConversionOptions, Essentiality, Level, LogicalModel,
    Regulation, Sign, Term, UpdateFunction, Variable, VariableName,
};
use biodivine_lib_io_bma::update_function::BmaUpdateFunction;
use biodivine_lib_io_bma::{
    BmaLayout, BmaLayoutContainer, BmaLayoutVariable, BmaModel, BmaNetwork, BmaRelationship,
    BmaVariable, Decimal, Formula, RelationshipType, VariableType,
};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Converts a BMA model to the common model. See the [module](self) for the details.
///
/// # Errors
///
/// Returns a [`ConversionError`] when the model has errors, or when an update function is too large.
pub fn to_logical(model: &BmaModel) -> Result<Conversion<LogicalModel>, ConversionError> {
    let mut log = Log::default();
    let network = model.network();
    let names = read_names(network, &mut log);
    let mut variables = HashMap::new();
    for (variable, name) in network.variables().iter().zip(&names) {
        if variables
            .insert(variable.id(), (variable, name.clone()))
            .is_some()
        {
            let message = format!("another variable also has the id {}", variable.id());
            log.error("duplicate-variable", Some(name), message);
        }
        check_range(variable, name, &mut log);
    }
    let functions = find_functions(network);
    for (function, name) in functions.iter().zip(&names) {
        match function {
            Ok(function) => {
                for id in function.collect_variables() {
                    if !variables.contains_key(&id) {
                        let message =
                            format!("the update function uses the id {id}, which does not exist");
                        log.error("unknown-variable", Some(name), message);
                    }
                }
            }
            Err(message) => log.error("invalid-function", Some(name), message),
        }
    }
    let regulations = read_regulations(network, &variables, &mut log);
    log.check()?;

    let mut result = LogicalModel::new();
    result.regulations = merge_regulations(&regulations, &mut log);
    let mut descriptions = HashMap::new();
    for entry in model.layout().variables() {
        descriptions
            .entry(entry.id())
            .or_insert(entry.description());
    }
    let mut reader = Reader {
        variables,
        expansion: Expansion::new(),
    };
    for ((source, name), function) in network.variables().iter().zip(&names).zip(functions) {
        let mut variable = Variable::new(name.clone());
        let (low, high) = source.range();
        variable
            .set_max_level(Level::new(high - low))
            .expect("the range was checked");
        if low > 0 {
            let message = format!("the levels {low} to {high} become 0 to {}", high - low);
            log.report("range-shifted", Some(name), message);
        }
        if source.name() != name.as_str() && !source.name().is_empty() {
            variable.set_display_name(Some(source.name().to_owned()));
        }
        if let Some(description) = descriptions.get(&source.id()) {
            read_description(description, variable.annotations_mut());
        }
        match reader.read(&function.expect("errors were reported"), source) {
            Ok(steps) => variable
                .set_update_function(Some(create_function(steps, low)))
                .expect("the results are in the range"),
            Err(Problem::TooLarge) => {
                log.error(TooLarge::CODE, Some(name), TooLarge::MESSAGE);
            }
            Err(Problem::Evaluation(error)) => {
                log.error("evaluation-failed", Some(name), error.to_string());
            }
        }
        result.variables.push(variable);
    }

    let layout = model.layout();
    read_description(layout.description(), result.annotations_mut());
    let elements = layout.variables().len()
        + layout.containers().len()
        + usize::from(layout.zoom_level().is_some())
        + usize::from(layout.pan().is_some());
    log.dropped("layout-dropped", elements, "layout element");
    log.dropped("metadata-dropped", model.metadata().len(), "metadata field");
    let has_name = usize::from(!network.name().is_empty());
    log.dropped("model-name-dropped", has_name, "name of the model");
    log.finish(result)
}

/// Chooses a unique name for each variable, in the order of the network.
fn read_names(network: &BmaNetwork, log: &mut Log) -> Vec<VariableName> {
    let mut original = HashSet::new();
    let mut unique = UniqueNames::new(network.variables().iter().map(BmaVariable::name));
    let mut names = Vec::new();
    for variable in network.variables() {
        let old = variable.name();
        if !old.is_empty() && original.insert(old) {
            names.push(VariableName::new(old).expect("it is not empty"));
            continue;
        }
        let (new, reason) = if old.is_empty() {
            let id = variable.id();
            let new = unique.create(&format!("var_{id}"));
            (new, format!("the variable with the id {id} has no name"))
        } else {
            let reason = format!("another variable also has the name `{old}`");
            (unique.create(old), reason)
        };
        let message = format!("{reason}, so the new name is `{new}`");
        let new = VariableName::new(new).expect("it is not empty");
        log.report("renamed", Some(&new), message);
        names.push(new);
    }
    names
}

fn check_range(variable: &BmaVariable, name: &VariableName, log: &mut Log) {
    let (low, high) = variable.range();
    let limit = Variable::HIGHEST_MAX_LEVEL.value();
    if low > high {
        let message = format!("the lowest level {low} is higher than the highest level {high}");
        log.error("invalid-range", Some(name), message);
    } else if high - low > limit {
        let message = format!("the range from {low} to {high} has more than {limit} steps");
        log.error("too-many-levels", Some(name), message);
    }
}

/// The update function of each variable, or a message when it is not valid.
fn find_functions(network: &BmaNetwork) -> Vec<Result<BmaUpdateFunction, String>> {
    let mut relationships: HashMap<u32, Vec<BmaRelationship>> = HashMap::new();
    for relationship in network.relationships() {
        let of_target = relationships.entry(relationship.target()).or_default();
        of_target.push(relationship.clone());
    }
    let find = |variable: &BmaVariable| match variable.formula() {
        Some(Formula::Valid(function)) => Ok(function.clone()),
        Some(Formula::Invalid(error)) => Err(error.to_string()),
        None => {
            // Only the relationships of the variable matter, and searching all of them for each
            // variable would be slow.
            let relationships = relationships.remove(&variable.id()).unwrap_or_default();
            let network = BmaNetwork::new(Vec::new(), relationships);
            Ok(network.build_default_update_function(variable.id()))
        }
    };
    network.variables().iter().map(find).collect()
}

fn read_regulations(
    network: &BmaNetwork,
    variables: &HashMap<u32, (&BmaVariable, VariableName)>,
    log: &mut Log,
) -> Vec<Regulation> {
    let mut result = Vec::new();
    for relationship in network.relationships() {
        let ids = [relationship.source(), relationship.target()];
        let [source, target] = ids.map(|id| variables.get(&id).map(|(_, name)| name));
        let (Some(source), Some(target)) = (source, target) else {
            let [source_id, target_id] = ids;
            let message = format!(
                "the relationship from the id {source_id} to the id {target_id} uses a variable \
                 that does not exist"
            );
            log.error("unknown-variable", target.or(source), message);
            continue;
        };
        let sign = match relationship.relationship_type() {
            RelationshipType::Activator => Sign::Positive,
            RelationshipType::Inhibitor => Sign::Negative,
            RelationshipType::Unknown(name) => {
                let message = format!(
                    "the relationship with `{source}` has the type `{name}`, so its sign is unrestricted"
                );
                log.report("sign-changed", Some(target), message);
                Sign::Unrestricted
            }
        };
        result.push(Regulation::new(source.clone(), target.clone()).with_sign(sign));
    }
    result
}

fn read_description(description: &str, annotations: &mut crate::Annotations) {
    if !description.is_empty() {
        annotations.notes.push(description.to_owned());
    }
}

/// Creates an update function from the possible levels and their conditions. The variable has the
/// lowest level `low` in the file.
fn create_function(steps: Steps, low: u32) -> UpdateFunction {
    let level = |value: Decimal| {
        let value = u32::try_from(value).expect("the result was rounded to a level");
        Level::new(value - low)
    };
    let default = level(steps.lowest);
    let mut terms = Vec::new();
    let mut higher = Condition::False;
    for (value, condition) in steps.higher.into_iter().rev() {
        let part = without_covered(condition.clone(), &higher);
        higher = condition;
        terms.push(Term::new(level(value), part));
    }
    UpdateFunction::new(terms, default)
}

/// Removes the parts of `condition` that are also parts of `higher`. This is the condition of a
/// higher level, so it is already decided that it does not hold.
fn without_covered(condition: Condition, higher: &Condition) -> Condition {
    fn parts(condition: &Condition) -> &[Condition] {
        match condition {
            Condition::Or(parts) => parts,
            other => std::slice::from_ref(other),
        }
    }
    let covered: HashSet<&Condition> = parts(higher).iter().collect();
    match condition {
        Condition::Or(mut parts) => {
            parts.retain(|part| !covered.contains(part));
            Condition::or(parts)
        }
        other if covered.contains(&other) => Condition::False,
        other => other,
    }
}

/// Converts the common model to a BMA model. See the [module](self) for the details.
///
/// The format allows all names, so no option has an effect.
///
/// # Errors
///
/// Returns a [`ConversionError`] when the format cannot express the model.
pub fn from_logical(
    model: &LogicalModel,
    _options: &ConversionOptions,
) -> Result<Conversion<BmaModel>, ConversionError> {
    let mut log = Log::default();
    log.check_structure(model)?;
    let mut model = model.clone();
    let mut regulations = merge_regulations(model.regulations(), &mut log);
    // Variables with a single level have a constant function, which does not need a regulation.
    let inputs = model
        .variables()
        .iter()
        .filter(|it| it.update_function().is_none() && it.max_level() > Level::ZERO);
    let inputs: Vec<VariableName> = inputs.map(|it| it.name().clone()).collect();
    // The others without a function are regulated, which is an error.
    require_functions(&mut model, &mut log);
    let mut written = write_functions(&model, &mut log);
    log.check()?;

    for name in inputs {
        regulations.push(Regulation::new(name.clone(), name).with_sign(Sign::Positive));
    }
    report_dropped(&model, &mut log);
    for regulation in &regulations {
        if regulation.sign() == Sign::Unrestricted {
            let source = regulation.source();
            let message = format!(
                "the sign of the regulation by `{source}` is unrestricted, so it follows from the \
                 update function"
            );
            log.report("sign-changed", Some(regulation.target()), message);
        }
    }
    let regulations = add_missing_regulations(&model, regulations, &mut log);

    let ids: HashMap<&VariableName, u32> = model
        .variables()
        .iter()
        .map(Variable::name)
        .zip(1..)
        .collect();
    let mut relationships = Vec::new();
    for regulation in &regulations {
        let [source, target] = [regulation.source(), regulation.target()].map(|it| ids[it]);
        let sign = match regulation.sign() {
            Sign::Unrestricted => {
                let (_, signs) = &written[regulation.target()];
                let sign = signs.get(regulation.source());
                sign.copied().unwrap_or(Sign::Positive)
            }
            known => known,
        };
        let mut add = |kind| {
            let id = u32::try_from(relationships.len() + 1).expect("the model fits into memory");
            relationships.push(BmaRelationship::new(id, source, target, kind));
        };
        if sign != Sign::Negative {
            add(RelationshipType::Activator);
        }
        if sign != Sign::Positive {
            add(RelationshipType::Inhibitor);
        }
    }
    let mut variables = Vec::new();
    for variable in model.variables() {
        let name = variable.name();
        let (function, _) = written.remove(name).expect("it was written");
        let range = (0, variable.max_level().value());
        variables.push(BmaVariable::new(
            ids[name],
            name.as_str(),
            range,
            Some(function),
        ));
    }
    let network = BmaNetwork::new(variables, relationships);
    let result = BmaModel::new(network, create_layout(&model), BTreeMap::new());
    log.finish(result)
}

/// The function of each variable, and the effects of the variables that it uses.
fn write_functions(
    model: &LogicalModel,
    log: &mut Log,
) -> HashMap<VariableName, (BmaUpdateFunction, writer::Signs)> {
    let variables = model.variables().iter().zip(1..);
    let mut writer = Writer {
        variables: variables
            .map(|(it, id)| (it.name(), (id, it.max_level())))
            .collect(),
        expansion: Expansion::new(),
    };
    let mut result = HashMap::new();
    for variable in model.variables() {
        let Some(function) = variable.update_function() else {
            continue;
        };
        let mut conditions = function.terms().iter().map(Term::condition);
        if let Some(name) = conditions.find_map(find_call) {
            let message = format!("the format has no uninterpreted functions, such as `{name}`");
            log.error("function-not-expressible", Some(variable.name()), message);
            continue;
        }
        match writer.write(function, variable) {
            Ok(written) => {
                result.insert(variable.name().clone(), written);
            }
            Err(TooLarge) => {
                let message = "the function selects too many levels with too large conditions";
                log.error(TooLarge::CODE, Some(variable.name()), message);
            }
        }
    }
    result
}

/// The name of an uninterpreted function in the condition.
fn find_call(condition: &Condition) -> Option<&str> {
    match condition {
        Condition::Call { function, .. } => Some(function),
        other => other.children().iter().find_map(find_call),
    }
}

fn report_dropped(model: &LogicalModel, log: &mut Log) {
    log.dropped_initial_levels(model);
    let mut without_notes = model.clone();
    without_notes.annotations_mut().notes.clear();
    for variable in &mut without_notes.variables {
        variable.annotations_mut().notes.clear();
    }
    log.dropped_descriptions(&without_notes);
    let regulations = model.regulations();
    let thresholds = regulations.iter().filter(|it| it.threshold().is_some());
    log.dropped("thresholds-dropped", thresholds.count(), "threshold");
    let is_restricted = |it: &&Regulation| it.essentiality() != Essentiality::Unrestricted;
    let essentiality = regulations.iter().filter(is_restricted).count();
    log.dropped("essentiality-dropped", essentiality, "essentiality value");
}

/// Places the variables in a grid. Its container is large enough for all of them.
fn create_layout(model: &LogicalModel) -> BmaLayout {
    /// The size of one cell of the canvas. The size and position of a container are in cells.
    const CELL: (usize, usize) = (250, 280);
    /// The number of variables next to each other in one cell.
    const PER_CELL: usize = 4;
    const CONTAINER_ID: u32 = 1;

    let count = model.variables().len();
    let mut size = 1;
    while (size * PER_CELL).pow(2) < count {
        size += 1;
    }
    let columns = size * PER_CELL;
    // The container starts at the cell (1, 1), and each variable is in the middle of its place.
    let position = |index: usize, cell: usize| {
        let step = cell / PER_CELL;
        Decimal::from(cell + index * step + step / 2)
    };
    let mut variables = Vec::new();
    for ((index, variable), id) in model.variables().iter().enumerate().zip(1..) {
        let name = variable.name().as_str();
        let mut entry = BmaLayoutVariable::new(id, name, Some(CONTAINER_ID));
        let x = position(index % columns, CELL.0);
        entry.set_position((x, position(index / columns, CELL.1)));
        entry.set_description(variable.annotations().notes.join("\n\n"));
        if variable.max_level() == Level::ZERO {
            entry.set_variable_type(VariableType::Constant);
        }
        variables.push(entry);
    }
    let mut container = BmaLayoutContainer::new(CONTAINER_ID, "Model");
    container.set_size(u32::try_from(size).expect("the model fits into memory"));
    container.set_position((Decimal::ONE, Decimal::ONE));
    let description = model.annotations().notes.join("\n\n");
    BmaLayout::from_parts(variables, vec![container], description, None, None)
}
