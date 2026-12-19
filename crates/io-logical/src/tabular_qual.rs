//! Conversion between the TabularQual format and the common [`LogicalModel`].
//!
//! A TabularQual model is a set of sheets. The **Species** sheet holds one row per variable: its
//! id, its name, its maximum and initial level, its annotation pairs (`Relation`/`Identifier`
//! columns) and its notes. The **Transitions** sheet holds one row per rule: the target, the level
//! the rule selects, and the rule itself. The **Interactions** sheet — optional — annotates
//! pairwise relations, and the **Model** sheet — optional — carries the metadata of the model:
//! its sources, publications, taxon, biological process, creators, contributors, dates and notes.
//!
//! # What the conversion does
//!
//! [`to_logical`] reads a model into the common model. The species keep their sheet order and
//! become variables: their id when they have one and their name otherwise is the identifier, the
//! other becomes the display name, and the maximum and initial levels carry over. The rows of one
//! target form one update function whose terms the format orders by **descending level** (the
//! order its documentation intends); a rule becomes a condition: a bare name is the species at
//! level 1 or more, `A:2` is `A >= 2` (the format reads the shorthand as the comparison it is),
//! `TRUE`/`FALSE` and the numbers are the constants they mean (`0` false, every other number
//! true), `!` negates, `&` and `|` conjoin and disjoin, and `^` — which the common condition has
//! no operator for — is expanded into the Boolean structure it means and reported. The default
//! level of an update function is `0`, which is what the format's grammar document fixes. The
//! interactions become regulations (their `Sign` is the sign of the regulation), and their
//! annotations and notes join the annotations of the variable they target, the way the SBML
//! converter collects the notes of a transition into its outputs. The metadata of the Model sheet
//! becomes the annotations of the model as a whole: the source, publications, origin, taxon and
//! biological process are qualifier–resource pairs, the creators and contributors are people, and
//! the dates and notes are the dates and notes of the model.
//!
//! A species the format marks `constant`, a compartment, a `Type`, a `Comments` cell, a
//! transition id, the model's own id and name, and the model's `Version` have no counterpart in
//! the common model; each is a report entry, never a silent loss. Unknown sheets, columns and
//! fields are reported the same way.
//!
//! [`from_logical`] writes a common model back as a TabularQual model. The terms of every update
//! function are made **disjoint** first — each condition conjoined with the negation of every
//! earlier one that can hold together with it, so that no state matches two terms and the first
//! match wins unambiguously — and already-disjoint terms are written unchanged; the rewrite
//! preserves the level every state selects, so it never changes the dynamics. Every rewritten
//! variable is a report entry. A variable of maximum level `1` or more keeps its maximum level;
//! the initial level is written; the species keeps its order; the annotations of a variable
//! become its `Relation`/`Identifier` pairs and notes. An input — a variable with an unknown
//! update function — gets no row, which is how the format writes inputs.
//!
//! The format orders the rows of one target by descending level when it reads them back, so a
//! conversion that would write the terms in a different order is the error `terms-not-ordered`
//! unless the dynamics options allow it, which sorts the rows and reports `terms-reordered`. The
//! format's default level is `0`; a model whose default level is another value is the error
//! `default-level-not-expressible` unless the dynamics options allow it, which appends a term
//! with the constant condition `TRUE` at the default level and reports
//! `default-level-expressed-as-term`.
//!
//! # What the format can express, and what it cannot
//!
//! TabularQual is a multi-valued format: every level the common model holds fits in a
//! `MaxLevel`, an `InitialLevel` and the terms of the update function. It has no place for a
//! regulation threshold or an essentiality (report entries), for a comment (report entry), for a
//! call of an uninterpreted function (the error `function-not-expressible` — the format's rules
//! have no calls), or for the position of a variable beyond the row order (which the row order
//! preserves).
//!
//! Every identifier of the common model is expressible, so the renaming options have nothing to
//! do: an identifier that is a valid spreadsheet identifier (`Species_ID` shape) is written as
//! the `Species_ID`, and any other as the species `Name`, which the format quotes where it is
//! used. A model whose species carried only a `Name` comes back with that name as its
//! `Species_ID` when the name has that shape — the same identifier, written in the other of the
//! two columns.
//!
//! The annotations travel through the RDF mapping of the SBML converter: a compact identifier is
//! written as it is here, and an `identifiers.org` URL that comes from an SBML document is read
//! back as the compact identifier it was written from. A model-level qualifier outside the five
//! fields of the Model sheet has no column to go to and is the report entry
//! `unknown-model-qualifier`; two `isDerivedFrom` annotations cannot be told apart as
//! `Origin_publication` and `Origin_model`, and the conversion writes both as
//! `Origin_publication` and reports `annotation-field-ambiguous`.
//!
//! # Codes
//!
//! Report entries and errors produced here, in kebab-case:
//!
//! - `unknown-species` — a rule, an interaction or a target names a species the Species sheet
//!   does not declare (an error).
//! - `invalid-rule` — a rule tree outside the shapes of the format: an operator it does not
//!   define, a comparison whose level is not a number (an error).
//! - `function-not-expressible` — a call of an uninterpreted function, which the format has no
//!   syntax for, in either direction (an error).
//! - `duplicate-variable` — two species resolve to the same identifier (an error).
//! - `invalid-name` — a species without an id and without a name (an error).
//! - `unknown-variable` — a condition or a regulation names a variable the model does not define,
//!   which the written sheets could not resolve (an error).
//! - `level-out-of-range` — an `InitialLevel` above the `MaxLevel` of its species, or a rule
//!   level above it, which the common model does not hold (an error).
//! - `multiple-transitions` — a species is targeted by rules under more than one name; the first
//!   group wins (a report entry; the same code as the SBML converter).
//! - `terms-not-ordered` — the terms of an update function are not ordered by descending level,
//!   which the format restores when it reads the rows back (an error unless the dynamics options
//!   allow it).
//! - `default-level-not-expressible` — an update function whose default level is not `0`, which
//!   the format does not have (an error unless the dynamics options allow it).
//! - `constant-species` — a species marked `Constant`, whose level never changes (a report
//!   entry).
//! - `compartment-dropped`, `species-type-dropped`, `comments-dropped` *(entry)* — content the
//!   common model has no place for.
//! - `unknown-content-dropped` *(entry)* — unknown sheets, columns and fields, which the written
//!   model does not hold.
//! - `transition-id-dropped` *(entry)* — the `Transitions_ID` and `Name` of a rule, which the
//!   common model has no place for. The annotations and notes of a rule are not dropped: they
//!   join the annotations of the variable the rule targets.
//! - `model-identity-dropped` *(entry)* — the `Model_ID` and `Name` of the Model sheet.
//! - `model-version-dropped` *(entry)* — the `Version` of the Model sheet.
//! - `operator-expanded` *(entry)* — `^` or `!=` expanded into the Boolean structure they mean.
//! - `terms-made-disjoint` *(entry)* — the conditions of a variable's terms were conjoined with
//!   the negations of the earlier terms they can hold with.
//! - `terms-reordered` *(entry)* — the rows of a target were sorted by descending level.
//! - `default-level-expressed-as-term` *(entry)* — a default level written as a term with the
//!   constant condition `TRUE`.
//! - `update-function-dropped` *(entry)* — the update function of a variable whose maximum level
//!   is `0`, whose level cannot change.
//! - `constant-function-expressed-as-false-row` *(entry)* — an update function whose terms cannot
//!   hold (it selects its default level `0` in every state): a species with no row at all would
//!   be read back as an input, so one row whose rule never holds is written.
//! - `threshold-dropped`, `essentiality-dropped` *(entry)* — regulation metadata the format has
//!   no column for.
//! - `unknown-model-qualifier` *(entry)* — a model-level annotation whose qualifier has no field
//!   of the Model sheet.
//! - `annotation-field-ambiguous` *(entry)* — `isDerivedFrom` annotations that the two
//!   `Origin_*` fields cannot keep apart.
//! - `invalid-sign` *(entry)* — an interaction whose `Sign` is outside the controlled vocabulary;
//!   the regulation takes the unknown sign.

