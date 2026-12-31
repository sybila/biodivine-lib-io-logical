//! Writes the elements of a document.

use super::annotation::{Description, Subject, write_annotations};
use super::formula::write_condition;
use super::{ID, VERSION, VERSION_NOTE};
use crate::conversion::levels::merge_neighbors;
use crate::conversion::log::Log;
use crate::conversion::regulations::add_missing_regulations;
use crate::logical_model::declarations::Declarations;
use crate::logical_model::disjoint_terms::make_disjoint;
use crate::logical_model::unique_names::UniqueNames;
use crate::{
    Conversion, ConversionError, Level, LogicalModel, Property, Regulation, Sign, UpdateFunction,
    Variable, VariableName,
};
use biodivine_lib_sbml::core::SId;
use biodivine_lib_sbml::{NS_MATHML, NS_QUAL, Sbml};
use biodivine_lib_xml_dom::{Document, Element, Namespace, QualifiedName};
use cancel_this::Cancellable;
use std::collections::HashMap;

/// A document with an empty model.
const EMPTY: &str = concat!(
    r#"<sbml xmlns="http://www.sbml.org/sbml/level3/version1/core" level="3" version="1" "#,
    r#"xmlns:qual="http://www.sbml.org/sbml/level3/version1/qual/version1" qual:required="true">"#,
    r#"<model/></sbml>"#,
);

pub(super) struct Writer {
    log: Log,
    document: Sbml,
    xml: Document,
    core: Namespace,
    qual: Namespace,
    math: Namespace,
    removed_characters: usize,
    /// The number of links with a qualifier that the format does not have.
    pub(super) unknown_qualifiers: usize,
    pub(super) dropped_properties: usize,
}

/// Creates a namespace from its prefix, which can be empty, and its URL.
fn namespace((prefix, url): (&str, &str)) -> Namespace {
    let namespace = if prefix.is_empty() {
        Namespace::without_prefix(url)
    } else {
        Namespace::prefixed(url, prefix)
    };
    namespace.expect("the namespaces of this module are valid")
}

/// The methods that add elements and attributes. The names must be valid, but the values can be any
/// text.
impl Writer {
    pub(super) fn new(log: Log) -> Self {
        let document = Sbml::read_str(EMPTY).expect("the document is valid");
        let xml = document.root().document();
        let core = document.root().element().namespace();
        Self {
            log,
            document,
            xml,
            core: core.expect("the document has a namespace"),
            qual: namespace(NS_QUAL),
            math: namespace(NS_MATHML),
            removed_characters: 0,
            unknown_qualifiers: 0,
            dropped_properties: 0,
        }
    }

    fn append(&self, parent: &Element, namespace: &Namespace, name: &str) -> Element {
        let name = QualifiedName::with_namespace(name, namespace).expect("the name is valid");
        let element = self.xml.create_element(name);
        parent.append_child(element.clone());
        element
    }

    /// Adds an element, and declares its namespace when this is necessary.
    pub(super) fn child(
        &self,
        parent: &Element,
        prefix_and_url: (&str, &str),
        name: &str,
    ) -> Element {
        let namespace = namespace(prefix_and_url);
        let element = self.append(parent, &namespace, name);
        let visible = parent.lookup_namespace(namespace.prefix());
        if !visible.is_some_and(|it| it.has_same_uri(&namespace)) {
            element.declare_namespace(namespace);
        }
        element
    }

    pub(super) fn core(&self, parent: &Element, name: &str) -> Element {
        self.append(parent, &self.core, name)
    }

    fn qual(&self, parent: &Element, name: &str) -> Element {
        self.append(parent, &self.qual, name)
    }

    /// Adds an element inside of a `math` element.
    pub(super) fn math(&self, parent: &Element, name: &str) -> Element {
        self.append(parent, &self.math, name)
    }

    pub(super) fn declare(&self, element: &Element, prefix_and_url: (&str, &str)) {
        element.declare_namespace(namespace(prefix_and_url));
    }

    pub(super) fn text(&mut self, element: &Element, text: &str) {
        let text = self.clean(text);
        element.set_text_content(text).expect("the text is valid");
    }

    pub(super) fn attribute(&mut self, element: &Element, name: &str, value: &str) {
        let name = QualifiedName::without_namespace(name).expect("the name is valid");
        element.set_attribute(name, self.clean(value));
    }

    pub(super) fn qualified_attribute(
        &mut self,
        element: &Element,
        prefix_and_url: (&str, &str),
        name: &str,
        value: &str,
    ) {
        self.set_qualified(element, &namespace(prefix_and_url), name, value);
    }

    fn qual_attribute(&mut self, element: &Element, name: &str, value: &str) {
        self.set_qualified(element, &self.qual.clone(), name, value);
    }

    fn set_qualified(&mut self, element: &Element, namespace: &Namespace, name: &str, value: &str) {
        let name = QualifiedName::with_namespace(name, namespace).expect("the name is valid");
        element.set_attribute(name, self.clean(value));
    }

