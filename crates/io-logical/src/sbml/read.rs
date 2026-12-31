//! Reads the elements of a document.

use super::annotation::{Description, read_annotation, read_notes};
use super::formula::{Constant, FormulaError, FormulaReader};
use super::{CREATED, ID, MODIFIED, VERSION, VERSION_NOTE, element_name};
use crate::conversion::boolean::Expansion;
use crate::conversion::levels::{find_starts, max_levels};
use crate::conversion::log::{Log, count_items};
use crate::conversion::regulations::merge_regulations;
use crate::logical_model::declarations::Declarations;
use crate::logical_model::validation::find_conflict;
use crate::{
    Annotations, Condition, Conversion, ConversionError, Essentiality, Level, LevelExpression,
    LogicalModel, Property, Regulation, Sign, Term, UpdateFunction, Variable, VariableName,
};
use biodivine_lib_sbml::qual::{self, TransitionInputEffect, TransitionOutputEffect};
use biodivine_lib_sbml::xml::{XmlElement, XmlPropertyType};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// The content of a document that the common model does not have.
#[derive(Default)]
pub(super) struct Losses {
    /// The number of elements with each name.
    elements: BTreeMap<String, usize>,
    /// The number of notes that have more than plain paragraphs.
    pub(super) formatted_notes: usize,
    attributes: BTreeMap<String, usize>,
    moved_annotations: usize,
    /// The number of creators and contributors of elements other than the model.
    pub(super) people: usize,
    /// The number of dates of transitions whose variable already has a date.
    dates: usize,
}

impl Losses {
    /// Counts an element that is not read.
    pub(super) fn drop_element(&mut self, element: &XmlElement) {
        *self.elements.entry(element.full_name()).or_default() += 1;
    }

    /// Counts the attributes that are not read.
    fn drop_attributes(&mut self, element: &XmlElement, known: &[&str]) {
        for name in element.attributes().keys() {
            let name = name.local_name_str();
            // The identifiers have no meaning when nothing refers to them.
            if !matches!(name, "id" | "metaid") && !known.contains(&name) {
                let name = format!("{} {name}", element.tag_name());
                *self.attributes.entry(name).or_default() += 1;
            }
        }
    }

    fn report(&self, log: &mut Log) {
        for (name, count) in &self.elements {
            log.dropped("elements-dropped", *count, &format!("`{name}` element"));
        }
        for (name, count) in &self.attributes {
            log.dropped("attributes-dropped", *count, &format!("`{name}` attribute"));
        }
        if self.formatted_notes > 0 {
            let message = format!(
                "the formatting of notes is not included (elements with notes: {})",
                self.formatted_notes
            );
            log.report("formatting-dropped", None, message);
        }
        if self.moved_annotations > 0 {
            let message = format!(
                "the variables have the annotations of their transitions, outputs and terms \
                 (count: {})",
                self.moved_annotations
            );
            log.report("annotations-moved", None, message);
        }
        log.dropped_history(self.people);
        log.dropped("annotations-dropped", self.dates, "transition date");
    }
}

struct Input {
    /// The position of the variable.
    source: usize,
    sign: Sign,
    threshold: Option<Level>,
    essentiality: Essentiality,
    annotations: Annotations,
}

pub(super) struct Reader {
    log: Log,
    losses: Losses,
    model: LogicalModel,
    /// The position of the variable for the identifier of each species.
    species: HashMap<String, usize>,
    /// The variables for which the document does not give the maximum level.
    without_maximum: HashSet<usize>,
    constant: HashSet<usize>,
    /// The variables that are the output of a transition.
    targets: HashSet<usize>,
    regulations: Vec<Regulation>,
    /// The thresholds of the inputs for each target and source.
    thresholds: BTreeMap<(usize, usize), BTreeSet<Level>>,
    expansion: Expansion,
}

impl Reader {
    const INVALID: &'static str = "invalid-document";

    pub(super) fn new() -> Self {
        Self {
            log: Log::default(),
            losses: Losses::default(),
            model: LogicalModel::new(),
            species: HashMap::new(),
            without_maximum: HashSet::new(),
            constant: HashSet::new(),
            targets: HashSet::new(),
            regulations: Vec::new(),
            thresholds: BTreeMap::new(),
            expansion: Expansion::new(),
        }
    }