use std::collections::HashSet;

use biodivine_lib_io_core::{Expression, Span};
use biodivine_lib_io_tabular_qual::{
    Interaction, InteractionsSheet, Level as SheetLevel, ModelSheet, Sheet, Sign as SheetSign,
    Species, SpeciesSheet, TabularQualModel, Transition,
};

use crate::annotations::{Annotation, Annotations, Person};
use crate::condition::{ComparisonOperator, Condition};
use crate::conversion::{Conversion, ConversionOptions, ConversionReport, Dynamics, ReportEntry};
use crate::error::ConversionError;
use crate::logical_model::LogicalModel;
use crate::name::{Level, VariableName};
use crate::rdf::resource_to_compact;
use crate::regulation::{Essentiality, Regulation, Sign};
use crate::update::{Term, UpdateFunction};
use crate::variable::Variable;

/// The span of an expression this crate builds: a hand-built tree has no source position.
fn built_span() -> Span {
    Span::new(0, 0)
}

/// A report entry.
fn entry(code: &str, variable: Option<VariableName>, message: impl Into<String>) -> ReportEntry {
    ReportEntry::new(code, variable, message)
}

/// Writes a common model as a TabularQual model. See the [module documentation](self).
///
/// ```
/// use biodivine_lib_io_logical::{
///     ComparisonOperator, Condition, ConversionOptions, Level, LogicalModel, Term,
///     UpdateFunction, Variable, VariableName, tabular_qual,
/// };
///
/// let ci = VariableName::new("CI").unwrap();
/// let cro = VariableName::new("Cro").unwrap();
/// let mut model = LogicalModel::new();
/// let mut ci_variable = Variable::new(ci.clone());
/// ci_variable.set_max_level(Level::new(3)).unwrap();
/// model.add_variable(ci_variable).unwrap();
/// let mut cro_variable = Variable::new(cro.clone());
/// cro_variable.set_max_level(Level::new(3)).unwrap();
/// cro_variable
///     .set_update_function(UpdateFunction::Specified {
///         terms: vec![Term::new(
///             Level::new(1),
///             Condition::comparison(ci, ComparisonOperator::Less, Level::new(1)),
///         )],
///         default_level: Level::new(0),
///     })
///     .unwrap();
/// model.add_variable(cro_variable).unwrap();
///
/// let conversion =
///     tabular_qual::from_logical(&model, &ConversionOptions::default()).expect("a Boolean model");
/// let written = conversion.value().to_string();
/// assert!(written.contains("MaxLevel"));
/// // What was written reads back as the model it came from.
/// let read = conversion.value().clone();
/// let back = tabular_qual::to_logical(&read).expect("reads back");
/// assert_eq!(back.value(), &model);
/// ```
pub fn from_logical(
    model: &LogicalModel,
    options: &ConversionOptions,
) -> Result<Conversion<TabularQualModel>, ConversionError> {
    let mut report: Vec<ReportEntry> = Vec::new();
    let mut errors: Vec<ReportEntry> = Vec::new();

    // The terms of every update function are made disjoint first: the format reads the rows of
    // one target back by descending level and the first match wins, so overlapping terms would
    // make the selected level depend on the row order. The rewrite preserves the level every
    // state selects; already-disjoint terms come back unchanged.
    let disjoint = model.disjoint_update_functions();
    for (variable, rewritten) in model.variables().iter().zip(disjoint.variables()) {
        let (Some(before), Some(after)) = (
            variable.update_function().terms(),
            rewritten.update_function().terms(),
        ) else {
            continue;
        };
        let changed: Vec<usize> = before
            .iter()
            .zip(after)
            .enumerate()
            .filter(|(_, (before, after))| before.condition() != after.condition())
            .map(|(index, _)| index + 1)
            .collect();
        if !changed.is_empty() {
            report.push(entry(
                "terms-made-disjoint",
                Some(variable.identifier().clone()),
                format!(
                    "the conditions of term{} {} of `{}` were conjoined with the negation of the \
                     earlier terms they can hold with, so that no state matches two terms; the \
                     level every state selects is unchanged",
                    if changed.len() == 1 { "" } else { "s" },
                    changed
                        .iter()
                        .map(|index| index.to_string())
                        .collect::<Vec<_>>()
                        .join(", "),
                    variable.identifier()
                ),
            ));
        }
    }

    // The rows of one target are read back by descending level: a conversion that would write
    // them in another order changes which term wins where two hold.
    for variable in disjoint.variables() {
        let Some(terms) = variable.update_function().terms() else {
            continue;
        };
        let descending = terms
            .windows(2)
            .all(|pair| pair[0].level() >= pair[1].level());
        if !descending {
            match options.dynamics() {
                Dynamics::Forbid => errors.push(entry(
                    "terms-not-ordered",
                    Some(variable.identifier().clone()),
                    format!(
                        "the terms of `{}` are not ordered by descending level; the format \
                         restores that order when it reads the rows back, which would change \
                         which term wins where two hold",
                        variable.identifier()
                    ),
                )),
                Dynamics::Allow => {
                    report.push(entry(
                        "terms-reordered",
                        Some(variable.identifier().clone()),
                        format!(
                            "the rows of `{}` are written by descending level; the original order \
                             is not kept",
                            variable.identifier()
                        ),
                    ));
                }
            }
        }
    }

    if !errors.is_empty() {
        let error = ConversionError::new(errors).expect("errors are not empty");
        return Err(error);
    }

    // The default level of the format is 0. Another default selects a level in the states no
    // term matches; appending a term at the default level with the constant condition TRUE
    // selects the same level in exactly those states.
    let mut appended_defaults: HashSet<String> = HashSet::new();
    for variable in disjoint.variables() {
        let Some(default) = variable.update_function().default_level() else {
            continue;
        };
        if default.value() == 0 {
            continue;
        }
        match options.dynamics() {
            Dynamics::Forbid => errors.push(entry(
                "default-level-not-expressible",
                Some(variable.identifier().clone()),
                format!(
                    "the update function of `{}` selects level {} where no term matches; the \
                     format's default is level 0",
                    variable.identifier(),
                    default.value()
                ),
            )),
            Dynamics::Allow => {
                report.push(entry(
                    "default-level-expressed-as-term",
                    Some(variable.identifier().clone()),
                    format!(
                        "the default level {} of `{}` is written as a term with the constant \
                         condition TRUE at that level; the level every state selects is unchanged",
                        default.value(),
                        variable.identifier()
                    ),
                ));
                appended_defaults.insert(variable.identifier().as_str().to_owned());
            }
        }
    }
    if !errors.is_empty() {
        let error = ConversionError::new(errors).expect("errors are not empty");
        return Err(error);
    }

    let mut result = TabularQualModel::new();

    // The species, in model order.
    for variable in disjoint.variables() {
        let identifier = variable.identifier().as_str();
        let mut species = Species::new();
        if is_sheet_identifier(identifier) {
            species.set_id(identifier);
            if let Some(display) = variable.display_name()
                && display != identifier
            {
                species.set_name(display);
            }
        } else {
            // A name the spreadsheet identifier shape does not allow goes to the Name column,
            // which the format quotes wherever it is used.
            species.set_name(identifier);
            if let Some(display) = variable.display_name()
                && display != identifier
            {
                report.push(entry(
                    "display-name-dropped",
                    Some(variable.identifier().clone()),
                    format!(
                        "the display name `{display}` of `{identifier}` has no column left: the \
                         name of the species is the identifier itself"
                    ),
                ));
            }
        }
        species.set_max_level(Some(SheetLevel::new(variable.max_level().value())));
        if let Some(initial) = variable.initial_level() {
            species.set_initial_level(Some(SheetLevel::new(initial.value())));
        }
        for annotation in variable.annotations().qualifiers() {
            species.add_annotation(
                annotation.qualifier(),
                resource_to_compact(annotation.resource()),
            );
        }
        for note in variable.annotations().notes() {
            species.add_note(note.clone());
        }
        if let Err(error) = result.add_species(species) {
            errors.push(entry(
                "duplicate-variable",
                Some(variable.identifier().clone()),
                error.to_string(),
            ));
        }
    }

    // The rules, one row per term, in the order of the terms (descending level, or the sorted
    // order when the dynamics options allowed it).
    for variable in disjoint.variables() {
        let UpdateFunction::Specified {
            terms,
            default_level,
        } = variable.update_function()
        else {
            continue;
        };
        if variable.max_level().value() == 0 {
            report.push(entry(
                "update-function-dropped",
                Some(variable.identifier().clone()),
                "the variable's maximum level is 0: its level cannot change, so no row is written",
            ));
            continue;
        }
        let target = variable.identifier().as_str().to_owned();
        if terms.is_empty() && default_level.value() == 0 {
            // A function whose terms cannot hold selects its default level in every state. With
            // the default level 0 there is no row among the terms, and a species with no row at
            // all is read back as an input — a different function — so the constant is written
            // as a row whose rule never holds.
            let rule = Expression::literal("FALSE", built_span());
            let mut transition = Transition::new(target.clone(), rule);
            transition.set_level(Some(SheetLevel::new(1)));
            if let Err(error) = result.add_transition(transition) {
                errors.push(entry(
                    "unknown-variable",
                    Some(variable.identifier().clone()),
                    format!(
                        "the constant row of `{}` cannot be written: {error}",
                        variable.identifier()
                    ),
                ));
            }
            report.push(entry(
                "constant-function-expressed-as-false-row",
                Some(variable.identifier().clone()),
                "the update function selects level 0 in every state (no term of it can hold); \
                 the format has no constant species for that, so one row whose rule never holds \
                 is written, and the function reads back unchanged",
            ));
            continue;
        }
        // The rows are written in the order of the terms; when the dynamics options allowed a
        // reordering, the sort is stable, so equal levels keep their relative order.
        let needs_sort = terms
            .windows(2)
            .any(|pair| pair[0].level() < pair[1].level());
        let mut sorted: Vec<usize> = (0..terms.len()).collect();
        if needs_sort {
            sorted.sort_by_key(|index| std::cmp::Reverse(terms[*index].level().value()));
        }
        for index in sorted {
            let term = &terms[index];
            let rule = match condition_to_expression(term.condition()) {
                Ok(rule) => rule,
                Err(error) => {
                    errors.push(error);
                    continue;
                }
            };
            let mut transition = Transition::new(target.clone(), rule);
            transition.set_level(Some(SheetLevel::new(term.level().value())));
            if let Err(error) = result.add_transition(transition) {
                errors.push(entry(
                    "unknown-variable",
                    Some(variable.identifier().clone()),
                    format!(
                        "the rule of `{}` cannot be written: {error}",
                        variable.identifier()
                    ),
                ));
            }
        }
        if default_level.value() != 0 && appended_defaults.contains(variable.identifier().as_str())
        {
            let rule = Expression::literal("TRUE", built_span());
            let mut transition = Transition::new(target, rule);
            transition.set_level(Some(SheetLevel::new(default_level.value())));
            if let Err(error) = result.add_transition(transition) {
                errors.push(entry(
                    "unknown-variable",
                    Some(variable.identifier().clone()),
                    format!(
                        "the default-level term of `{}` cannot be written: {error}",
                        variable.identifier()
                    ),
                ));
            }
        }
    }

    // The interactions, from the regulations.
    let mut interactions: Vec<Interaction> = Vec::new();
    for regulation in model.regulations() {
        for endpoint in [regulation.source(), regulation.target()] {
            if disjoint.find_variable(endpoint).is_none() {
                errors.push(entry(
                    "unknown-variable",
                    Some(endpoint.clone()),
                    format!(
                        "the regulation `{} → {}` names a variable the model does not define",
                        regulation.source(),
                        regulation.target()
                    ),
                ));
            }
        }
        let mut interaction =
            Interaction::new(regulation.source().as_str(), regulation.target().as_str());
        match regulation.sign() {
            Sign::Positive => interaction.set_sign("positive"),
            Sign::Negative => interaction.set_sign("negative"),
            Sign::Dual => interaction.set_sign("dual"),
            Sign::Unknown => {}
        }
        if regulation.threshold().is_some() {
            report.push(entry(
                "threshold-dropped",
                Some(regulation.target().clone()),
                format!(
                    "the threshold of the regulation `{} → {}` has no column in the format",
                    regulation.source(),
                    regulation.target()
                ),
            ));
        }
        if regulation.essentiality() != Essentiality::Unknown {
            report.push(entry(
                "essentiality-dropped",
                Some(regulation.target().clone()),
                format!(
                    "the essentiality of the regulation `{} → {}` has no column in the format",
                    regulation.source(),
                    regulation.target()
                ),
            ));
        }
        interactions.push(interaction);
    }
    if !interactions.is_empty() {
        let mut sheet = InteractionsSheet::new();
        for interaction in interactions {
            sheet.add(interaction);
        }
        if let Err(error) = result.add_sheet(Sheet::Interactions(sheet)) {
            errors.push(entry("unknown-variable", None, error.to_string()));
        }
    }

    // The metadata of the model, from the annotations of the model as a whole.
    if !model.annotations().is_empty() {
        let mut sheet = ModelSheet::new();
        let annotations = model.annotations();
        let mut fields: Vec<(&str, Vec<String>)> = Vec::new();
        let mut unknown: Vec<(String, String)> = Vec::new();
        let mut derived_from: Vec<String> = Vec::new();
        for annotation in annotations.qualifiers() {
            let resource = resource_to_compact(annotation.resource()).to_owned();
            match annotation.qualifier() {
                "is" => push_field(&mut fields, "Model_source", resource),
                "isDescribedBy" => push_field(&mut fields, "Publication", resource),
                "isDerivedFrom" => derived_from.push(resource),
                "hasTaxon" => push_field(&mut fields, "Taxon", resource),
                "isVersionOf" => push_field(&mut fields, "Biological_process", resource),
                other => unknown.push((other.to_owned(), resource)),
            }
        }
        if !derived_from.is_empty() {
            if derived_from.len() > 1 {
                report.push(entry(
                    "annotation-field-ambiguous",
                    None,
                    format!(
                        "the model carries {} isDerivedFrom annotations; the format keeps \
                         Origin_publication and Origin_model apart and the common model does not: \
                         they are written as Origin_publication",
                        derived_from.len()
                    ),
                ));
            }
            push_field(&mut fields, "Origin_publication", derived_from.join(", "));
        }
        for (qualifier, resource) in &unknown {
            report.push(entry(
                "unknown-model-qualifier",
                None,
                format!(
                    "the model-level annotation `{qualifier}: {resource}` has no field of the \
                     Model sheet and is not written"
                ),
            ));
        }
        for (field, values) in fields {
            sheet.set(field, values.join(", "));
        }
        for (index, creator) in annotations.creators().iter().enumerate() {
            sheet.set(format!("Creator{}", index + 1), format_person(creator));
        }
        for (index, contributor) in annotations.contributors().iter().enumerate() {
            sheet.set(
                format!("Contributor{}", index + 1),
                format_person(contributor),
            );
        }
        if let Some(created) = annotations.created() {
            sheet.set("Created", created);
        }
        if let Some(modified) = annotations.modified() {
            sheet.set("Modified", modified);
        }
        for (index, note) in annotations.notes().iter().enumerate() {
            sheet.set(format!("Notes{}", index + 1), note.clone());
        }
        if let Err(error) = result.add_sheet(Sheet::Model(sheet)) {
            errors.push(entry("unknown-variable", None, error.to_string()));
        }
    }

    if !errors.is_empty() {
        let error = ConversionError::new(errors).expect("errors are not empty");
        return Err(error);
    }

    Ok(Conversion::new(result, ConversionReport::new(report)))
}

