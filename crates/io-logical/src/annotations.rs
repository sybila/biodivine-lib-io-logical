//! Annotations attached to a variable: qualifier–resource pairs and free-text notes.

/// One qualifier–resource pair of an annotation, as used by the RDF annotations of the
/// BioModels and SBML-qual worlds: a *qualifier* says what the annotation is about, and a
/// *resource* says where to find the information it names. Both are written as they appear
/// in the source; this type imposes no vocabulary of its own.
///
/// ```
/// use biodivine_lib_io_logical::Annotation;
///
/// let annotation = Annotation::new("resource", "https://identifiers.org/go:0008150");
/// assert_eq!(annotation.qualifier(), "resource");
/// assert_eq!(annotation.resource(), "https://identifiers.org/go:0008150");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Annotation {
    qualifier: String,
    resource: String,
}

impl Annotation {
    /// A pair with the given qualifier and resource. The texts are kept exactly as given.
    pub fn new(qualifier: impl Into<String>, resource: impl Into<String>) -> Self {
        Annotation {
            qualifier: qualifier.into(),
            resource: resource.into(),
        }
    }

    /// What the annotation is about.
    pub fn qualifier(&self) -> &str {
        &self.qualifier
    }

    /// Where to find the information the qualifier names.
    pub fn resource(&self) -> &str {
        &self.resource
    }
}

/// The annotations of one variable, or of the model as a whole: an ordered list of
/// qualifier–resource pairs, an ordered list of notes, and — at the model level, where the
/// BioModels vocabulary puts them — the people who made the model and the dates of its history.
/// All lists keep the order of the source and never use a hash-map iteration order, so every
/// view of them is deterministic.
///
/// A variable's annotations carry the first two kinds only: creators, contributors and dates
/// describe the model, not a variable, and stay empty on one.
///
/// ```
/// use biodivine_lib_io_logical::{Annotation, Annotations};
///
/// let mut annotations = Annotations::new();
/// annotations.add_qualifier(Annotation::new("term", "crispr"));
/// annotations.add_note("describes the knockout experiment");
/// assert_eq!(annotations.qualifiers().len(), 1);
/// assert_eq!(annotations.notes(), ["describes the knockout experiment"]);
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Annotations {
    qualifiers: Vec<Annotation>,
    notes: Vec<String>,
    creators: Vec<Person>,
    contributors: Vec<Person>,
    created: Option<String>,
    modified: Option<String>,
}

impl Annotations {
    /// Annotations without any qualifier or note.
    pub fn new() -> Self {
        Annotations::default()
    }

    /// The qualifier–resource pairs, in source order.
    pub fn qualifiers(&self) -> &[Annotation] {
        &self.qualifiers
    }

    /// The notes, in source order.
    pub fn notes(&self) -> &[String] {
        &self.notes
    }

    /// Adds one qualifier–resource pair at the end. Pairs are not de-duplicated: a source may
    /// repeat a qualifier, and the model keeps what the source says.
    pub fn add_qualifier(&mut self, annotation: Annotation) {
        self.qualifiers.push(annotation);
    }

    /// Adds one note at the end. Notes are not de-duplicated.
    pub fn add_note(&mut self, note: impl Into<String>) {
        self.notes.push(note.into());
    }

    /// The creators of the model, in source order; empty on a variable's annotations.
    pub fn creators(&self) -> &[Person] {
        &self.creators
    }

    /// The contributors of the model, in source order; empty on a variable's annotations.
    pub fn contributors(&self) -> &[Person] {
        &self.contributors
    }

    /// Adds one creator at the end.
    pub fn add_creator(&mut self, person: Person) {
        self.creators.push(person);
    }

    /// Adds one contributor at the end.
    pub fn add_contributor(&mut self, person: Person) {
        self.contributors.push(person);
    }

    /// The date the model was created, as the source writes it (an ISO-8601 date in the
    /// vocabularies that carry one); `None` when the source has none.
    pub fn created(&self) -> Option<&str> {
        self.created.as_deref()
    }

    /// The date the model was last modified, as the source writes it; `None` when the source has
    /// none.
    pub fn modified(&self) -> Option<&str> {
        self.modified.as_deref()
    }

    /// Sets the creation date. The text is kept as given; a format that writes it somewhere
    /// structured writes what it holds.
    pub fn set_created(&mut self, created: Option<impl Into<String>>) {
        self.created = created.map(Into::into);
    }

    /// Sets the modification date, as [`created`](Self::set_created) does for the creation date.
    pub fn set_modified(&mut self, modified: Option<impl Into<String>>) {
        self.modified = modified.map(Into::into);
    }

    /// Whether the annotations hold nothing at all: no qualifier, no note, no creator, no
    /// contributor and no date.
    pub fn is_empty(&self) -> bool {
        self.qualifiers.is_empty()
            && self.notes.is_empty()
            && self.creators.is_empty()
            && self.contributors.is_empty()
            && self.created.is_none()
            && self.modified.is_none()
    }
}

/// One person of a model's history — a creator or a contributor — as the vocabularies that carry
/// people spell them: a family name, a given name, an organization and an email, each optional.
///
/// ```
/// use biodivine_lib_io_logical::Person;
///
/// let person = Person::new()
///     .with_family("Pastva")
///     .with_given("Samuel")
///     .with_organization("Inria");
/// assert_eq!(person.family(), Some("Pastva"));
/// assert_eq!(person.email(), None);
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Person {
    family: Option<String>,
    given: Option<String>,
    organization: Option<String>,
    email: Option<String>,
}

impl Person {
    /// A person without any of the four parts.
    pub fn new() -> Self {
        Person::default()
    }

    /// The family name, as the source writes it.
    pub fn family(&self) -> Option<&str> {
        self.family.as_deref()
    }

    /// The given name, as the source writes it.
    pub fn given(&self) -> Option<&str> {
        self.given.as_deref()
    }

    /// The organization, as the source writes it.
    pub fn organization(&self) -> Option<&str> {
        self.organization.as_deref()
    }

    /// The email address, as the source writes it.
    pub fn email(&self) -> Option<&str> {
        self.email.as_deref()
    }

    /// Sets the family name.
    pub fn with_family(mut self, family: impl Into<String>) -> Self {
        self.family = Some(family.into());
        self
    }

    /// Sets the given name.
    pub fn with_given(mut self, given: impl Into<String>) -> Self {
        self.given = Some(given.into());
        self
    }

    /// Sets the organization.
    pub fn with_organization(mut self, organization: impl Into<String>) -> Self {
        self.organization = Some(organization.into());
        self
    }

    /// Sets the email address.
    pub fn with_email(mut self, email: impl Into<String>) -> Self {
        self.email = Some(email.into());
        self
    }
}