    pub(super) fn read(
        mut self,
        root: &XmlElement,
    ) -> Result<Conversion<LogicalModel>, ConversionError> {
        let mut models = Vec::new();
        for child in root.child_elements() {
            match element_name(&child).as_str() {
                "model" => models.push(child),
                _ => self.losses.drop_element(&child),
            }
        }
        match models.as_slice() {
            [model] => self.read_model(model),
            _ => {
                let message = format!("the document has {} models instead of one", models.len());
                self.log.error(Self::INVALID, None, message);
            }
        }
        self.log.check()?;
        let positions = 0..self.model.variables.len();
        for position in positions.filter(|it| self.without_maximum.contains(it)) {
            let variable = &self.model.variables[position];
            let message = format!(
                "the document does not give the maximum level; it is {}, the highest level that \
                 is mentioned",
                variable.max_level()
            );
            self.log
                .report("maximum-level-assumed", Some(variable.name()), message);
        }
        for (position, variable) in self.model.variables.iter_mut().enumerate() {
            if !self.targets.contains(&position) {
                variable
                    .set_update_function(Some(variable.identity()))
                    .expect("the function selects only levels of the variable");
            }
        }
        self.log.check_structure(&self.model)?;
        self.model.regulations = merge_regulations(&self.regulations, &mut self.log);
        self.report_thresholds();
        self.report_conflicts()?;

        self.losses.report(&mut self.log);
        let nodes = root.element().descendants();
        let comments = nodes.iter().filter(|it| it.comment().is_some()).count();
        self.log.dropped("comments-dropped", comments, "comment");
        self.log.finish(self.model)
    }

    /// Reports the thresholds that do not follow from the update functions.
    fn report_thresholds(&mut self) {
        let max_levels = max_levels(&self.model);
        let mut used_by_target = HashMap::new();
        for ((target, source), thresholds) in &self.thresholds {
            let target = &self.model.variables[*target];
            let source = self.model.variables[*source].name();
            let used = used_by_target
                .entry(target.name())
                .or_insert_with(|| find_starts(target, &max_levels));
            let is_known = |level: &Level| match used.get(source) {
                Some(levels) => levels.contains(&level.value()),
                // The lowest thresholds do not say anything.
                None => *level <= Level::ONE,
            };
            if !thresholds.iter().all(is_known) {
                let message = format!(
                    "the threshold of the input `{source}` is not a level that the update function \
                     uses, so it is not included"
                );
                self.log
                    .report("thresholds-dropped", Some(target.name()), message);
            }
        }
    }

    /// Reports terms that hold at the same time, because the format does not say which one is used.
    /// One pair of terms for each function is enough.
    fn report_conflicts(&mut self) -> Result<(), ConversionError> {
        let declarations = Declarations::new(&self.model);
        for variable in self.model.variables() {
            match find_conflict(
                variable,
                &declarations,
                LogicalModel::DEFAULT_ANALYSIS_LIMIT,
            ) {
                Ok(Some(issue)) => {
                    let message = issue.to_string();
                    self.log
                        .report(issue.code(), Some(variable.name()), message);
                }
                Ok(None) => {}
                Err(_) => {
                    self.log.cancelled();
                    return self.log.check();
                }
            }
        }
        Ok(())
    }

