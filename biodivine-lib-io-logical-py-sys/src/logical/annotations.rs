//! Links to databases, notes and authors: [`PyAnnotations`], [`PyAnnotation`] and [`PyPerson`].

use crate::convert::{unwrap_all, wrap_all};
use crate::macros::class;
use biodivine_lib_io_logical::{Annotation, Annotations, Person};

class! {
    /// A link from a model or a variable to a resource, usually an entry of a database.
    frozen "Annotation", PyAnnotation(Annotation);
    repr |it| format!("{:?}", it);
    properties {
        /// The relation between the annotated object and the resource, such as `is`.
        qualifier: &str;
        /// The resource, usually as a URL.
        resource: &str;
    }

    #[new]
    fn new(qualifier: &str, resource: &str) -> Self {
        Annotation::new(qualifier, resource).into()
    }
}

class! {
    /// An author of a model or of a file.
    frozen "Person", PyPerson(Person);
    repr |it| format!("{:?}", it);
    properties {
        family: Option<&str> = |it| it.family.as_deref();
        given: Option<&str> = |it| it.given.as_deref();
        organization: Option<&str> = |it| it.organization.as_deref();
        email: Option<&str> = |it| it.email.as_deref();
    }

    #[new]
    #[pyo3(signature = (*, family = None, given = None, organization = None, email = None))]
    fn new(
        family: Option<String>,
        given: Option<String>,
        organization: Option<String>,
        email: Option<String>,
    ) -> Self {
        let person = Person {
            family,
            given,
            organization,
            email,
        };
        person.into()
    }
}

class! {
    /// All annotations of a model or of a variable.
    ///
    /// The object cannot be changed. To change the annotations of a model, create a new object and
    /// pass it to `set_annotations`.
    frozen "Annotations", PyAnnotations(Annotations);
    repr |it| format!("{:?}", it);
    properties {
        links: Vec<PyAnnotation> = |it| wrap_all(&it.links);
        notes: Vec<String> = |it| it.notes.clone();
        /// The authors of the model.
        creators: Vec<PyPerson> = |it| wrap_all(&it.creators);
        /// The authors of the file.
        contributors: Vec<PyPerson> = |it| wrap_all(&it.contributors);
        /// The time when the model was created, as a text.
        created: Option<&str> = |it| it.created.as_deref();
        /// The time when the model was last changed, as a text.
        modified: Option<&str> = |it| it.modified.as_deref();
        /// Whether there is no content at all.
        is_empty: bool;
    }

    #[new]
    #[pyo3(signature = (
        *, links = vec![], notes = vec![], creators = vec![], contributors = vec![],
        created = None, modified = None
    ))]
    fn new(
        links: Vec<PyAnnotation>,
        notes: Vec<String>,
        creators: Vec<PyPerson>,
        contributors: Vec<PyPerson>,
        created: Option<String>,
        modified: Option<String>,
    ) -> Self {
        let annotations = Annotations {
            links: unwrap_all(links),
            notes,
            creators: unwrap_all(creators),
            contributors: unwrap_all(contributors),
            created,
            modified,
        };
        annotations.into()
    }
}