/// Reads a TabularQual model into the common model. See the [module documentation](self).
///
/// ```
/// use biodivine_lib_io_logical::{VariableName, tabular_qual};
/// use biodivine_lib_io_tabular_qual::TabularQualModel;
///
/// let source = TabularQualModel::parse(
///     "=== Species.csv\nSpecies_ID,Name,MaxLevel\nCI,CI,3\nCro,Cro,3\n\n\
///      === Transitions.csv\nTarget,Level,Rule\n\
///      Cro,3,!CI\nCro,2,!CI:2\nCro,1,!CI:3\n",
/// )
/// .expect("valid")
/// .into_value();
///
/// let conversion = tabular_qual::to_logical(&source).expect("a valid model");
/// // The three rows of Cro are one update function with the terms by descending level.
/// let cro = conversion
///     .value()
///     .find_variable(&VariableName::new("Cro").unwrap())
///     .unwrap();
/// let terms = cro.update_function().terms().unwrap();
/// assert_eq!(terms.len(), 3);
/// // The overlapping terms are the format's own example; reading keeps them, and the disjoint
/// // rewrite of the export separates them (see `from_logical`).
/// assert!(conversion.report().entries().is_empty());
/// ```
pub fn to_logical(model: &TabularQualModel) -> Result<Conversion<LogicalModel>, ConversionError> {
    let mut report: Vec<ReportEntry> = Vec::new();
    let mut errors: Vec<ReportEntry> = Vec::new();
    let mut logical = LogicalModel::new();

    let species_sheet = model.species_sheet();

    // The species, in sheet order.
    let mut has_compartments = false;
    let mut has_types = false;
    let mut has_comments = false;
    if let Some(sheet) = species_sheet {
        for species in sheet.entries() {
            let identifier = match species.id().or_else(|| species.name()) {
                Some(text) => text,
                None => {
                    errors.push(entry(
                        "invalid-name",
                        None,
                        "a species has neither an id nor a name",
                    ));
                    continue;
                }
            };
            let Ok(name) = VariableName::new(identifier) else {
                errors.push(entry(
                    "invalid-name",
                    None,
                    format!("the species `{identifier}` has an empty identifier"),
                ));
                continue;
            };
            if logical.find_variable(&name).is_some() {
                errors.push(entry(
                    "duplicate-variable",
                    Some(name.clone()),
                    format!("the species `{identifier}` resolves to the same identifier twice"),
                ));
                continue;
            }
            let mut variable = Variable::new(name.clone());
            if let (Some(id), Some(display)) = (species.id(), species.name())
                && id != display
            {
                variable.set_display_name(display);
            }
            let maximum = species.max_level().map_or(1, |level| level.value());
            if let Err(error) = variable.set_max_level(Level::new(maximum)) {
                errors.push(entry("invalid-name", Some(name.clone()), error.to_string()));
                continue;
            }
            if let Some(initial) = species.initial_level()
                && let Err(error) = variable.set_initial_level(Level::new(initial.value()))
            {
                errors.push(entry(
                    "level-out-of-range",
                    Some(name.clone()),
                    format!(
                        "the `InitialLevel` of the species `{identifier}` is above its `MaxLevel`: \
                         {error}"
                    ),
                ));
                continue;
            }
            let mut annotations = Annotations::new();
            for pair in species.annotations() {
                annotations.add_qualifier(Annotation::new(pair.relation(), pair.identifier()));
            }
            for note in species.notes() {
                annotations.add_note(note.clone());
            }
            variable.set_annotations(annotations);
            if let Err(error) = logical.add_variable(variable) {
                errors.push(entry("invalid-name", Some(name.clone()), error.to_string()));
                continue;
            }
            if species.compartment().is_some() {
                has_compartments = true;
            }
            if species.species_type().is_some() {
                has_types = true;
            }
            if species.comments().is_some() {
                has_comments = true;
            }
            if species
                .constant()
                .is_some_and(|constant| constant.trim().eq_ignore_ascii_case("true"))
            {
                report.push(entry(
                    "constant-species",
                    Some(name.clone()),
                    format!(
                        "the species `{identifier}` is marked `Constant`: its level never changes; \
                         the common model holds it as a variable without an update function"
                    ),
                ));
            }
        }
    }
    if has_compartments {
        report.push(entry(
            "compartment-dropped",
            None,
            "the species carry compartments; the common model has no place for them",
        ));
    }
    if has_types {
        report.push(entry(
            "species-type-dropped",
            None,
            "the species carry a `Type`; the common model has no place for it",
        ));
    }
    if has_comments {
        report.push(entry(
            "comments-dropped",
            None,
            "the sheets hold `Comments` cells; the common model has no place for them",
        ));
    }

    // The rules: the rows of one target form one update function, terms by descending level.
    let mut transition_ids: Vec<(String, Vec<String>)> = Vec::new();
    if let Some(sheet) = model.transitions_sheet() {
        for function in sheet.update_functions() {
            let Some(species) = species_sheet.and_then(|sheet| sheet.resolve(function.target()))
            else {
                errors.push(entry(
                    "unknown-species",
                    None,
                    format!(
                        "a rule targets `{}`, which the Species sheet does not declare",
                        function.target()
                    ),
                ));
                continue;
            };
            let Some(target) = species_identifier(species) else {
                errors.push(entry(
                    "unknown-species",
                    None,
                    format!(
                        "a rule targets `{}`, whose species has neither an id nor a name",
                        function.target()
                    ),
                ));
                continue;
            };
            let mut terms: Vec<Term> = Vec::new();
            let mut failed = false;
            for term in function.terms() {
                let condition = rule_to_condition(
                    term.rule(),
                    species_sheet.expect("the target resolved, so the sheet exists"),
                    &target,
                    &mut report,
                    &mut errors,
                );
                match condition {
                    Some(condition) => {
                        terms.push(Term::new(Level::new(term.level().value()), condition))
                    }
                    None => failed = true,
                }
            }
            if failed {
                continue;
            }
            // The ids and names of the rows of this target, which the common model has no
            // place for.
            let mut metadata: Vec<String> = Vec::new();
            for row in sheet
                .entries()
                .iter()
                .filter(|row| row.target() == function.target())
            {
                if let Some(id) = row.id() {
                    metadata.push(format!("id `{id}`"));
                }
                if let Some(name) = row.name() {
                    metadata.push(format!("name `{name}`"));
                }
            }
            if !metadata.is_empty() {
                transition_ids.push((target.as_str().to_owned(), metadata));
            }
            let update = UpdateFunction::Specified {
                terms,
                default_level: Level::new(0),
            };
            // Two different target strings can resolve to the same species (an id in one row,
            // the name in another); the species holds one update function, so the first group
            // wins and the rest is reported, the way the SBML converter reports it.
            if logical
                .find_variable(&target)
                .is_some_and(|variable| !variable.update_function().is_unknown())
            {
                report.push(entry(
                    "multiple-transitions",
                    Some(target.clone()),
                    format!(
                        "the rules targeted `{}` under more than one name; the first group wins \
                         and the rest is not read",
                        function.target()
                    ),
                ));
                continue;
            }
            if let Err(error) = logical.set_update_function(&target, update) {
                errors.push(entry(
                    "level-out-of-range",
                    Some(target.clone()),
                    format!(
                        "the rules of `{}` cannot be held: {error}",
                        function.target()
                    ),
                ));
                continue;
            }
            // The annotations and notes of the rows join the annotations of the variable they
            // target, the way the SBML converter collects the notes of a transition into its
            // outputs: the placement changes, nothing is lost.
            if let Some(variable) = logical.find_variable_mut(&target) {
                let mut annotations = variable.annotations().clone();
                for row in sheet
                    .entries()
                    .iter()
                    .filter(|row| row.target() == function.target())
                {
                    for pair in row.annotations() {
                        annotations
                            .add_qualifier(Annotation::new(pair.relation(), pair.identifier()));
                    }
                    for note in row.notes() {
                        annotations.add_note(note.clone());
                    }
                }
                variable.set_annotations(annotations);
            }
        }
    }
    for (target, metadata) in &transition_ids {
        let Ok(name) = VariableName::new(target.clone()) else {
            continue;
        };
        report.push(entry(
            "transition-id-dropped",
            Some(name),
            format!(
                "the rows of `{target}` carry the transition metadata {}; the common model has \
                 no place for it",
                metadata.join(", ")
            ),
        ));
    }

    // The interactions become regulations; their annotations and notes join the annotations of
    // the variable they target, the way the SBML converter collects the notes of a transition.
    if let Some(sheet) = model.interactions_sheet() {
        for interaction in sheet.entries() {
            let mut endpoints: Vec<(VariableName, &Interaction)> = Vec::new();
            for (role, reference) in [
                ("target", interaction.target()),
                ("source", interaction.source()),
            ] {
                let Some(species) = species_sheet.and_then(|sheet| sheet.resolve(reference)) else {
                    errors.push(entry(
                        "unknown-species",
                        None,
                        format!(
                            "an interaction names the {role} `{reference}`, which the Species \
                             sheet does not declare"
                        ),
                    ));
                    continue;
                };
                match species_identifier(species) {
                    Some(name) => endpoints.push((name, interaction)),
                    None => errors.push(entry(
                        "unknown-species",
                        None,
                        format!(
                            "an interaction names the {role} `{reference}`, whose species has \
                             neither an id nor a name"
                        ),
                    )),
                }
            }
            if endpoints.len() != 2 {
                continue;
            }
            // The endpoints were collected in the order target, source.
            let (target, interaction) = endpoints[0].clone();
            let (source, _) = endpoints[1].clone();
            let sign = match interaction.sign() {
                None => Sign::Unknown,
                Some(text) => match text.parse::<SheetSign>() {
                    Ok(SheetSign::Positive) => Sign::Positive,
                    Ok(SheetSign::Negative) => Sign::Negative,
                    Ok(SheetSign::Dual) => Sign::Dual,
                    Ok(SheetSign::Unknown) => Sign::Unknown,
                    Err(_) => {
                        report.push(entry(
                            "invalid-sign",
                            Some(target.clone()),
                            format!(
                                "the interaction `{source} → {target}` has the sign `{text}`, \
                                 which is outside the controlled vocabulary; the regulation takes \
                                 the unknown sign"
                            ),
                        ));
                        Sign::Unknown
                    }
                },
            };
            let regulation = Regulation::new(source, target.clone()).with_sign(sign);
            if let Err(error) = logical.add_regulation(regulation) {
                errors.push(entry("unknown-species", None, error.to_string()));
                continue;
            }
            let Some(variable) = logical.find_variable_mut(&target) else {
                continue;
            };
            let mut annotations = variable.annotations().clone();
            for pair in interaction.annotations() {
                annotations.add_qualifier(Annotation::new(pair.relation(), pair.identifier()));
            }
            for note in interaction.notes() {
                annotations.add_note(note.clone());
            }
            variable.set_annotations(annotations);
        }
    }

    // The metadata of the model.
    let mut unknown_content: Vec<&str> = Vec::new();
    for sheet in model.sheets() {
        if matches!(sheet, Sheet::Other(_)) {
            unknown_content.push(sheet.name());
        }
    }
    if species_has_unknown_content(species_sheet) {
        unknown_content.push("Species");
    }
    if let Some(sheet) = model.transitions_sheet()
        && sheet
            .entries()
            .iter()
            .any(|row| row.unknown_cells().iter().any(|cell| !cell.is_empty()))
    {
        unknown_content.push("Transitions");
    }
    if let Some(sheet) = model.interactions_sheet()
        && sheet
            .entries()
            .iter()
            .any(|row| row.unknown_cells().iter().any(|cell| !cell.is_empty()))
    {
        unknown_content.push("Interactions");
    }
    if let Some(sheet) = model.model_sheet() {
        let mut has_identity = false;
        let mut has_version = false;
        let mut model_annotations = Annotations::new();
        if let Some(value) = sheet.source() {
            for identifier in split_identifiers(value) {
                model_annotations.add_qualifier(Annotation::new("is", identifier));
            }
        }
        for value in sheet.field("Publication").into_iter() {
            for identifier in split_identifiers(value) {
                model_annotations.add_qualifier(Annotation::new("isDescribedBy", identifier));
            }
        }
        for field in ["Origin_publication", "Origin_model"] {
            for value in sheet.field(field).into_iter() {
                for identifier in split_identifiers(value) {
                    model_annotations.add_qualifier(Annotation::new("isDerivedFrom", identifier));
                }
            }
        }
        for value in sheet.taxon().into_iter() {
            for identifier in split_identifiers(value) {
                model_annotations.add_qualifier(Annotation::new("hasTaxon", identifier));
            }
        }
        for value in sheet.biological_process().into_iter() {
            for identifier in split_identifiers(value) {
                model_annotations.add_qualifier(Annotation::new("isVersionOf", identifier));
            }
        }
        for value in sheet.creators() {
            if !value.trim().is_empty() {
                model_annotations.add_creator(parse_person(value));
            }
        }
        for value in sheet.contributors() {
            if !value.trim().is_empty() {
                model_annotations.add_contributor(parse_person(value));
            }
        }
        if let Some(created) = non_empty(sheet.created()) {
            model_annotations.set_created(Some(created));
        }
        if let Some(modified) = non_empty(sheet.modified()) {
            model_annotations.set_modified(Some(modified));
        }
        for note in sheet.notes() {
            model_annotations.add_note(note);
        }
        if sheet.model_id().is_some() || sheet.name().is_some() {
            has_identity = true;
        }
        if non_empty(sheet.version()).is_some() {
            has_version = true;
        }
        for field in sheet.fields() {
            if !is_known_model_field(field.key()) {
                unknown_content.push("Model");
                break;
            }
        }
        if has_identity {
            report.push(entry(
                "model-identity-dropped",
                None,
                "the Model sheet holds a `Model_ID` or a `Name`; the common model has no place \
                 for the identity of the model",
            ));
        }
        if has_version {
            report.push(entry(
                "model-version-dropped",
                None,
                "the Model sheet holds a `Version`; the common model has no place for it",
            ));
        }
        logical.set_annotations(model_annotations);
    }
    if !unknown_content.is_empty() {
        report.push(entry(
            "unknown-content-dropped",
            None,
            format!(
                "the sheets {} hold content the common model has no place for; it is not \
                 converted",
                unknown_content.join(", ")
            ),
        ));
    }

    if !errors.is_empty() {
        let error = ConversionError::new(errors).expect("errors are not empty");
        return Err(error);
    }

    Ok(Conversion::new(logical, ConversionReport::new(report)))
}
// ---------------------------------------------------------------------------------------------
// The rule walk: format rules into conditions and back
// ---------------------------------------------------------------------------------------------