    fn read_model(&mut self, model: &XmlElement) {
        self.losses.drop_attributes(model, &["name"]);
        let mut description = Description::default();
        let mut species = Vec::new();
        let mut transitions = Vec::new();
        for child in model.child_elements() {
            match element_name(&child).as_str() {
                "listOfQualitativeSpecies" => {
                    species.extend(self.items(&child, &["qualitativeSpecies"]));
                }
                "listOfTransitions" => transitions.extend(self.items(&child, &["transition"])),
                // Every document needs a compartment, so this one has no information.
                "listOfCompartments" if is_plain_compartment(&child) => {}
                _ => self.read_annotations(&child, &mut description),
            }
        }
        let mut annotations = description.annotations;
        let attribute = |name: &str| model.get_attribute(name).filter(|it| !it.is_empty());
        let id = attribute("id").map(|id| Property::new([ID], id));
        annotations.properties.extend(id);
        let version = |note: &String| Some(note.strip_prefix(VERSION_NOTE)?.trim().to_owned());
        // The version is written as the last note.
        let mut notes = annotations.notes.iter().enumerate().rev();
        if let Some((index, version)) = notes.find_map(|(index, it)| Some((index, version(it)?))) {
            annotations.notes.remove(index);
            let version = Property::new([VERSION], version);
            annotations.properties.push(version);
        }
        *self.model.annotations_mut() = annotations;
        *self.model.history_mut() = description.history;
        self.model.set_name(attribute("name"));
        for (index, species) in species.iter().enumerate() {
            self.read_species(species, &describe(species, index));
        }
        for (index, transition) in transitions.iter().enumerate() {
            self.read_transition(transition, &describe(transition, index));
        }
    }

    /// The items of a list. Everything else in the list is not read.
    fn items(&mut self, list: &XmlElement, names: &[&str]) -> Vec<XmlElement> {
        let (items, other): (Vec<_>, Vec<_>) = list
            .child_elements()
            .into_iter()
            .partition(|it| names.contains(&element_name(it).as_str()));
        other.iter().for_each(|it| self.losses.drop_element(it));
        items
    }

    /// Reads a child element that has notes or annotations. Other elements are not read.
    fn read_annotations(&mut self, child: &XmlElement, result: &mut Description) {
        match element_name(child).as_str() {
            "notes" => read_notes(child, result, &mut self.losses),
            "annotation" => read_annotation(child, result, &mut self.losses),
            _ => self.losses.drop_element(child),
        }
    }

    /// Reads an attribute. A value that is not valid is an error.
    fn attribute<T: XmlPropertyType>(
        &mut self,
        element: &XmlElement,
        name: &str,
        described: &str,
    ) -> Option<T> {
        let text = element.get_attribute(name)?;
        T::try_get(Some(text.trim())).unwrap_or_else(|_| {
            let message = format!("`{text}` is not a valid value of `{name}` in {described}");
            self.log.error(Self::INVALID, None, message);
            None
        })
    }

    fn level(&mut self, element: &XmlElement, name: &str, described: &str) -> Option<Level> {
        self.attribute(element, name, described).map(Level::new)
    }

    /// Reads an attribute that must be there.
    fn required<T: XmlPropertyType>(
        &mut self,
        element: &XmlElement,
        name: &str,
        described: &str,
    ) -> Option<T> {
        if element
            .get_attribute(name)
            .is_none_or(|it| it.trim().is_empty())
        {
            let message = format!("{described} does not have the attribute `{name}`");
            self.log.error(Self::INVALID, None, message);
            return None;
        }
        self.attribute(element, name, described)
    }

    fn read_species(&mut self, species: &XmlElement, described: &str) {
        let known = [
            "name",
            "compartment",
            "constant",
            "initialLevel",
            "maxLevel",
        ];
        self.losses.drop_attributes(species, &known);
        let Some(id) = self.required::<String>(species, "id", described) else {
            return;
        };
        let mut variable = Variable::new(VariableName::new(&*id).expect("it is not empty"));
        let display_name = species.get_attribute("name");
        variable.set_display_name(display_name.filter(|it| !it.is_empty() && *it != id));
        let mut description = Description::default();
        for child in species.child_elements() {
            self.read_annotations(&child, &mut description);
        }
        *variable.annotations_mut() = description.into_annotations(&mut self.losses);

        let position = self.model.variables.len();
        if self.species.contains_key(&id) {
            let message = format!("there is more than one species `{id}`");
            self.log.error(Self::INVALID, None, message);
            return;
        }
        self.species.insert(id, position);
        if self.attribute(species, "constant", described) == Some(true) {
            self.constant.insert(position);
        }
        self.model.variables.push(variable);
        let maximum = self.level(species, "maxLevel", described);
        if maximum.is_none() {
            self.without_maximum.insert(position);
        }
        self.change(position, |it| {
            it.set_max_level(maximum.unwrap_or(Level::ONE))
        });
        if let Some(initial) = self.level(species, "initialLevel", described) {
            self.mention(position, initial);
            self.change(position, |it| it.set_initial_level(Some(initial)));
        }
    }

