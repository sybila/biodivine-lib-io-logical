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

/// The annotations of one variable: an ordered list of qualifier–resource pairs and an ordered
/// list of notes. Both lists keep the order of the source and never use a hash-map iteration
/// order, so every view of them is deterministic.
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
}
