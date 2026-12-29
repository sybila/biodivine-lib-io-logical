//! Links to databases, notes and properties: [`PyAnnotations`], [`PyAnnotation`] and [`PyProperty`].

use crate::convert::{unwrap_all, wrap_all};
use crate::macros::class;
use biodivine_lib_io_logical::{Annotation, Annotations, Property};

class! {
    /// A link from a model or a part of it to a resource, usually an entry of a database.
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
    /// Any other information about a part of a model: a value with a path of keys.
    frozen "Property", PyProperty(Property);
    repr |it| format!("{:?}", it);
    properties {
        /// The keys, such as `["layout", "x"]`.
        path: Vec<String> = |it| it.path().to_vec();
        value: &str;
    }

    #[new]
    fn new(path: Vec<String>, value: String) -> Self {
        Property::new(path, value).into()
    }
}

class! {
    /// All annotations of a model, a variable, a regulation or an uninterpreted function.
    ///
    /// The object cannot be changed. To change the annotations of a model, create a new object and
    /// pass it to `set_annotations`.
    frozen "Annotations", PyAnnotations(Annotations);
    repr |it| format!("{:?}", it);
    properties {
        links: Vec<PyAnnotation> = |it| wrap_all(&it.links);
        notes: Vec<String> = |it| it.notes.clone();
        properties: Vec<PyProperty> = |it| wrap_all(&it.properties);
        /// Whether there is no content at all.
        is_empty: bool;
    }

    #[new]
    #[pyo3(signature = (*, links = vec![], notes = vec![], properties = vec![]))]
    fn new(links: Vec<PyAnnotation>, notes: Vec<String>, properties: Vec<PyProperty>) -> Self {
        let annotations = Annotations {
            links: unwrap_all(links),
            notes,
            properties: unwrap_all(properties),
        };
        annotations.into()
    }
}
