//! Conversions between [`LogicalModel`] and the TabularQual format, which is supported by the
//! crate `biodivine-lib-io-tabular-qual`.
//!
//! # Example
//!
//! This example reads the sheets of a model with three levels, and then writes them again.
//!
//! ```
//! use biodivine_lib_io_logical::{ConversionOptions, Level, tabular_qual};
//! use biodivine_lib_io_tabular_qual::TabularQualModel;
//!
//! let files = [
//!     ("Species.csv", "Species_ID,Name,MaxLevel\nRELA,p65,2\nIkBa,,1\n"),
//!     ("Transitions.csv", "Target,Level,Rule\nRELA,1,RELA >= 2\nRELA,2,!IkBa\nIkBa,1,RELA:2\n"),
//! ];
//! let file = TabularQualModel::read_parts(files).expect("valid").into_value();
//! let model = tabular_qual::to_logical(&file).expect("the levels are low").into_value();
//! assert_eq!(model.variables()[0].max_level(), Level::new(2));
//! assert_eq!(model.variables()[0].display_name(), Some("p65"));
//!
//! let options = ConversionOptions::default();
//! let written = tabular_qual::from_logical(&model, &options).expect("the names are valid");
//! let again = tabular_qual::to_logical(written.value()).expect("the levels are low");
//! assert_eq!(again.value(), &model);
//! ```
//!
//! # From TabularQual
//!
//! - The name of a variable is the id of the species, and the name of the species is the display
//!   name. When there is no id, the name of the species is used instead.
//! - The rules of a species are the terms of its update function, from the highest level to the
//!   lowest one. The default level is 0. A rule that is a number is a constant: 0 is false, and
//!   other numbers are true. The operator `^` is written with "and", "or" and "not", and `!=` with
//!   "not".
//! - A species without rules is an input, so its update function keeps its level. If it is the target of
//!   an interaction, it has no update function instead, because some rule must be missing.
//! - When a species has a rule or an initial level above its maximum level, the maximum is raised.
//!   One of the official examples has this mistake: the column `MaxLevel` is 1 everywhere, but the
//!   rules use the levels 2 and 3.
//! - Interactions are regulations. Several interactions with the same source and target are one
//!   regulation, with the sign [`Sign::Dual`] if some of them are positive and others negative.
//! - The common model has no annotations of transitions, so they are added to the annotations of the
//!   target.
//! - The fields of the sheet *Model* are the name, the history and the annotations of the model:
//!
//!   | field | content of the model |
//!   | --- | --- |
//!   | `Model_source` | a link with the qualifier `is` |
//!   | `Publication` | a link with the qualifier `isDescribedBy` |
//!   | `Origin_publication`, `Origin_model` | a link with the qualifier `isDerivedFrom` |
//!   | `Taxon` | a link with the qualifier `hasTaxon` |
//!   | `Biological_process` | a link with the qualifier `isVersionOf` |
//!   | `Model_ID`, `Version` | a [`Property`] with the path `id` or `version` |
//!   | `Name` | the name |
//!   | `Creator1`, `Contributor1`, … | a [`Person`] in the [`ModelHistory`] |
//!   | `Created`, `Modified` | the dates in the [`ModelHistory`] |
//!   | `Notes1`, … | the notes |
//!
//! # To TabularQual
//!
//! - The name of a variable is the id of the species. It can only have ASCII letters, digits and
//!   `_`, and it cannot begin with a digit. Other names have to be changed, although the format
//!   has quotes for them, because its official converter does not read them reliably. The original
//!   name becomes the display name if there is none.
//! - The rules are ordered from the highest level to the lowest one, because the highest level is
//!   used when several rules hold. When the terms of an update function have another order, their
//!   conditions are changed so that at most one of them holds.
//! - A default level above 0 is a rule `TRUE`. An update function that always selects the same level
//!   is one rule with this level, or with `FALSE`.
//! - An input has no rules, and neither does a regulated variable without an update function. A
//!   variable without both is written as an input, because the format cannot express that its function
//!   is not known. See [`LogicalModel::turn_unknown_constants_into_inputs`]. A regulation of an input
//!   by itself is not included, because an input always keeps its level.
//! - Links with the qualifier `isDerivedFrom` are written to `Origin_publication`.
//!
//! # Codes
//!
//! | code | kind | meaning |
//! | --- | --- | --- |
//! | `annotations-dropped` | report | the format cannot express an annotation |
//! | `annotations-moved` | report | annotations of transitions are added to the target |
//! | `comments-dropped` | report | the common model has no comments |
//! | `compartments-dropped` | report | the common model has no compartments |
//! | `constants-dropped` | report | the common model does not say that a species is constant |
//! | `essentiality-dropped` | report | the format does not say if a regulation is essential |
//! | `functions-dropped` | report | the format cannot declare an uninterpreted function that is not used |
//! | `history-dropped` | report | the format cannot express a person in the history of the model |
//! | `maximum-level-raised` | report | a species uses levels above its maximum level |
//! | `model-fields-dropped` | report | the common model has no such information about the model |
//! | `operators-replaced` | report | a rule has operators that the common model does not have |
//! | `origins-merged` | report | the common model does not distinguish original models and publications |
//! | `regulations-merged` | report | there are several interactions with the same source and target |
//! | `renamed` | report | the format does not allow a name, or two species have the same name |
//! | `species-types-dropped` | report | the common model has no types of species |
//! | `transition-names-dropped` | report | the common model has no ids and names of transitions |
//! | `unknown-content-dropped` | report | a sheet or a column is not a part of the format |
//! | `unknown-constant-as-input` | report | an unknown constant is written as an input, because the format has no unknown functions |
//! | `cancelled` | error | a trigger of the crate [`cancel_this`] stopped the conversion |
//! | `function-not-expressible` | error | the format cannot express an update function |
//! | `function-too-large` | error | an update function is too large after a necessary change |
//! | `invalid-name` | error | the format does not allow a name, and [`Renaming::Allow`] is not set |
//! | `too-many-levels` | error | a level is above [`Variable::HIGHEST_MAX_LEVEL`] |
//!
//! The errors of [`ValidationIssue`](crate::ValidationIssue) are also possible.
//!
//! [`Renaming::Allow`]: crate::Renaming::Allow