    /// Changes a variable. When this is not possible, it is an error.
    fn change(
        &mut self,
        position: usize,
        change: impl FnOnce(&mut Variable) -> Result<(), crate::ModelError>,
    ) {
        let variable = &mut self.model.variables[position];
        if let Err(error) = change(variable) {
            let name = variable.name().clone();
            self.log
                .error(Self::INVALID, Some(&name), error.to_string());
        }
    }

    /// Increases the maximum level of a variable if the document does not give it.
    fn mention(&mut self, position: usize, level: Level) {
        if self.without_maximum.contains(&position)
            && level > self.model.variables[position].max_level()
        {
            self.change(position, |it| it.set_max_level(level));
        }
    }

    fn mention_compared(&mut self, condition: &Condition) {
        if let Condition::Comparison {
            expression: LevelExpression::Variable(variable),
            level,
            ..
        } = condition
        {
            self.mention(self.species[variable.as_str()], *level);
        }
        for child in condition.children() {
            self.mention_compared(child);
        }
    }

    fn read_transition(&mut self, transition: &XmlElement, described: &str) {
        self.losses.drop_attributes(transition, &[]);
        let mut description = Description::default();
        let [mut inputs, mut outputs, mut terms] = [const { Vec::new() }; 3];
        for child in transition.child_elements() {
            match element_name(&child).as_str() {
                "listOfInputs" => inputs.extend(self.items(&child, &["input"])),
                "listOfOutputs" => outputs.extend(self.items(&child, &["output"])),
                "listOfFunctionTerms" => {
                    terms.extend(self.items(&child, &["defaultTerm", "functionTerm"]));
                }
                _ => self.read_annotations(&child, &mut description),
            }
        }
        if outputs.is_empty() {
            let message = format!("{described} has no output, so it is not included");
            self.log.report("transition-dropped", None, message);
            return;
        }
        // The levels that the identifiers of inputs and outputs stand for.
        let mut constants = HashMap::new();
        let mut sources = Vec::new();
        for (index, input) in inputs.iter().enumerate() {
            let described = format!("{} of {described}", describe(input, index));
            sources.extend(self.read_input(input, &described, &mut constants));
        }
        let mut targets = Vec::new();
        for (index, output) in outputs.iter().enumerate() {
            let described = format!("{} of {described}", describe(output, index));
            targets.extend(self.read_output(output, &described, &mut constants));
        }
        let Some(first) = targets.first() else {
            return;
        };
        let first = self.model.variables[*first].name().clone();
        let function = self.read_terms(&terms, &first, described, &mut constants, &mut description);
        for output in &outputs {
            self.drop_output_attributes(output, &constants);
        }
        let annotations = description.into_annotations(&mut self.losses);
        self.losses.moved_annotations += count_items(&annotations);

        let size = |it: &UpdateFunction| it.terms().iter().map(|it| it.condition().size()).sum();
        let size: usize = function.as_ref().map_or(0, size);
        let of_inputs = sources.iter().map(|it| 1 + count_items(&it.annotations));
        let size = size + of_inputs.sum::<usize>() + count_items(&annotations);
        for (index, target) in targets.into_iter().enumerate() {
            if index > 0 && self.expansion.spend(size).is_err() {
                let message = format!("{described} is too large to repeat it for each output");
                self.log.error("function-too-large", None, message);
                return;
            }
            self.set_function(target, function.clone(), described);
            self.add_regulations(target, &sources);
            let of_variable = self.model.variables[target].annotations_mut();
            self.losses.dates += add_annotations(of_variable, annotations.clone());
        }
    }