/// The identifier of a species: its id when it has one, its name otherwise.
fn species_identifier(species: &Species) -> Option<VariableName> {
    VariableName::new(species.id().or_else(|| species.name())?.to_owned()).ok()
}

/// One step of the iterative walk of a rule tree.
enum Step<'a> {
    /// The sub-expression at this position.
    Visit(&'a Expression),
    /// Negate the condition on top of the value stack.
    Negate,
    /// Conjoin or disjoin the two conditions on top of the value stack; `true` is `&`, `false`
    /// is `|`.
    Combine(bool),
    /// Expand the two conditions on top of the value stack into the Boolean structure `^`
    /// means: `(a & !b) | (!a & b)`.
    Xor,
}

/// One rule of the Transitions sheet as a condition.
///
/// A bare name is the species at level 1 or more; `TRUE`/`FALSE` and the numbers are the
/// constants they mean; a comparison is an atomic term; `!` negates; `&` and `|` conjoin and
/// disjoin; `^` is expanded into the structure it means and reported; `!=` is expanded into the
/// negated equality it means and reported. The walk is iterative, so a chain of a hundred
/// thousand operators is safe. Returns `None` after pushing the problem onto `errors`.
fn rule_to_condition(
    rule: &Expression,
    species_sheet: &SpeciesSheet,
    target: &VariableName,
    report: &mut Vec<ReportEntry>,
    errors: &mut Vec<ReportEntry>,
) -> Option<Condition> {
    let errors_before = errors.len();
    let mut stack = vec![Step::Visit(rule)];
    let mut values: Vec<Condition> = Vec::new();
    while let Some(step) = stack.pop() {
        match step {
            Step::Visit(expression) => match expression {
                Expression::Identifier { name, .. } => {
                    if let Some(species) = species_sheet.resolve(name) {
                        match species_identifier(species) {
                            Some(variable) => values.push(Condition::comparison(
                                variable,
                                ComparisonOperator::GreaterOrEqual,
                                Level::new(1),
                            )),
                            None => errors.push(entry(
                                "unknown-species",
                                Some(target.clone()),
                                format!(
                                    "the rule of `{target}` names `{name}`, whose species has \
                                     neither an id nor a name"
                                ),
                            )),
                        }
                    } else if name == "TRUE" || name == "FALSE" {
                        values.push(if name == "TRUE" {
                            Condition::True
                        } else {
                            Condition::False
                        });
                    } else {
                        errors.push(entry(
                            "unknown-species",
                            Some(target.clone()),
                            format!(
                                "the rule of `{target}` names `{name}`, which the Species sheet \
                                 does not declare"
                            ),
                        ));
                    }
                }
                Expression::Literal { text, .. } => match literal_value(text) {
                    Some(value) => values.push(value),
                    None => errors.push(entry(
                        "invalid-rule",
                        Some(target.clone()),
                        format!(
                            "the rule of `{target}` holds the constant `{text}`, which is \
                                 neither a level nor TRUE nor FALSE"
                        ),
                    )),
                },
                Expression::Prefix { operator, operand } if operator == "!" => {
                    stack.push(Step::Negate);
                    stack.push(Step::Visit(operand));
                }
                Expression::Infix {
                    left,
                    operator,
                    right,
                } if operator == "&" => {
                    stack.push(Step::Combine(true));
                    stack.push(Step::Visit(right));
                    stack.push(Step::Visit(left));
                }
                Expression::Infix {
                    left,
                    operator,
                    right,
                } if operator == "|" => {
                    stack.push(Step::Combine(false));
                    stack.push(Step::Visit(right));
                    stack.push(Step::Visit(left));
                }
                Expression::Infix {
                    left,
                    operator,
                    right,
                } if operator == "^" => {
                    stack.push(Step::Xor);
                    stack.push(Step::Visit(right));
                    stack.push(Step::Visit(left));
                }
                Expression::Infix {
                    left,
                    operator,
                    right,
                } if is_comparison(operator) => {
                    let variable = match &**left {
                        Expression::Identifier { name, .. } => {
                            species_sheet.resolve(name).and_then(species_identifier)
                        }
                        _ => None,
                    };
                    let Some(variable) = variable else {
                        errors.push(entry(
                            "invalid-rule",
                            Some(target.clone()),
                            format!(
                                "the rule of `{target}` compares something that is not a species \
                                 with `{operator}`"
                            ),
                        ));
                        continue;
                    };
                    let level = match &**right {
                        Expression::Literal { text, .. } => text.parse::<u32>().ok(),
                        _ => None,
                    };
                    let Some(level) = level else {
                        errors.push(entry(
                            "invalid-rule",
                            Some(target.clone()),
                            format!(
                                "the rule of `{target}` compares the level of `{variable}` with \
                                 a value that is not a number"
                            ),
                        ));
                        continue;
                    };
                    let operator = match operator.as_str() {
                        ">=" => ComparisonOperator::GreaterOrEqual,
                        ">" => ComparisonOperator::Greater,
                        "<=" => ComparisonOperator::LessOrEqual,
                        "<" => ComparisonOperator::Less,
                        "=" | "==" => ComparisonOperator::Equal,
                        "!=" => {
                            // The common condition has no `!=`; the negated equality means the
                            // same and is reported as the expansion it is.
                            report.push(entry(
                                "operator-expanded",
                                Some(target.clone()),
                                format!(
                                    "the comparison `!=` of the rule of `{target}` was expanded \
                                     into its negated equality"
                                ),
                            ));
                            values.push(Condition::comparison(
                                variable,
                                ComparisonOperator::Equal,
                                Level::new(level),
                            ));
                            stack.push(Step::Negate);
                            continue;
                        }
                        other => {
                            errors.push(entry(
                                "invalid-rule",
                                Some(target.clone()),
                                format!("the rule of `{target}` holds the operator `{other}`"),
                            ));
                            continue;
                        }
                    };
                    values.push(Condition::comparison(variable, operator, Level::new(level)));
                }
                Expression::Infix { operator, .. } => errors.push(entry(
                    "invalid-rule",
                    Some(target.clone()),
                    format!("the rule of `{target}` holds the operator `{operator}`"),
                )),
                Expression::Prefix {
                    operator,
                    operand: _,
                } => errors.push(entry(
                    "invalid-rule",
                    Some(target.clone()),
                    format!("the rule of `{target}` holds the operator `{operator}`"),
                )),
                Expression::Call { name, .. } => errors.push(entry(
                    "function-not-expressible",
                    Some(target.clone()),
                    format!(
                        "the rule of `{target}` calls `{name}`, which the format has no syntax \
                         for"
                    ),
                )),
                // The rule parser of the format never builds a conditional, so this branch is
                // unreachable for a parsed rule; it keeps the walk total.
                Expression::Conditional { .. } => errors.push(entry(
                    "invalid-rule",
                    Some(target.clone()),
                    format!(
                        "the rule of `{target}` holds a conditional expression, which the \
                         format has no syntax for"
                    ),
                )),
            },
            Step::Negate => {
                let condition = values.pop()?;
                values.push(!condition);
            }
            Step::Combine(conjunction) => {
                let right = values.pop()?;
                let left = values.pop()?;
                values.push(if conjunction {
                    Condition::and(vec![left, right])
                } else {
                    Condition::or(vec![left, right])
                });
            }
            Step::Xor => {
                let right = values.pop()?;
                let left = values.pop()?;
                report.push(entry(
                    "operator-expanded",
                    Some(target.clone()),
                    format!(
                        "the operator `^` of the rule of `{target}` was expanded into the Boolean \
                         structure it means"
                    ),
                ));
                values.push(Condition::or(vec![
                    Condition::and(vec![left.clone(), !right.clone()]),
                    Condition::and(vec![!left, right]),
                ]));
            }
        }
    }
    if errors.len() != errors_before {
        return None;
    }
    match values.len() {
        1 => values.pop(),
        _ => {
            errors.push(entry(
                "invalid-rule",
                Some(target.clone()),
                format!("the rule of `{target}` did not produce one condition"),
            ));
            None
        }
    }
}