use crate::conversion::boolean::{Expansion, Syntax, TooLarge, no_span};
use crate::conversion::levels::{Reader, normalize_functions, remove_input_functions, set_levels};
use crate::conversion::log::{Log, count_history};
use crate::conversion::names::{keep_as_display_names, rename_variables};
use crate::conversion::regulations::merge_regulations;
use crate::logical_model::unique_names::UniqueNames;
use crate::{
    Annotation, Annotations, ComparisonOperator, Condition, Conversion, ConversionError,
    ConversionOptions, Level, LogicalModel, ModelHistory, Person, Property, Regulation, Sign, Term,
    UpdateFunction, Variable, VariableName,
};
use biodivine_lib_io_core::Expression;
use biodivine_lib_io_tabular_qual as format;
use biodivine_lib_io_tabular_qual::{
    Interaction, ModelInfo, Species, TabularQualModel, Transition, dialect,
};
use std::collections::{HashMap, HashSet};
use std::ptr;

/// The fields of the sheet *Model* with links, and their qualifiers. When two fields have the same
/// qualifier, the first one is written.
const LINK_FIELDS: [(&str, &str); 6] = [
    ("Model_source", "is"),
    ("Publication", "isDescribedBy"),
    ("Origin_publication", "isDerivedFrom"),
    ("Origin_model", "isDerivedFrom"),
    ("Taxon", "hasTaxon"),
    ("Biological_process", "isVersionOf"),
];

/// The fields of the sheet *Model* that are properties, and their paths.
const PROPERTY_FIELDS: [(&str, &str); 2] = [("Model_ID", "id"), ("Version", "version")];

