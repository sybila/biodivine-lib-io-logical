//! The notes and annotations of elements. Notes are written in XHTML. Annotations are written in
//! RDF, with the vocabularies of BioModels, Dublin Core and vCard.

use super::read::Losses;
use super::write::Writer;
use super::{CREATED, MODIFIED};
use crate::{Annotation, Annotations, ModelHistory, Person, Property};
use biodivine_lib_sbml::xml::XmlElement;
use biodivine_lib_xml_dom::Element;

const RDF: (&str, &str) = ("rdf", "http://www.w3.org/1999/02/22-rdf-syntax-ns#");
const BIOLOGY: (&str, &str) = ("bqbiol", "http://biomodels.net/biology-qualifiers/");
const MODEL: (&str, &str) = ("bqmodel", "http://biomodels.net/model-qualifiers/");
const TERMS: (&str, &str) = ("dcterms", "http://purl.org/dc/terms/");
/// An older version of [`TERMS`], which is only read.
const ELEMENTS_URL: &str = "http://purl.org/dc/elements/1.1/";
const CARD: (&str, &str) = ("vCard", "http://www.w3.org/2001/vcard-rdf/3.0#");
const HTML: (&str, &str) = ("", "http://www.w3.org/1999/xhtml");

const MODEL_QUALIFIERS: [&str; 5] = [
    "is",
    "isDerivedFrom",
    "isDescribedBy",
    "isInstanceOf",
    "hasInstance",
];
const BIOLOGY_QUALIFIERS: [&str; 14] = [
    "is",
    "hasPart",
    "isPartOf",
    "isVersionOf",
    "hasVersion",
    "isHomologTo",
    "isDescribedBy",
    "isEncodedBy",
    "encodes",
    "occursIn",
    "hasProperty",
    "isPropertyOf",
    "hasTaxon",
    UNKNOWN_QUALIFIER,
];
/// The qualifier that other tools write when the relation has no name.
const UNKNOWN_QUALIFIER: &str = "unknownQualifier";

/// What an annotation belongs to.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Subject {
    Model,
    Variable,
}

/// The content of the notes and the annotation of an element.
#[derive(Default, Clone)]
pub(super) struct Description {
    pub(super) annotations: Annotations,
    pub(super) history: ModelHistory,
}

impl Description {
    /// Turns the history into annotations, for elements other than the model. Counts the people, which
    /// are not included.
    pub(super) fn into_annotations(self, losses: &mut Losses) -> Annotations {
        let mut annotations = self.annotations;
        let history = self.history;
        losses.people += history.creators.len() + history.contributors.len();
        for (key, date) in [(CREATED, history.created), (MODIFIED, history.modified)] {
            let property = date.map(|date| Property::new([key], date));
            annotations.properties.extend(property);
        }
        annotations
    }

    /// The opposite of [`Description::into_annotations`]. The properties of the result are the ones
    /// that are not dates.
    pub(super) fn from_annotations(annotations: &Annotations) -> Self {
        let mut history = ModelHistory::default();
        let mut annotations = annotations.clone();
        annotations.properties.retain(|property| {
            let date = match property.path() {
                [key] if key == CREATED => &mut history.created,
                [key] if key == MODIFIED => &mut history.modified,
                _ => return true,
            };
            let is_date = date.is_none() && !property.value().trim().is_empty();
            if is_date {
                *date = Some(property.value().to_owned());
            }
            !is_date
        });
        Self {
            annotations,
            history,
        }
    }
}

/// The vocabulary in which a qualifier is written.
fn vocabulary(subject: Subject, qualifier: &str) -> (&'static str, &'static str) {
    if subject == Subject::Model && MODEL_QUALIFIERS.contains(&qualifier) {
        MODEL
    } else {
        BIOLOGY
    }
}

