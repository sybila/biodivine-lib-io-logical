//! The RDF annotation mapping of this crate: how the annotations of a model — qualifier–resource
//! pairs, notes, creators, contributors and dates — travel between the common model and the RDF
//! annotations of an SBML document.
//!
//! # Why this lives here
//!
//! `biodivine-lib-sbml` exposes the annotations of an element only as raw XML: there is no typed
//! accessor for the RDF `annotation` content. The mapping below therefore builds and reads the
//! RDF through the raw XML layer. It implements the vocabulary that the BioModels world and the
//! TabularQual format use:
//!
//! - a qualifier–resource pair becomes one element named after the qualifier in the
//!   `bqbiol` (`http://biomodels.net/biology-qualifiers/`) or `bqmodel`
//!   (`http://biomodels.net/model-qualifiers/`) namespace, holding an `rdf:Bag` of
//!   `rdf:li rdf:resource="…"` — one `li` per resource;
//! - a compact identifier becomes an `identifiers.org` URL
//!   (`go:0008150` → `https://identifiers.org/go:0008150`), and the reverse reads the path of an
//!   `identifiers.org` URL back as the compact identifier; every other value — an already
//!   complete URL, a URN — is kept as it is;
//! - a creator or a contributor becomes one `rdf:li` of a `dcterms:creator` /
//!   `dcterms:contributor` bag, spelled in vCard (`vCard:N` with `vCard:Family` and
//!   `vCard:Given`, `vCard:EMAIL`, `vCard:ORG` with `vCard:Orgname`);
//! - a date becomes a `dcterms:created` / `dcterms:modified` element holding a
//!   `dcterms:W3CDTF` text;
//! - the subject of the `rdf:Description` is the `metaid` of the annotated element, which is
//!   how the RDF of an SBML document references it.
//!
//! The namespaces and the shapes are the ones the TabularQual reference implementation writes
//! and reads (its `identifiers.py`, `sbml_writer.py` and `sbml_reader.py`); the specification it
//! implements agrees with them on the qualifier lists and on the mapping of the Model sheet
//! fields. Two normalisations the reference makes are deliberately **not** made here, because a
//! conversion never rewrites a value silently and the round trip must be exact: the reference
//! capitalises ChEBI identifiers to their canonical CURIE (`chebi:35305` → `CHEBI:35305`) and
//! replaces the first `/` of a slash-form identifier with `:` (`ncbigene/7132` →
//! `ncbigene:7132`). Both identifiers are kept exactly as the source holds them.
//!
//! # Which namespace a qualifier belongs to
//!
//! The annotations of the common model carry the qualifier's name and not its vocabulary. The
//! converters decide the namespace from the context, by the fixed table of the format: the
//! annotations of a variable are biological (`bqbiol`), as every spreadsheet of the TabularQual
//! format writes them; the annotations of the model as a whole are model qualifiers
//! (`bqmodel:is`, `bqmodel:isDescribedBy`, `bqmodel:isDerivedFrom`, `bqmodel:isInstanceOf`,
//! `bqmodel:hasInstance`) when the name is one of those five, and biological otherwise
//! (`bqbiol:hasTaxon`, `bqbiol:isVersionOf`, …). A document whose variable annotations sit in
//! the `bqmodel` namespace is read with their names and written back as `bqbiol`; the converter
//! reports that rewrite.

/// `http://www.w3.org/1999/02/22-rdf-syntax-ns#`
#[cfg(feature = "sbml")]
pub(crate) const NS_RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
/// `http://biomodels.net/biology-qualifiers/`
#[cfg(feature = "sbml")]
pub(crate) const NS_BQBIOL: &str = "http://biomodels.net/biology-qualifiers/";
/// `http://biomodels.net/model-qualifiers/`
#[cfg(feature = "sbml")]
pub(crate) const NS_BQMODEL: &str = "http://biomodels.net/model-qualifiers/";
/// `http://purl.org/dc/terms/`
#[cfg(feature = "sbml")]
pub(crate) const NS_DCTERMS: &str = "http://purl.org/dc/terms/";
/// `http://purl.org/dc/elements/1.1/` — the older spelling the reader also accepts.
#[cfg(feature = "sbml")]
pub(crate) const NS_DC: &str = "http://purl.org/dc/elements/1.1/";
/// `http://www.w3.org/2001/vcard-rdf/3.0#`
#[cfg(feature = "sbml")]
pub(crate) const NS_VCARD: &str = "http://www.w3.org/2001/vcard-rdf/3.0#";