/// Converts a TabularQual model to the common model. See the [module](self) for the details.
///
/// # Errors
///
/// Returns a [`ConversionError`] when a level is too high, or when an update function is too large.
pub fn to_logical(model: &TabularQualModel) -> Result<Conversion<LogicalModel>, ConversionError> {
    let mut log = Log::default();
    let mut result = LogicalModel::new();
    let positions = read_species(model, &mut result, &mut log);
    let position = |name: &str| {
        let species = model.find_species(name).expect("the format checks names");
        positions[&ptr::from_ref(species)]
    };

    let mut functions = HashMap::new();
    let mut expansion = Expansion::new();
    for function in model.update_functions() {
        let target = positions[&ptr::from_ref(function.target())];
        let mut reader = Reader {
            variable: &|name| result.variables[position(name)].name().clone(),
            expansion: &mut expansion,
            is_changed: false,
        };
        let terms = function.terms().iter().map(|term| {
            let condition = reader.read(term.rule())?;
            Ok(Term::new(Level::new(term.level()), condition))
        });
        let terms: Result<Vec<_>, TooLarge> = terms.collect();
        let name = result.variables[target].name();
        if reader.is_changed {
            let message = "`and`, `or` and `not` replace the other operators";
            log.report("operators-replaced", Some(name), message);
        }
        match terms {
            Ok(terms) => {
                functions.insert(target, UpdateFunction::new(terms, Level::ZERO));
            }
            Err(TooLarge) => log.error(TooLarge::CODE, Some(name), TooLarge::MESSAGE),
        }
    }
    for (index, species) in model.species().iter().enumerate() {
        let variable = &mut result.variables[index];
        let (maximum, initial) = (species.max_level(), species.initial_level());
        let function = functions.remove(&index);
        set_levels(variable, maximum.unwrap_or(1), initial, function, &mut log);
    }

    let mut moved = 0;
    for transition in model.transitions() {
        let added = read_annotations(transition.annotations(), transition.notes());
        moved += added.links.len() + added.notes.len();
        let target = position(transition.target());
        let annotations = result.variables[target].annotations_mut();
        annotations.links.extend(added.links);
        annotations.notes.extend(added.notes);
    }
    let mut regulations = Vec::new();
    for interaction in model.interactions() {
        let [source, target] = [interaction.source(), interaction.target()]
            .map(|it| result.variables[position(it)].name().clone());
        let sign = match interaction.sign() {
            Some(format::Sign::Positive) => Sign::Positive,
            Some(format::Sign::Negative) => Sign::Negative,
            Some(format::Sign::Dual) => Sign::Dual,
            Some(format::Sign::Unknown) | None => Sign::Unrestricted,
        };
        let mut regulation = Regulation::new(source, target).with_sign(sign);
        *regulation.annotations_mut() =
            read_annotations(interaction.annotations(), interaction.notes());
        regulations.push(regulation);
    }
    result.regulations = merge_regulations(&regulations, &mut log);
    let regulated = result.regulations.iter().map(Regulation::target);
    let regulated: HashSet<&VariableName> = regulated.collect();
    for variable in &mut result.variables {
        if variable.update_function().is_none() && !regulated.contains(variable.name()) {
            variable
                .set_update_function(Some(variable.identity()))
                .expect("the function selects only levels of the variable");
        }
    }
    if moved > 0 {
        let message = format!("annotations of transitions are added to their targets ({moved})");
        log.report("annotations-moved", None, message);
    }
    read_info(model.info(), &mut result, &mut log);
    report_dropped_cells(model, &mut log);
    log.finish(result)
}

/// Adds a variable for each species. Returns the positions of the species.
fn read_species(
    model: &TabularQualModel,
    result: &mut LogicalModel,
    log: &mut Log,
) -> HashMap<*const Species, usize> {
    let ids = model.species().iter().filter_map(Species::id);
    let mut unique = UniqueNames::new(ids);
    let mut positions = HashMap::new();
    for (index, species) in model.species().iter().enumerate() {
        positions.insert(ptr::from_ref(species), index);
        let name = species.name().unwrap_or_default();
        let id = match species.id() {
            Some(id) => id.to_owned(),
            None => unique.create(name),
        };
        let mut variable = Variable::new(VariableName::new(id).expect("a species has a name"));
        if variable.name().as_str() != name && !name.is_empty() {
            variable.set_display_name(Some(name.to_owned()));
            if species.id().is_none() {
                let message = format!("the name `{name}` is already used by another species");
                log.report("renamed", Some(variable.name()), message);
            }
        }
        *variable.annotations_mut() = read_annotations(species.annotations(), species.notes());
        result.variables.push(variable);
    }
    positions
}

fn read_annotations<'a>(
    links: Vec<format::Annotation<'a>>,
    notes: impl Iterator<Item = &'a str>,
) -> Annotations {
    let links = links.iter();
    let links = links.map(|it| Annotation::new(it.relation(), it.identifier()));
    Annotations {
        links: links.collect(),
        notes: notes.map(str::to_owned).collect(),
        ..Annotations::new()
    }
}