    fn read_input(
        &mut self,
        input: &XmlElement,
        described: &str,
        constants: &mut HashMap<String, Constant>,
    ) -> Option<Input> {
        let known = [
            "qualitativeSpecies",
            "transitionEffect",
            "thresholdLevel",
            "sign",
            // This is not a part of the format, but AEON writes it.
            "essential",
        ];
        self.losses.drop_attributes(input, &known);
        let mut description = Description::default();
        for child in input.child_elements() {
            self.read_annotations(&child, &mut description);
        }
        let threshold = self.level(input, "thresholdLevel", described);
        if let Some(id) = input.get_attribute("id") {
            constants.insert(id.trim().to_owned(), Constant::new(threshold));
        }
        let effect = self.required(input, "transitionEffect", described);
        if effect == Some(TransitionInputEffect::Consumption) {
            let message = format!(
                "{described} consumes its species, as in a Petri net; the common model cannot \
                 express this"
            );
            self.log.error("effect-not-supported", None, message);
        }
        let sign = match self.attribute(input, "sign", described) {
            Some(qual::Sign::Positive) => Sign::Positive,
            Some(qual::Sign::Negative) => Sign::Negative,
            Some(qual::Sign::Dual) => Sign::Dual,
            Some(qual::Sign::Unknown) | None => Sign::Unrestricted,
        };
        // The value `false` does not say that the function cannot depend on the species.
        let essentiality = match self.attribute(input, "essential", described) {
            Some(true) => Essentiality::Essential,
            Some(false) | None => Essentiality::Unrestricted,
        };
        Some(Input {
            source: self.referenced_species(input, described)?,
            sign,
            threshold,
            essentiality,
            annotations: description.into_annotations(&mut self.losses),
        })
    }

    fn read_output(
        &mut self,
        output: &XmlElement,
        described: &str,
        constants: &mut HashMap<String, Constant>,
    ) -> Option<usize> {
        let mut description = Description::default();
        for child in output.child_elements() {
            self.read_annotations(&child, &mut description);
        }
        let level = self.level(output, "outputLevel", described);
        if let Some(id) = output.get_attribute("id") {
            constants.insert(id.trim().to_owned(), Constant::new(level));
        }
        let effect = self.required(output, "transitionEffect", described);
        if effect == Some(TransitionOutputEffect::Production) {
            let message = format!(
                "{described} adds to the level of its species, as in a Petri net; the common \
                 model cannot express this"
            );
            self.log.error("effect-not-supported", None, message);
        }
        let target = self.referenced_species(output, described)?;
        let annotations = description.into_annotations(&mut self.losses);
        self.losses.moved_annotations += count_items(&annotations);
        let of_variable = self.model.variables[target].annotations_mut();
        self.losses.dates += add_annotations(of_variable, annotations);
        Some(target)
    }

    /// Counts the attributes of an output that are not read. Its level has no meaning when no formula
    /// uses it.
    fn drop_output_attributes(
        &mut self,
        output: &XmlElement,
        constants: &HashMap<String, Constant>,
    ) {
        let id = output.get_attribute("id");
        let constant = id.and_then(|id| constants.get(id.trim()));
        let mut known = vec!["qualitativeSpecies", "transitionEffect"];
        if constant.is_some_and(|it| it.is_used) {
            known.push("outputLevel");
        }
        self.losses.drop_attributes(output, &known);
    }

    /// The position of the variable that an input or an output refers to.
    fn referenced_species(&mut self, element: &XmlElement, described: &str) -> Option<usize> {
        let id: String = self.required(element, "qualitativeSpecies", described)?;
        let position = self.species.get(&id).copied();
        if position.is_none() {
            let message = format!("{described} uses `{id}`, which is not a species");
            self.log.error("unknown-variable", None, message);
        }
        position
    }