/// Adds the paragraphs of a `notes` element.
pub(super) fn read_notes(notes: &XmlElement, result: &mut Description, losses: &mut Losses) {
    let mut container = notes.clone();
    while let [only] = container.child_elements().as_slice()
        && matches!(only.tag_name().as_str(), "html" | "body")
    {
        container = only.clone();
    }
    let children = container.child_elements();
    let nodes = container.element().children();
    let is_loose = nodes
        .iter()
        .any(|it| it.as_element().is_none() && !it.text_content().trim().is_empty());
    let has_paragraphs = !is_loose && children.iter().all(|it| it.tag_name() == "p");
    let has_formatting = !has_paragraphs || children.iter().any(|it| it.get_child_at(0).is_some());
    if has_formatting && !children.is_empty() {
        losses.formatted_notes += 1;
    }
    let blocks = if has_paragraphs {
        children
    } else {
        vec![container]
    };
    for block in blocks {
        let text = block.text_content().trim().to_owned();
        if !text.is_empty() {
            result.annotations.notes.push(text);
        }
    }
}

/// Adds the content of an `annotation` element.
pub(super) fn read_annotation(
    annotation: &XmlElement,
    subject: Subject,
    result: &mut Description,
    losses: &mut Losses,
) {
    for rdf in annotation.child_elements() {
        if rdf.namespace_url() != RDF.1 || rdf.tag_name() != "RDF" {
            losses.drop_element(&rdf);
            continue;
        }
        for description in rdf.child_elements() {
            if description.tag_name() != "Description" {
                losses.drop_element(&description);
                continue;
            }
            for property in description.child_elements() {
                read_property(&property, subject, result, losses);
            }
        }
    }
}

fn read_property(
    property: &XmlElement,
    subject: Subject,
    result: &mut Description,
    losses: &mut Losses,
) {
    let url = property.namespace_url();
    let name = property.tag_name();
    if url == BIOLOGY.1 || url == MODEL.1 {
        let mut resources = Vec::from_iter(property.get_attribute("resource"));
        for item in items(property, losses) {
            match item.get_attribute("resource") {
                Some(resource) => {
                    resources.push(resource);
                    let children = item.child_elements();
                    children.iter().for_each(|it| losses.drop_element(it));
                }
                None => losses.drop_element(&item),
            }
        }
        if vocabulary(subject, &name).1 != url {
            losses.vocabularies += resources.len();
        }
        let links = resources.into_iter().map(|it| Annotation::new(&name, it));
        result.annotations.links.extend(links);
        return;
    }
    let is_known = url == TERMS.1 || url == ELEMENTS_URL;
    let date = || Some(property.text_content().trim().to_owned()).filter(|it| !it.is_empty());
    let history = &mut result.history;
    match name.as_str() {
        "creator" if is_known => history.creators.extend(read_people(property, losses)),
        "contributor" if is_known => history.contributors.extend(read_people(property, losses)),
        "created" if is_known && history.created.is_none() => history.created = date(),
        "modified" if is_known && history.modified.is_none() => history.modified = date(),
        _ => losses.drop_element(property),
    }
}

/// The items of the lists in an RDF property.
fn items(property: &XmlElement, losses: &mut Losses) -> Vec<XmlElement> {
    let mut result = Vec::new();
    for list in property.child_elements() {
        let items = list.child_elements();
        if items.is_empty() && !["Bag", "Seq", "Alt"].contains(&list.tag_name().as_str()) {
            losses.drop_element(&list);
        }
        result.extend(items);
    }
    result
}

/// Reads people in the version 3 or 4 of vCard.
fn read_people(property: &XmlElement, losses: &mut Losses) -> Vec<Person> {
    let mut people = Vec::new();
    for item in items(property, losses) {
        let mut person = Person::default();
        for field in item.recursive_child_elements() {
            if field.get_child_at(0).is_some() {
                continue;
            }
            let text = field.text_content().trim().to_owned();
            if text.is_empty() {
                continue;
            }
            let known = match field.tag_name().as_str() {
                "Family" | "family-name" => Some(&mut person.family),
                "Given" | "given-name" => Some(&mut person.given),
                "Orgname" | "organization-name" => Some(&mut person.organization),
                "EMAIL" | "hasEmail" => Some(&mut person.email),
                _ => None,
            };
            match known {
                Some(value) if value.is_none() => *value = Some(text),
                _ => losses.drop_element(&field),
            }
        }
        people.push(person);
    }
    people
}