/// Reads the name, the history and the annotations of the model.
fn read_info(info: &ModelInfo, model: &mut LogicalModel, log: &mut Log) {
    let field = |name: &str| info.field(name).map(str::to_owned);
    let mut annotations = Annotations::new();
    for (field, qualifier) in LINK_FIELDS {
        let resources = info.field(field).unwrap_or_default().split(',');
        let resources = resources.map(str::trim).filter(|it| !it.is_empty());
        let links = resources.map(|resource| Annotation::new(qualifier, resource));
        annotations.links.extend(links);
    }
    if info.field("Origin_model").is_some() {
        let message = "`Origin_model` and `Origin_publication` have the same qualifier";
        log.report("origins-merged", None, message);
    }
    annotations.notes = info.notes().map(str::to_owned).collect();
    let properties = PROPERTY_FIELDS.iter();
    let properties = properties.filter_map(|(name, key)| Some(Property::new([*key], field(name)?)));
    annotations.properties = properties.collect();
    let history = ModelHistory {
        creators: info.creators().map(read_person).collect(),
        contributors: info.contributors().map(read_person).collect(),
        created: field("Created"),
        modified: field("Modified"),
    };

    let links = LINK_FIELDS.iter();
    let links = links.filter(|(field, _)| info.field(field).is_some());
    let used = links.count()
        + annotations.notes.len()
        + annotations.properties.len()
        + count_history(&history)
        + usize::from(info.name().is_some());
    let comments = usize::from(info.field("Comments").is_some());
    let dropped = info.fields().count() - used - comments;
    log.dropped("model-fields-dropped", dropped, "model field");
    model.set_name(info.name().map(str::to_owned));
    *model.history_mut() = history;
    *model.annotations_mut() = annotations;
}

/// Reports the cells and sheets that the common model cannot express.
fn report_dropped_cells(model: &TabularQualModel, log: &mut Log) {
    let (species, transitions) = (model.species(), model.transitions());
    let interactions = model.interactions();
    let compartments = species.iter().filter(|it| it.compartment().is_some());
    log.dropped("compartments-dropped", compartments.count(), "compartment");
    let types = species.iter().filter(|it| it.species_type().is_some());
    log.dropped("species-types-dropped", types.count(), "species type");
    let constants = species.iter().filter(|it| it.constant() == Some(true));
    let item = "constant species mark";
    log.dropped("constants-dropped", constants.count(), item);
    let names = transitions.iter().flat_map(|it| [it.id(), it.name()]);
    let count = names.flatten().count();
    log.dropped("transition-names-dropped", count, "transition label");

    let comments = species.iter().map(Species::comments);
    let comments = comments
        .chain(transitions.iter().map(Transition::comments))
        .chain(interactions.iter().map(Interaction::comments))
        .chain([model.info().field("Comments")]);
    log.dropped("comments-dropped", comments.flatten().count(), "comment");
    let cells = species.iter().map(|it| it.other_cells().count());
    let cells = cells
        .chain(transitions.iter().map(|it| it.other_cells().count()))
        .chain(interactions.iter().map(|it| it.other_cells().count()));
    log.dropped("unknown-content-dropped", cells.sum(), "unknown cell");
    let sheets = model.other_sheets().len();
    log.dropped("unknown-content-dropped", sheets, "unknown sheet");
}

/// Reads a person in the form `family name, given name, "organization", email`. Quotes are only
/// necessary around parts with commas.
fn read_person(text: &str) -> Person {
    let mut parts = vec![String::new()];
    let mut is_quoted = false;
    for c in text.chars() {
        match c {
            '"' => is_quoted = !is_quoted,
            ',' if !is_quoted => parts.push(String::new()),
            _ => parts.last_mut().expect("it is not empty").push(c),
        }
    }
    // Without the quotes, an organization with commas has several parts.
    let email = if parts.len() > 3 { parts.pop() } else { None };
    let organization = parts.split_off(parts.len().min(2)).join(",");
    let clean = |part: Option<String>| {
        let part = part?.trim().to_owned();
        (!part.is_empty()).then_some(part)
    };
    let mut parts = parts.into_iter();
    Person {
        family: clean(parts.next()),
        given: clean(parts.next()),
        organization: clean(Some(organization)),
        email: clean(email),
    }
}