    /// Reads the terms of a transition. Without any, the update function is missing.
    fn read_terms(
        &mut self,
        terms: &[XmlElement],
        target: &VariableName,
        described: &str,
        constants: &mut HashMap<String, Constant>,
        description: &mut Description,
    ) -> Option<UpdateFunction> {
        if terms.is_empty() {
            return None;
        }
        let mut result = Vec::new();
        let mut defaults = Vec::new();
        let mut is_changed = false;
        for (index, element) in terms.iter().enumerate() {
            let described = format!("term {} of {described}", index + 1);
            self.losses.drop_attributes(element, &["resultLevel"]);
            let mut formulas = Vec::new();
            for child in element.child_elements() {
                match element_name(&child).as_str() {
                    "math" => formulas.push(child),
                    _ => self.read_annotations(&child, description),
                }
            }
            let level = self.required(element, "resultLevel", &described);
            let level = level.map_or(Level::ZERO, Level::new);
            if element.tag_name() == "defaultTerm" {
                defaults.push(level);
                formulas.iter().for_each(|it| self.losses.drop_element(it));
                continue;
            }
            let [formula] = formulas.as_slice() else {
                let message = format!("{described} does not have exactly one `math` element");
                self.log.error(Self::INVALID, Some(target), message);
                continue;
            };
            let mut reader = FormulaReader {
                species: &self.species,
                constants,
                expansion: &mut self.expansion,
                is_changed: false,
            };
            let condition = reader.read_math(formula);
            is_changed |= reader.is_changed;
            match condition {
                Ok(condition) => {
                    if !self.without_maximum.is_empty() {
                        self.mention_compared(&condition);
                    }
                    result.push(Term::new(level, condition));
                }
                Err(FormulaError(code, message)) => {
                    let message = format!("{described}: {message}");
                    self.log.error(code, Some(target), message);
                }
            }
        }
        if is_changed {
            let message = "`and`, `or` and `not` replace the other operators";
            self.log.report("operators-replaced", Some(target), message);
        }
        match defaults.len() {
            0 => {
                let message = "the transition has no default term, so the default level is 0";
                self.log
                    .report("default-level-assumed", Some(target), message);
            }
            1 => {}
            _ => {
                let message = format!("{described} has several default terms");
                self.log.error(Self::INVALID, Some(target), message);
            }
        }
        let default = defaults.first().copied().unwrap_or_default();
        Some(UpdateFunction::new(result, default))
    }

    fn set_function(&mut self, target: usize, function: Option<UpdateFunction>, described: &str) {
        let name = self.model.variables[target].name().clone();
        if !self.targets.insert(target) {
            let message = format!("{described} is not the only one that changes the variable");
            self.log.error("repeated-target", Some(&name), message);
        }
        if self.constant.contains(&target) {
            let message = format!("the variable is constant, but {described} changes it");
            self.log.error(Self::INVALID, Some(&name), message);
        }
        if let Some(function) = &function {
            self.mention(target, function.highest_level());
        }
        self.change(target, |it| it.set_update_function(function));
    }

    fn add_regulations(&mut self, target_position: usize, inputs: &[Input]) {
        for input in inputs {
            let names =
                [input.source, target_position].map(|it| self.model.variables[it].name().clone());
            let [source, target] = names;
            let mut regulation = Regulation::new(source, target)
                .with_sign(input.sign)
                .with_essentiality(input.essentiality);
            *regulation.annotations_mut() = input.annotations.clone();
            if let Some(threshold) = input.threshold {
                self.mention(input.source, threshold);
                let pair = (target_position, input.source);
                self.thresholds.entry(pair).or_default().insert(threshold);
            }
            self.regulations.push(regulation);
        }
    }
}

/// Describes an element by its identifier, or by its position when it has none.
fn describe(element: &XmlElement, index: usize) -> String {
    let name = element.tag_name();
    match element.get_attribute("id") {
        Some(id) => format!("the {name} `{id}`"),
        None => format!("the {name} number {}", index + 1),
    }
}

/// Whether there is only one compartment, which has only an identifier.
fn is_plain_compartment(list: &XmlElement) -> bool {
    let compartments = list.child_elements();
    let is_plain = |it: &XmlElement| {
        let attributes = it.attributes();
        let mut names = attributes.keys().map(|name| name.local_name_str());
        it.get_child_at(0).is_none() && names.all(|name| matches!(name, "id" | "constant"))
    };
    matches!(compartments.as_slice(), [only] if is_plain(only))
}

/// Returns the number of dates that are not added, because the result already has them.
fn add_annotations(result: &mut Annotations, other: Annotations) -> usize {
    result.links.extend(other.links);
    result.notes.extend(other.notes);
    let mut dropped = 0;
    for date in other.properties {
        debug_assert!(date.path() == [CREATED] || date.path() == [MODIFIED]);
        if result.properties.iter().any(|it| it.path() == date.path()) {
            dropped += 1;
        } else {
            result.properties.push(date);
        }
    }
    dropped
}
