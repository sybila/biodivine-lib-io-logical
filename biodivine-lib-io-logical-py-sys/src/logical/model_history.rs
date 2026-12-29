//! Who created a model, and when: [`PyModelHistory`] and [`PyPerson`].

use crate::convert::{unwrap_all, wrap_all};
use crate::macros::class;
use biodivine_lib_io_logical::{ModelHistory, Person};

class! {
    /// Who created a model, and when.
    ///
    /// The object cannot be changed. To change the history of a model, create a new object and pass
    /// it to `set_history`.
    frozen "ModelHistory", PyModelHistory(ModelHistory);
    repr |it| format!("{:?}", it);
    properties {
        /// The authors of the model.
        creators: Vec<PyPerson> = |it| wrap_all(&it.creators);
        /// Other people who worked on it, such as the ones who wrote a published model into a file.
        contributors: Vec<PyPerson> = |it| wrap_all(&it.contributors);
        /// The date when the model was created, as a text.
        created: Option<&str> = |it| it.created.as_deref();
        /// The date of the last change, as a text.
        modified: Option<&str> = |it| it.modified.as_deref();
        /// Whether there is no content at all.
        is_empty: bool;
    }

    #[new]
    #[pyo3(signature = (
        *, creators = vec![], contributors = vec![], created = None, modified = None
    ))]
    fn new(
        creators: Vec<PyPerson>,
        contributors: Vec<PyPerson>,
        created: Option<String>,
        modified: Option<String>,
    ) -> Self {
        let history = ModelHistory {
            creators: unwrap_all(creators),
            contributors: unwrap_all(contributors),
            created,
            modified,
        };
        history.into()
    }
}

class! {
    /// A person in the `ModelHistory` of a model.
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