/// Writes a person. Returns `None` when the result would be a different person.
fn write_person(person: &Person) -> Option<String> {
    let mut parts = [
        &person.family,
        &person.given,
        &person.organization,
        &person.email,
    ]
    .map(|part| part.clone().unwrap_or_default());
    for (index, part) in parts.iter_mut().enumerate() {
        if part.contains(',') || (index == 2 && !part.is_empty()) {
            *part = format!("\"{part}\"");
        }
    }
    let last = parts.iter().rposition(|part| !part.is_empty())?;
    let text = parts[..=last].join(", ");
    (read_person(&text) == *person).then_some(text)
}

/// Converts the common model to a TabularQual model. See the [module](self) for the details.
///
/// # Errors
///
/// Returns a [`ConversionError`] when the format cannot express the model, and the options do not
/// allow the necessary changes.
pub fn from_logical(
    model: &LogicalModel,
    options: &ConversionOptions,
) -> Result<Conversion<TabularQualModel>, ConversionError> {
    let mut log = Log::default();
    log.check_structure(model)?;
    let mut model = model.clone();
    keep_as_display_names(&mut model, is_valid_name);
    rename_variables(&mut model, options.renaming(), is_valid_name, &mut log);
    remove_input_functions(&mut model, &mut log);
    // The order of the terms is only lost when a higher level is after a lower one.
    let is_ambiguous = |terms: &[Term]| !terms.is_sorted_by(|a, b| a.level() >= b.level());
    normalize_functions(&mut model, is_ambiguous, &mut Expansion::new(), &mut log);
    log.check()?;

    let mut result = TabularQualModel::new();
    let mut dropped = 0;
    for variable in model.variables() {
        let species = write_species(variable, &mut dropped);
        let added = result.add_species(species);
        added.expect("the names are unique, and there are no rules yet");
    }
    for variable in model.variables() {
        write_function(variable, &mut result, &mut log);
    }
    for regulation in model.regulations() {
        let [source, target] = [regulation.source(), regulation.target()];
        let mut interaction = Interaction::new(source.as_str(), target.as_str());
        interaction.set_sign(Some(match regulation.sign() {
            Sign::Positive => format::Sign::Positive,
            Sign::Negative => format::Sign::Negative,
            Sign::Dual => format::Sign::Dual,
            Sign::Unrestricted => format::Sign::Unknown,
        }));
        let annotations = regulation.annotations();
        for link in find_valid_links(annotations, &mut dropped) {
            interaction.add_annotation(link.qualifier(), link.resource());
        }
        for note in &annotations.notes {
            interaction.add_note(note);
        }
        let added = result.add_interaction(interaction);
        added.expect("the model has all variables of the regulations");
    }
    log.dropped_essentiality(&model);
    write_info(&model, result.info_mut(), &mut dropped, &mut log);
    log.dropped("annotations-dropped", dropped, "annotation");
    log.finish(result)
}

fn is_valid_name(name: &str) -> bool {
    let is_constant = ["true", "false"]
        .iter()
        .any(|it| name.eq_ignore_ascii_case(it));
    name.is_ascii() && dialect().identifier().matches(name) && !is_constant
}

/// Whether the link is the same after it is written to cells. A cell can have several resources with
/// commas between them.
fn is_valid_link(link: &Annotation) -> bool {
    let is_valid = |text: &str| !text.is_empty() && text.trim() == text;
    is_valid(link.qualifier()) && is_valid(link.resource()) && !link.resource().contains(',')
}

/// The links that can be written to a table. Counts the other annotations, except for the notes.
fn find_valid_links<'a>(annotations: &'a Annotations, dropped: &mut usize) -> Vec<&'a Annotation> {
    let links: Vec<&Annotation> = annotations
        .links
        .iter()
        .filter(|it| is_valid_link(it))
        .collect();
    *dropped += annotations.links.len() - links.len() + annotations.properties.len();
    links
}

/// Writes a variable without its update function. Counts the annotations that cannot be written.
fn write_species(variable: &Variable, dropped: &mut usize) -> Species {
    let mut species = Species::new(variable.name().as_str());
    species.set_name(variable.display_name().unwrap_or_default());
    species.set_max_level(Some(variable.max_level().value()));
    species.set_initial_level(variable.initial_level().map(Level::value));
    let annotations = variable.annotations();
    for link in find_valid_links(annotations, dropped) {
        species.add_annotation(link.qualifier(), link.resource());
    }
    for note in &annotations.notes {
        species.add_note(note);
    }
    species
}

