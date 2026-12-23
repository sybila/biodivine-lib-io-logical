/// A link from a model or a variable to a resource that describes it, such as an entry in a
/// database or an article.
///
/// Both parts are kept as text, because the file formats use different vocabularies.
///
/// ```
/// use biodivine_lib_io_logical::Annotation;
///
/// let annotation = Annotation::new("isDescribedBy", "https://identifiers.org/pubmed:19144179");
/// assert_eq!(annotation.qualifier(), "isDescribedBy");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Annotation {
    qualifier: String,
    resource: String,
}

impl Annotation {
    /// Creates a link with the given relation to the given resource.
    pub fn new(qualifier: impl Into<String>, resource: impl Into<String>) -> Self {
        Self {
            qualifier: qualifier.into(),
            resource: resource.into(),
        }
    }

    /// The relation between the annotated object and the resource, such as `is` or
    /// `isDescribedBy`.
    pub fn qualifier(&self) -> &str {
        &self.qualifier
    }

    /// The resource, usually as a URL.
    pub fn resource(&self) -> &str {
        &self.resource
    }
}

/// A person who created a model or contributed to it.
///
/// ```
/// use biodivine_lib_io_logical::Person;
///
/// let person = Person { family: Some("Thomas".to_owned()), ..Person::default() };
/// assert_eq!(person.given, None);
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Person {
    /// The family name.
    pub family: Option<String>,
    /// The given name.
    pub given: Option<String>,
    /// The organization that the person belongs to.
    pub organization: Option<String>,
    /// The email address.
    pub email: Option<String>,
}

/// The annotations of a model or a variable. All lists keep the order of the source.
///
/// Usually, only models have creators, contributors and dates. The annotations of a variable can hold
/// them, but most file formats cannot write them.
///
/// ```
/// use biodivine_lib_io_logical::{Annotation, Annotations};
///
/// let mut annotations = Annotations::new();
/// annotations.links.push(Annotation::new("is", "https://identifiers.org/uniprot:P04637"));
/// annotations.notes.push("The activity depends on the cell type.".to_owned());
/// assert!(!annotations.is_empty());
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Annotations {
    /// Links to resources that describe the object.
    pub links: Vec<Annotation>,
    /// Notes as free text.
    pub notes: Vec<String>,
    /// The people who created the model.
    pub creators: Vec<Person>,
    /// The people who contributed to the model.
    pub contributors: Vec<Person>,
    /// The date when the model was created, in the form used by the source.
    pub created: Option<String>,
    /// The date of the last change of the model, in the form used by the source.
    pub modified: Option<String>,
}

impl Annotations {
    /// Creates empty annotations.
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether there is no content at all.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}