/// The model qualifiers of the BioModels vocabulary (`bqmodel`); a model-level annotation whose
/// name is one of these is written in that namespace, and a biological one otherwise.
#[cfg(feature = "sbml")]
pub(crate) const BQMODEL_QUALIFIERS: [&str; 5] = [
    "is",
    "isDerivedFrom",
    "isDescribedBy",
    "isInstanceOf",
    "hasInstance",
];

/// The namespace a model-level annotation with this qualifier name belongs to.
#[cfg(feature = "sbml")]
pub(crate) fn model_qualifier_namespace(qualifier: &str) -> &'static str {
    if BQMODEL_QUALIFIERS.contains(&qualifier) {
        NS_BQMODEL
    } else {
        NS_BQBIOL
    }
}

/// The resource URL of a compact identifier: an `identifiers.org` URL for a compact identifier,
/// and the value itself for anything that is already a URL or a URN.
#[cfg(feature = "sbml")]
pub(crate) fn compact_to_resource(identifier: &str) -> String {
    let trimmed = identifier.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("ftp://")
        || lower.starts_with("urn:")
    {
        return trimmed.to_owned();
    }
    format!("https://identifiers.org/{trimmed}")
}

/// The compact identifier of a resource: the path of an `identifiers.org` URL, and the value
/// itself for every other resource.
pub(crate) fn resource_to_compact(resource: &str) -> &str {
    for scheme in ["http://", "https://"] {
        if let Some(rest) = strip_scheme(resource, scheme) {
            return match rest.split_once('/') {
                Some((host, path))
                    if host.eq_ignore_ascii_case("identifiers.org")
                        || host.eq_ignore_ascii_case("www.identifiers.org") =>
                {
                    path
                }
                _ => resource,
            };
        }
    }
    resource
}

/// The rest of `text` after `scheme`, when `text` starts with it in any case.
fn strip_scheme<'a>(text: &'a str, scheme: &str) -> Option<&'a str> {
    if text.len() >= scheme.len() && text[..scheme.len()].eq_ignore_ascii_case(scheme) {
        Some(&text[scheme.len()..])
    } else {
        None
    }
}

#[cfg(feature = "sbml")]
mod xml_side {
    use super::{NS_BQBIOL, NS_BQMODEL, NS_DC, NS_DCTERMS, NS_RDF, NS_VCARD, resource_to_compact};
    use crate::annotations::Person;
    use biodivine_lib_sbml::NS_SBML_CORE;
    use biodivine_lib_sbml::xml::{Document, XmlElement};
    use biodivine_lib_xml_dom::{Namespace, QualifiedName};