/// Whether `operator` is one of the comparison operators of the format.
fn is_comparison(operator: &str) -> bool {
    matches!(operator, ">=" | ">" | "<=" | "<" | "=" | "==" | "!=")
}

/// The constant a literal holds: the two keywords and the numbers (`0` false, every other
/// number true, the reading the format's own conversion to SBML gives them).
fn literal_value(text: &str) -> Option<Condition> {
    match text {
        "TRUE" => Some(Condition::True),
        "FALSE" => Some(Condition::False),
        _ => {
            let value: u32 = text.parse().ok()?;
            Some(if value == 0 {
                Condition::False
            } else {
                Condition::True
            })
        }
    }
}

/// One step of the iterative build of a rule tree from a condition.
enum BuildStep<'a> {
    Visit(&'a Condition),
    /// Negate the expression on top of the value stack.
    Negate,
    /// Fold the `count` expressions on top of the value stack to the left with `&` (`true`) or
    /// `|` (`false`).
    Fold {
        count: usize,
        conjunction: bool,
    },
}

/// The condition as a rule tree of the format, with the smallest number of parentheses that
/// makes the printing parse back to the same tree.
///
/// A comparison of level 1 with `>=` is the bare name it means; `=` is the canonical spelling
/// of the equality. The build is iterative, so a chain of a hundred thousand operators is safe.
fn condition_to_expression(condition: &Condition) -> Result<Expression, ReportEntry> {
    let mut stack = vec![BuildStep::Visit(condition)];
    let mut values: Vec<Expression> = Vec::new();
    while let Some(step) = stack.pop() {
        match step {
            BuildStep::Visit(condition) => match condition {
                Condition::True => values.push(Expression::literal("TRUE", built_span())),
                Condition::False => values.push(Expression::literal("FALSE", built_span())),
                Condition::Comparison {
                    variable,
                    operator,
                    level,
                } => {
                    if *operator == ComparisonOperator::GreaterOrEqual && level.value() == 1 {
                        values.push(Expression::identifier(variable.as_str(), built_span()));
                    } else {
                        let symbol = match operator {
                            ComparisonOperator::Less => "<",
                            ComparisonOperator::LessOrEqual => "<=",
                            ComparisonOperator::Equal => "=",
                            ComparisonOperator::GreaterOrEqual => ">=",
                            ComparisonOperator::Greater => ">",
                        };
                        values.push(Expression::infix(
                            Expression::identifier(variable.as_str(), built_span()),
                            symbol,
                            Expression::literal(level.value().to_string(), built_span()),
                        ));
                    }
                }
                Condition::Not(inner) => {
                    stack.push(BuildStep::Negate);
                    stack.push(BuildStep::Visit(inner));
                }
                Condition::And(children) | Condition::Or(children) => {
                    let conjunction = matches!(condition, Condition::And(_));
                    if children.is_empty() {
                        values.push(if conjunction {
                            Expression::literal("TRUE", built_span())
                        } else {
                            Expression::literal("FALSE", built_span())
                        });
                        continue;
                    }
                    if children.len() == 1 {
                        stack.push(BuildStep::Visit(&children[0]));
                        continue;
                    }
                    stack.push(BuildStep::Fold {
                        count: children.len(),
                        conjunction,
                    });
                    for child in children.iter().rev() {
                        stack.push(BuildStep::Visit(child));
                    }
                }
                Condition::Call { function, .. } => {
                    return Err(entry(
                        "function-not-expressible",
                        None,
                        format!(
                            "the condition calls `{function}`, which the format has no syntax for"
                        ),
                    ));
                }
            },
            BuildStep::Negate => {
                let Some(operand) = values.pop() else {
                    return Err(entry(
                        "invalid-rule",
                        None,
                        "the condition holds a negation without an operand",
                    ));
                };
                values.push(Expression::prefix("!", operand));
            }
            BuildStep::Fold { count, conjunction } => {
                if values.len() < count {
                    return Err(entry(
                        "invalid-rule",
                        None,
                        "the condition holds an operator without its operands",
                    ));
                }
                let parts: Vec<Expression> = values.drain((values.len() - count)..).collect();
                let symbol = if conjunction { "&" } else { "|" };
                let mut iter = parts.into_iter();
                let mut folded = iter
                    .next()
                    .expect("the operands were just checked to be there");
                for operand in iter {
                    folded = Expression::infix(folded, symbol, operand);
                }
                values.push(folded);
            }
        }
    }
    values
        .pop()
        .ok_or_else(|| entry("invalid-rule", None, "the condition built no rule tree"))
}