    /// Removes the characters that no XML document can have.
    fn clean(&mut self, text: &str) -> String {
        let is_valid = |c: &char| matches!(c, '\t' | '\n' | '\r' | ' '..='\u{D7FF}' | '\u{E000}'..='\u{FFFD}' | '\u{10000}'..);
        let result: String = text.chars().filter(is_valid).collect();
        self.removed_characters += text.chars().filter(|c| !is_valid(c)).count();
        result
    }
}

impl Writer {
    pub(super) fn write(
        mut self,
        model: &LogicalModel,
    ) -> Result<Conversion<Sbml>, ConversionError> {
        let root = self.document.root().element().child_elements().remove(0);
        let id = self.write_details(&root, model);
        let names = model.variables().iter().map(|it| it.name().as_str());
        let mut identifiers = UniqueNames::new(names.chain(id.as_deref()));
        let compartments = self.core(&root, "listOfCompartments");
        let compartment = self.core(&compartments, "compartment");
        let compartment_id = identifiers.create("compartment");
        self.attribute(&compartment, "id", &compartment_id);
        self.attribute(&compartment, "constant", "true");

        let given = model.regulations().to_vec();
        let regulations = add_missing_regulations(model, given, &mut self.log);
        let mut inputs: HashMap<&VariableName, Vec<&Regulation>> = HashMap::new();
        for regulation in &regulations {
            inputs
                .entry(regulation.target())
                .or_default()
                .push(regulation);
        }
        // The format does not allow empty lists.
        if !model.variables().is_empty() {
            let list = self.qual(&root, "listOfQualitativeSpecies");
            for variable in model.variables() {
                let is_input =
                    variable.update_function().is_none() && !inputs.contains_key(variable.name());
                self.write_species(&list, variable, &compartment_id, is_input);
            }
        }
        let is_changed =
            |it: &&Variable| it.update_function().is_some() || inputs.contains_key(it.name());
        let changed: Vec<_> = model.variables().iter().filter(is_changed).collect();
        if !changed.is_empty() {
            let list = self.qual(&root, "listOfTransitions");
            for variable in changed {
                let id = identifiers.create(&format!("tr_{}", variable.name()));
                let inputs = inputs.get(variable.name()).map_or(&[][..], Vec::as_slice);
                self.write_transition(&list, variable, &id, inputs);
            }
        }
        self.report_losses(model);
        self.log.finish(self.document)
    }

    /// Writes the name, the history and the annotations of the model. Returns the identifier of the
    /// model if it has one.
    fn write_details(&mut self, root: &Element, model: &LogicalModel) -> Option<String> {
        if let Some(name) = model.name() {
            self.attribute(root, "name", name);
        }
        let mut description = Description {
            annotations: model.annotations().clone(),
            history: model.history().clone(),
        };
        let properties = &mut description.annotations.properties;
        // All identifiers in a document are different.
        let is_used = |id: &str| model.variables().iter().any(|it| it.name().as_str() == id);
        let is_id = |it: &Property| {
            it.path() == [ID] && SId::try_from(it.value()).is_ok() && !is_used(it.value())
        };
        let id = properties.iter().position(is_id);
        let id = id.map(|it| properties.remove(it).value().to_owned());
        if let Some(id) = &id {
            self.attribute(root, "id", id);
        }
        let is_version = |it: &Property| {
            let value = it.value();
            it.path() == [VERSION] && !value.is_empty() && value.trim() == value
        };
        if let Some(position) = properties.iter().position(is_version) {
            let version = properties.remove(position);
            let note = format!("{VERSION_NOTE}{}", version.value());
            description.annotations.notes.push(note);
        }
        // The other identifiers are after a `-`, so they are different.
        write_annotations(self, root, &description, Subject::Model, "model");
        id
    }

    fn write_species(
        &mut self,
        list: &Element,
        variable: &Variable,
        compartment: &str,
        is_input: bool,
    ) {
        let species = self.qual(list, "qualitativeSpecies");
        let name = variable.name().as_str();
        self.qual_attribute(&species, "id", name);
        if let Some(display_name) = variable.display_name() {
            self.qual_attribute(&species, "name", display_name);
        }
        self.qual_attribute(&species, "compartment", compartment);
        self.qual_attribute(
            &species,
            "constant",
            if is_input { "true" } else { "false" },
        );
        if let Some(initial) = variable.initial_level() {
            self.qual_attribute(&species, "initialLevel", &initial.to_string());
        }
        self.qual_attribute(&species, "maxLevel", &variable.max_level().to_string());
        let meta_id = format!("species-{name}");
        let description = Description::from_annotations(variable.annotations());
        write_annotations(self, &species, &description, Subject::Variable, &meta_id);
    }