/// Writes notes and annotations as children of `parent`. The `meta_id` has to be unique. The format has
/// no properties, so they are only counted.
pub(super) fn write_annotations(
    writer: &mut Writer,
    parent: &Element,
    description: &Description,
    subject: Subject,
    meta_id: &str,
) {
    let Description {
        annotations,
        history,
    } = description;
    writer.dropped_properties += annotations.properties.len();
    if !annotations.notes.is_empty() {
        let notes = writer.core(parent, "notes");
        let body = writer.child(&notes, HTML, "body");
        for note in &annotations.notes {
            let paragraph = writer.child(&body, HTML, "p");
            writer.text(&paragraph, note);
        }
    }
    if annotations.links.is_empty() && history.is_empty() {
        return;
    }
    writer.attribute(parent, "metaid", meta_id);
    let annotation = writer.core(parent, "annotation");
    let rdf = writer.child(&annotation, RDF, "RDF");
    for namespace in [BIOLOGY, MODEL, TERMS, CARD] {
        writer.declare(&rdf, namespace);
    }
    let description = writer.child(&rdf, RDF, "Description");
    writer.qualified_attribute(&description, RDF, "about", &format!("#{meta_id}"));
    write_people(writer, &description, "creator", &history.creators);
    write_people(writer, &description, "contributor", &history.contributors);
    let dates = [
        ("created", &history.created),
        ("modified", &history.modified),
    ];
    for (name, date) in dates {
        if let Some(date) = date {
            let element = write_resource(writer, &description, TERMS, name);
            write_text(writer, &element, TERMS, "W3CDTF", date);
        }
    }
    for link in &annotations.links {
        write_link(writer, &description, link, subject);
    }
}

fn write_link(writer: &mut Writer, description: &Element, link: &Annotation, subject: Subject) {
    let mut qualifier = link.qualifier();
    let vocabulary = vocabulary(subject, qualifier);
    if vocabulary == BIOLOGY && !BIOLOGY_QUALIFIERS.contains(&qualifier) {
        qualifier = UNKNOWN_QUALIFIER;
        writer.unknown_qualifiers += 1;
    }
    let property = writer.child(description, vocabulary, qualifier);
    let list = writer.child(&property, RDF, "Bag");
    let item = writer.child(&list, RDF, "li");
    writer.qualified_attribute(&item, RDF, "resource", link.resource());
}

fn write_people(writer: &mut Writer, description: &Element, name: &str, people: &[Person]) {
    if people.is_empty() {
        return;
    }
    let property = writer.child(description, TERMS, name);
    let list = writer.child(&property, RDF, "Bag");
    for person in people {
        let item = write_resource(writer, &list, RDF, "li");
        if person.family.is_some() || person.given.is_some() {
            let name = write_resource(writer, &item, CARD, "N");
            for (field, text) in [("Family", &person.family), ("Given", &person.given)] {
                if let Some(text) = text {
                    write_text(writer, &name, CARD, field, text);
                }
            }
        }
        if let Some(email) = &person.email {
            write_text(writer, &item, CARD, "EMAIL", email);
        }
        if let Some(name) = &person.organization {
            let organization = write_resource(writer, &item, CARD, "ORG");
            write_text(writer, &organization, CARD, "Orgname", name);
        }
    }
}

/// Writes an RDF element that has other properties.
fn write_resource(
    writer: &mut Writer,
    parent: &Element,
    namespace: (&'static str, &'static str),
    name: &str,
) -> Element {
    let element = writer.child(parent, namespace, name);
    writer.qualified_attribute(&element, RDF, "parseType", "Resource");
    element
}

fn write_text(
    writer: &mut Writer,
    parent: &Element,
    namespace: (&'static str, &'static str),
    name: &str,
    text: &str,
) {
    let element = writer.child(parent, namespace, name);
    writer.text(&element, text);
}
