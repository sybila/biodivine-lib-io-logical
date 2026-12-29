/// Who created a model, and when.
///
/// All lists keep the order of the source, and the dates have the form used by the source.
///
/// ```
/// use biodivine_lib_io_logical::{LogicalModel, Person};
///
/// let mut model = LogicalModel::new();
/// let history = model.history_mut();
/// history.creators.push(Person { family: Some("Thomas".to_owned()), ..Person::default() });
/// history.created = Some("1995-03-01".to_owned());
/// assert!(!model.history().is_empty());
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct ModelHistory {
    /// The authors of the model.
    pub creators: Vec<Person>,
    /// Other people who worked on it, such as the ones who wrote a published model into a file.
    pub contributors: Vec<Person>,
    /// The date when the model was created.
    pub created: Option<String>,
    /// The date of the last change.
    pub modified: Option<String>,
}

impl ModelHistory {
    /// Creates an empty history.
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether there is no content at all.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// A person in the [`ModelHistory`] of a model.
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