    /// One qualifier–resource pair with the namespace its element belongs to.
    pub(crate) struct QualifiedResource<'a> {
        /// The namespace of the element: [`NS_BQBIOL`](super::NS_BQBIOL) or
        /// [`NS_BQMODEL`](super::NS_BQMODEL).
        pub namespace: &'static str,
        /// The qualifier's local name.
        pub qualifier: &'a str,
        /// The resource URL.
        pub resource: &'a str,
    }

    /// What one `<annotation>` element holds of the RDF this mapping reads.
    pub(crate) struct RdfContent {
        /// The qualifier–resource pairs of every `rdf:Description` in every `rdf:RDF`, in
        /// document order: the qualifier's local name, the namespace of its element, and the
        /// resource URL as written.
        pub qualifiers: Vec<(String, String, String)>,
        /// Whether the element held at least one `rdf:RDF` description. An annotation without
        /// one is other content, which the caller reports and leaves alone.
        pub recognized: bool,
    }

    /// Builds the `<annotation>` element of one element whose subject is `subject` (the value of
    /// `rdf:about`, conventionally `#` followed by the element's `metaid`).
    ///
    /// Every part may be empty; the caller does not call this when all of them are.
    pub(crate) fn build_annotation(
        document: &Document,
        subject: &str,
        qualifiers: &[QualifiedResource<'_>],
        creators: &[Person],
        contributors: &[Person],
        created: Option<&str>,
        modified: Option<&str>,
    ) -> XmlElement {
        let rdf = XmlElement::new_qualified(document.clone(), "RDF", ("rdf", NS_RDF));
        let mut description = prefixed_element(document, "rdf", NS_RDF, "Description");
        description
            .element()
            .set_attribute(qualified("rdf", NS_RDF, "about"), subject);
        rdf.element().append_child(description.element().node());

        for pair in qualifiers {
            let (prefix, namespace) = if pair.namespace == NS_BQMODEL {
                ("bqmodel", NS_BQMODEL)
            } else {
                ("bqbiol", NS_BQBIOL)
            };
            let qualifier_element = prefixed_element(document, prefix, namespace, pair.qualifier);
            let bag = prefixed_element(document, "rdf", NS_RDF, "Bag");
            let item = prefixed_element(document, "rdf", NS_RDF, "li");
            item.element()
                .set_attribute(qualified("rdf", NS_RDF, "resource"), pair.resource);
            bag.element().append_child(item.element().node());
            qualifier_element
                .element()
                .append_child(bag.element().node());
            description
                .element()
                .append_child(qualifier_element.element().node());
        }

        person_bag(document, &mut description, "creator", creators);
        person_bag(document, &mut description, "contributor", contributors);
        date_element(document, &mut description, "created", created);
        date_element(document, &mut description, "modified", modified);

        // The annotation element lives in the core namespace of the document, the way every
        // other element of an SBML document does.
        let annotation = XmlElement::new_qualified(document.clone(), "annotation", NS_SBML_CORE);
        annotation.element().append_child(rdf.element().node());
        annotation
    }

    /// One `dcterms:creator` or `dcterms:contributor` bag of vCard persons.
    fn person_bag(
        document: &Document,
        description: &mut XmlElement,
        local: &str,
        people: &[Person],
    ) {
        if people.is_empty() {
            return;
        }
        let outer = prefixed_element(document, "dcterms", NS_DCTERMS, local);
        let bag = prefixed_element(document, "rdf", NS_RDF, "Bag");
        for person in people {
            let item = prefixed_element(document, "rdf", NS_RDF, "li");
            item.element()
                .set_attribute(qualified("rdf", NS_RDF, "parseType"), "Resource");
            let name = prefixed_element(document, "vCard", NS_VCARD, "N");
            name.element()
                .set_attribute(qualified("rdf", NS_RDF, "parseType"), "Resource");
            if let Some(family) = person.family() {
                text_child(document, &name, "vCard", NS_VCARD, "Family", family);
            }
            if let Some(given) = person.given() {
                text_child(document, &name, "vCard", NS_VCARD, "Given", given);
            }
            item.element().append_child(name.element().node());
            if let Some(email) = person.email() {
                text_child(document, &item, "vCard", NS_VCARD, "EMAIL", email);
            }
            if let Some(organization) = person.organization() {
                let org = prefixed_element(document, "vCard", NS_VCARD, "ORG");
                org.element()
                    .set_attribute(qualified("rdf", NS_RDF, "parseType"), "Resource");
                text_child(document, &org, "vCard", NS_VCARD, "Orgname", organization);
                item.element().append_child(org.element().node());
            }
            bag.element().append_child(item.element().node());
        }
        outer.element().append_child(bag.element().node());
        description.element().append_child(outer.element().node());
    }

    /// One `dcterms:created` or `dcterms:modified` element holding its `dcterms:W3CDTF` text.
    fn date_element(
        document: &Document,
        description: &mut XmlElement,
        local: &str,
        date: Option<&str>,
    ) {
        let Some(date) = date else {
            return;
        };
        let outer = prefixed_element(document, "dcterms", NS_DCTERMS, local);
        outer
            .element()
            .set_attribute(qualified("rdf", NS_RDF, "parseType"), "Resource");
        text_child(document, &outer, "dcterms", NS_DCTERMS, "W3CDTF", date);
        description.element().append_child(outer.element().node());
    }

    /// Appends one child element holding exactly `text`.
    fn text_child(
        document: &Document,
        parent: &XmlElement,
        prefix: &'static str,
        namespace: &'static str,
        local: &str,
        text: &str,
    ) {
        let child = prefixed_element(document, prefix, namespace, local);
        // The characters were checked by the caller; the wrapper's setter cannot fail on them.
        child.set_text_content(text);
        parent.element().append_child(child.element().node());
    }

    /// Reads the annotations of one `<annotation>` element: the qualifier–resource pairs of
    /// every `rdf:Description` in every `rdf:RDF`, in document order.
    pub(crate) fn read_qualifiers(element: &XmlElement) -> RdfContent {
        let mut content = RdfContent {
            qualifiers: Vec::new(),
            recognized: false,
        };
        for rdf in rdf_lists(element) {
            for description in descriptions(&rdf) {
                content.recognized = true;
                read_description(&description, &mut content.qualifiers);
            }
        }
        content
    }

    /// Reads the model-level annotations of one `<annotation>` element: the qualifier–resource
    /// pairs, the creators, the contributors and the two dates.
    pub(crate) fn read_model(
        element: &XmlElement,
    ) -> (
        RdfContent,
        Vec<Person>,
        Vec<Person>,
        Option<String>,
        Option<String>,
    ) {
        let content = read_qualifiers(element);
        let mut creators = Vec::new();
        let mut contributors = Vec::new();
        let mut created = None;
        let mut modified = None;
        for rdf in rdf_lists(element) {
            for description in descriptions(&rdf) {
                for person_element in elements_named(&description, NS_DCTERMS, "creator")
                    .into_iter()
                    .chain(elements_named(&description, NS_DC, "creator"))
                {
                    creators.extend(persons_of(&person_element));
                }
                for person_element in elements_named(&description, NS_DCTERMS, "contributor")
                    .into_iter()
                    .chain(elements_named(&description, NS_DC, "contributor"))
                {
                    contributors.extend(persons_of(&person_element));
                }
                if let Some(date) = elements_named(&description, NS_DCTERMS, "created").first() {
                    created = Some(w3cdtf(date));
                }
                if let Some(date) = elements_named(&description, NS_DCTERMS, "modified").first() {
                    modified = Some(w3cdtf(date));
                }
            }
        }
        (content, creators, contributors, created, modified)
    }

    /// The compact identifier of every resource URL, in order; the qualifiers and the
    /// namespaces are kept as they were read.
    pub(crate) fn resources_to_compact(
        resources: &[(String, String, String)],
    ) -> Vec<(String, String, String)> {
        resources
            .iter()
            .map(|(qualifier, namespace, resource)| {
                (
                    qualifier.clone(),
                    namespace.clone(),
                    resource_to_compact(resource).to_owned(),
                )
            })
            .collect()
    }

    /// The `rdf:RDF` elements of an annotation, in document order.
    fn rdf_lists(element: &XmlElement) -> Vec<XmlElement> {
        elements_named(element, NS_RDF, "RDF")
    }

    /// The `rdf:Description` children of an `rdf:RDF`, in document order.
    fn descriptions(rdf: &XmlElement) -> Vec<XmlElement> {
        rdf.child_elements()
            .into_iter()
            .filter(|child| is(child, NS_RDF, "Description"))
            .collect()
    }

    /// The pairs of one `rdf:Description`: every element in the two qualifier namespaces, each
    /// `rdf:li` of it with a `rdf:resource` one pair.
    fn read_description(description: &XmlElement, out: &mut Vec<(String, String, String)>) {
        let qualifiers: Vec<XmlElement> = description
            .child_elements()
            .into_iter()
            .filter(|child| matches!(child.namespace_url().as_str(), NS_BQBIOL | NS_BQMODEL))
            .collect();
        for element in qualifiers {
            let qualifier = element.tag_name();
            let namespace = element.namespace_url();
            for item in elements_named(&element, NS_RDF, "li") {
                if let Some(resource) = item.get_attribute("resource") {
                    out.push((qualifier.clone(), namespace.clone(), resource));
                }
            }
        }
    }

    /// The persons of one `dcterms:creator` or `dcterms:contributor` element: one per `rdf:li`.
    fn persons_of(element: &XmlElement) -> Vec<Person> {
        elements_named(element, NS_RDF, "li")
            .iter()
            .map(|item| {
                let mut person = Person::new();
                for name in elements_named(item, NS_VCARD, "N") {
                    for field in name.child_elements() {
                        let Some(value) = trim_to_option(&field.text_content()) else {
                            continue;
                        };
                        if is(&field, NS_VCARD, "Family") {
                            person = person.with_family(value);
                        } else if is(&field, NS_VCARD, "Given") {
                            person = person.with_given(value);
                        }
                    }
                }
                if let Some(email) = elements_named(item, NS_VCARD, "EMAIL")
                    .first()
                    .and_then(|element| trim_to_option(&element.text_content()))
                {
                    person = person.with_email(email);
                }
                for org in elements_named(item, NS_VCARD, "ORG") {
                    for field in org.child_elements() {
                        if is(&field, NS_VCARD, "Orgname")
                            && let Some(value) = trim_to_option(&field.text_content())
                        {
                            person = person.with_organization(value);
                        }
                    }
                }
                person
            })
            .collect()
    }

    /// The trimmed text, or `None` when it holds nothing but whitespace.
    fn trim_to_option(text: &str) -> Option<String> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_owned())
        }
    }

    /// The date text of a `dcterms:created` or `dcterms:modified` element: its `dcterms:W3CDTF`
    /// child, or its own text when it holds no such child.
    fn w3cdtf(element: &XmlElement) -> String {
        let text = elements_named(element, NS_DCTERMS, "W3CDTF")
            .first()
            .map(|child| child.text_content())
            .unwrap_or_else(|| element.text_content());
        text.trim().to_owned()
    }

    /// Whether `element` is `local` in the namespace `namespace`.
    fn is(element: &XmlElement, namespace: &str, local: &str) -> bool {
        element.namespace_url() == namespace && element.tag_name() == local
    }

    /// The elements of one subtree in the namespace `namespace` with the local name `local`, in
    /// document order.
    fn elements_named(element: &XmlElement, namespace: &str, local: &str) -> Vec<XmlElement> {
        element
            .recursive_child_elements()
            .into_iter()
            .filter(|child| is(child, namespace, local))
            .collect()
    }

    /// An element in a namespace with a prefix, the prefix declared on it when it is not in
    /// scope yet (the first element of each namespace declares it).
    fn prefixed_element(
        document: &Document,
        prefix: &'static str,
        namespace: &'static str,
        local: &str,
    ) -> XmlElement {
        XmlElement::new_qualified(document.clone(), local, (prefix, namespace))
    }

    /// The expanded name of a `prefix:local` attribute of one of the constant namespaces.
    fn qualified(prefix: &'static str, namespace: &'static str, local: &str) -> QualifiedName {
        let ns = Namespace::prefixed(namespace, prefix)
            .expect("the RDF namespaces are valid XML namespaces");
        QualifiedName::with_namespace(local, &ns).expect("the RDF attribute names are valid")
    }
}

#[cfg(feature = "sbml")]
pub(crate) use xml_side::{
    QualifiedResource, build_annotation, read_model, read_qualifiers, resources_to_compact,
};