/// Writes the terms of an update function. They are already in the right order.
fn write_function(variable: &Variable, result: &mut TabularQualModel, log: &mut Log) {
    let Some(function) = variable.update_function() else {
        return;
    };
    let constant = |text: &str| Expression::literal(text, no_span());
    let syntax = Syntax {
        not: "!",
        and: "&",
        or: "|",
        constant: |value| Expression::literal(if value { "TRUE" } else { "FALSE" }, no_span()),
        function_name: &|_| None,
    };
    let mut rules = Vec::new();
    match function.terms() {
        [] => rules.push((Level::ZERO, Ok(constant("FALSE")))),
        // The official converter uses the number as the level when the whole function is constant.
        [term] if *term.condition() == Condition::True && term.level() > Level::ONE => {
            rules.push((term.level(), Ok(constant(&term.level().to_string()))));
        }
        terms => {
            for term in terms {
                let rule = syntax.write_condition(term.condition(), &write_comparison);
                rules.push((term.level(), rule));
            }
        }
    }
    for (level, rule) in rules {
        let transition = rule.map_err(|error| error.message()).and_then(|rule| {
            let transition = Transition::new(variable.name().as_str(), rule);
            transition.map_err(|error| error.to_string())
        });
        match transition {
            Ok(mut transition) => {
                transition.set_level(level.value());
                let added = result.add_transition(transition);
                added.expect("the model has all variables of its functions");
            }
            Err(message) => {
                log.error("function-not-expressible", Some(variable.name()), message);
            }
        }
    }
}

fn write_comparison(
    variable: &VariableName,
    operator: ComparisonOperator,
    level: Level,
) -> Expression {
    let variable = Expression::identifier(variable.as_str(), no_span());
    if operator == ComparisonOperator::GreaterOrEqual && level == Level::ONE {
        return variable;
    }
    let level = Expression::literal(level.to_string(), no_span());
    Expression::infix(variable, operator.to_string(), level)
}

/// Writes the name, the history and the annotations of the model. Counts the annotations that cannot
/// be written.
fn write_info(model: &LogicalModel, info: &mut ModelInfo, dropped: &mut usize, log: &mut Log) {
    let (annotations, history) = (model.annotations(), model.history());
    let mut fields: Vec<(&str, Vec<&str>)> = Vec::new();
    for link in &annotations.links {
        let mut known = LINK_FIELDS.iter();
        let field = known.find(|(_, qualifier)| *qualifier == link.qualifier());
        let Some((field, _)) = field.filter(|_| is_valid_link(link)) else {
            *dropped += 1;
            continue;
        };
        match fields.iter_mut().find(|(name, _)| name == field) {
            Some((_, resources)) => resources.push(link.resource()),
            None => fields.push((field, vec![link.resource()])),
        }
    }
    let mut texts: Vec<(&str, String)> = Vec::new();
    texts.extend(
        fields
            .iter()
            .map(|(field, resources)| (*field, resources.join(", "))),
    );
    texts.extend(model.name().map(|name| ("Name", name.to_owned())));
    texts.extend(history.created.clone().map(|date| ("Created", date)));
    texts.extend(history.modified.clone().map(|date| ("Modified", date)));
    for property in &annotations.properties {
        let value = property.value();
        let mut field = PROPERTY_FIELDS.iter();
        let field = field
            .find(|(_, key)| property.path() == [*key])
            .map(|it| it.0);
        // A cell cannot be empty, or have spaces around the text.
        let is_valid = !value.is_empty() && value.trim() == value;
        match field.filter(|it| is_valid && texts.iter().all(|(field, _)| field != it)) {
            Some(field) => texts.push((field, value.to_owned())),
            None => *dropped += 1,
        }
    }
    for (field, text) in texts {
        info.set_field(field, &text).expect("the field has a name");
    }
    for note in &annotations.notes {
        info.add_note(note);
    }
    let mut dropped_people = 0;
    for (people, add) in [
        (
            &history.creators,
            ModelInfo::add_creator as fn(&mut ModelInfo, &str),
        ),
        (&history.contributors, ModelInfo::add_contributor),
    ] {
        for person in people {
            match write_person(person) {
                Some(person) => add(info, &person),
                None => dropped_people += 1,
            }
        }
    }
    log.dropped_history(dropped_people);
}