// ---------------------------------------------------------------------------------------------
// The Model sheet: people, identifiers and known fields
// ---------------------------------------------------------------------------------------------

/// Whether `text` is a spreadsheet identifier (the specification calls it an SBML SId): ASCII,
/// a letter or `_` first, then letters, digits and `_`.
fn is_sheet_identifier(text: &str) -> bool {
    let mut chars = text.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// The comma-separated identifiers of one cell, trimmed, in order; an empty cell holds none.
fn split_identifiers(value: &str) -> impl Iterator<Item = &str> {
    value
        .split(',')
        .map(str::trim)
        .filter(|text| !text.is_empty())
}

/// The value when it is not empty after trimming.
fn non_empty(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|text| !text.is_empty())
}

/// One person of a `Creator` or `Contributor` cell: `[family name, given name, "organization",
/// email]`, comma-separated, the organization in double quotes so that it may hold commas. The
/// quotes are notation; the parts keep their positions, so an empty slot stays a slot.
fn parse_person(text: &str) -> Person {
    let mut parts: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    for character in text.chars() {
        match character {
            '"' => in_quotes = !in_quotes,
            ',' if !in_quotes => {
                parts.push(current.trim().to_owned());
                current = String::new();
            }
            _ => current.push(character),
        }
    }
    if !current.trim().is_empty() {
        parts.push(current.trim().to_owned());
    }
    let mut person = Person::new();
    if let Some(family) = parts.first().filter(|part| !part.is_empty()) {
        person = person.with_family(family.clone());
    }
    if let Some(given) = parts.get(1).filter(|part| !part.is_empty()) {
        person = person.with_given(given.clone());
    }
    if let Some(organization) = parts.get(2).filter(|part| !part.is_empty()) {
        person = person.with_organization(organization.clone());
    }
    if let Some(email) = parts.get(3).filter(|part| !part.is_empty()) {
        person = person.with_email(email.clone());
    }
    person
}