    fn write_transition(
        &mut self,
        list: &Element,
        variable: &Variable,
        id: &str,
        regulations: &[&Regulation],
    ) {
        let transition = self.qual(list, "transition");
        self.qual_attribute(&transition, "id", id);
        if !regulations.is_empty() {
            let inputs = self.qual(&transition, "listOfInputs");
            for regulation in regulations {
                self.write_input(&inputs, regulation);
            }
        }
        let outputs = self.qual(&transition, "listOfOutputs");
        let output = self.qual(&outputs, "output");
        self.qual_attribute(&output, "qualitativeSpecies", variable.name().as_str());
        self.qual_attribute(&output, "transitionEffect", "assignmentLevel");
        match variable.update_function() {
            Some(function) => self.write_function(&transition, variable.name(), function),
            None => {
                let message = "the variable has no update function, so its transition has no \
                               terms, which the format requires; some tools cannot read this";
                self.log
                    .report("transition-without-terms", Some(variable.name()), message);
            }
        }
    }

    fn write_input(&mut self, inputs: &Element, regulation: &Regulation) {
        let input = self.qual(inputs, "input");
        self.qual_attribute(&input, "qualitativeSpecies", regulation.source().as_str());
        self.qual_attribute(&input, "transitionEffect", "none");
        let sign = match regulation.sign() {
            Sign::Positive => Some("positive"),
            Sign::Negative => Some("negative"),
            Sign::Dual => Some("dual"),
            Sign::Unrestricted => None,
        };
        if let Some(sign) = sign {
            self.qual_attribute(&input, "sign", sign);
        }
        let meta_id = format!("input-{}-{}", regulation.source(), regulation.target());
        let description = Description::from_annotations(regulation.annotations());
        write_annotations(self, &input, &description, Subject::Variable, &meta_id);
    }

    fn write_function(
        &mut self,
        transition: &Element,
        name: &VariableName,
        function: &UpdateFunction,
    ) {
        let terms = self.qual(transition, "listOfFunctionTerms");
        let write_level = |writer: &mut Self, term: &str, level: Level| {
            let term = writer.qual(&terms, term);
            writer.qual_attribute(&term, "resultLevel", &level.to_string());
            term
        };
        write_level(self, "defaultTerm", function.default_level());
        for term in function.terms() {
            let element = write_level(self, "functionTerm", term.level());
            let math = self.child(&element, NS_MATHML, "math");
            if let Err(message) = write_condition(self, &math, term.condition(), 1) {
                self.log
                    .error("function-not-expressible", Some(name), message);
                return;
            }
        }
    }

    fn report_losses(&mut self, model: &LogicalModel) {
        self.log
            .dropped("annotations-dropped", self.dropped_properties, "annotation");
        self.log.dropped_essentiality(model);
        let counts = [
            (
                "characters-removed",
                self.removed_characters,
                "an XML document cannot contain some control characters (removed characters",
            ),
            (
                "qualifier-changed",
                self.unknown_qualifiers,
                "the format does not have the qualifiers of some links, so they are written as \
                 `unknownQualifier` (affected links",
            ),
        ];
        for (code, count, message) in counts {
            if count > 0 {
                self.log.report(code, None, format!("{message}: {count})"));
            }
        }
    }
}

/// Makes the terms of each function disjoint, because the format does not have an order of terms.
pub(super) fn make_terms_disjoint(
    model: &mut LogicalModel,
    log: &mut Log,
) -> Result<(), ConversionError> {
    /// The highest number of parts of conditions that can be added.
    const LIMIT: usize = 2_000_000;

    let declarations = Declarations::new(model);
    let mut limit = LIMIT;
    let mut functions = Vec::new();
    for variable in model.variables() {
        let Some(function) = variable.update_function() else {
            functions.push(None);
            continue;
        };
        let disjoint = match make_function_disjoint(function, &declarations, &mut limit) {
            Ok(disjoint) => disjoint,
            Err(_) => {
                log.cancelled();
                return log.check();
            }
        };
        if disjoint.is_none() {
            let message = "the terms of the update function can hold at the same time, and the \
                           function is too large to change this";
            log.error("function-too-large", Some(variable.name()), message);
        } else if disjoint.as_ref() != Some(function) {
            let message = "conditions are changed so that only one term holds in each state";
            log.report("terms-changed", Some(variable.name()), message);
        }
        functions.push(disjoint);
    }
    log.check()?;
    for (variable, function) in model.variables.iter_mut().zip(functions) {
        variable
            .set_update_function(function)
            .expect("the levels of the function are the same");
    }
    Ok(())
}

/// Returns `None` when more than `limit` parts of conditions have to be added.
fn make_function_disjoint(
    function: &UpdateFunction,
    declarations: &Declarations<'_>,
    limit: &mut usize,
) -> Cancellable<Option<UpdateFunction>> {
    let max_steps = LogicalModel::DEFAULT_ANALYSIS_LIMIT;
    let disjoint = make_disjoint(function, declarations, max_steps, limit)?;
    if disjoint.is_some() {
        return Ok(disjoint);
    }
    // Terms with the same level do not have to be disjoint when they are one term.
    let terms = merge_neighbors(function.terms());
    let merged = UpdateFunction::new(terms, function.default_level());
    make_disjoint(&merged, declarations, max_steps, limit)
}