/// The person as a `Creator` or `Contributor` cell, in the format of [`parse_person`].
fn format_person(person: &Person) -> String {
    let mut parts = vec![
        person.family().unwrap_or("").to_owned(),
        person.given().unwrap_or("").to_owned(),
    ];
    if person.organization().is_some() || person.email().is_some() {
        match person.organization() {
            Some(organization) => parts.push(format!("\"{organization}\"")),
            None => parts.push(String::new()),
        }
    }
    if let Some(email) = person.email() {
        parts.push(email.to_owned());
    }
    parts.join(", ")
}

/// Adds one value to the field `name`, or starts the field when it is not there yet.
fn push_field(fields: &mut Vec<(&'static str, Vec<String>)>, name: &'static str, value: String) {
    match fields.iter_mut().find(|(field, _)| *field == name) {
        Some((_, values)) => values.push(value),
        None => fields.push((name, vec![value])),
    }
}

/// Whether `key` is one of the fields of the Model sheet the format defines.
fn is_known_model_field(key: &str) -> bool {
    const KNOWN: [&str; 12] = [
        "Model_source",
        "Model_ID",
        "Name",
        "Publication",
        "Origin_publication",
        "Origin_model",
        "Taxon",
        "Biological_process",
        "Created",
        "Modified",
        "Version",
        "Comments",
    ];
    if KNOWN.contains(&key) {
        return true;
    }
    for prefix in ["Creator", "Contributor", "Notes"] {
        if let Some(suffix) = key.strip_prefix(prefix)
            && (suffix.is_empty()
                || (suffix.bytes().all(|b| b.is_ascii_digit()) && !suffix.is_empty()))
        {
            return true;
        }
    }
    false
}

/// Whether any species row holds a cell of an unknown column.
fn species_has_unknown_content(species_sheet: Option<&SpeciesSheet>) -> bool {
    species_sheet.is_some_and(|sheet| {
        sheet
            .entries()
            .iter()
            .any(|species| species.unknown_cells().iter().any(|cell| !cell.is_empty()))
    })
}
