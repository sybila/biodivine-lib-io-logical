//! Small parts of a GINsim model: [`PyGinsimAnnotation`], [`PyGinsimInitialState`] and
//! [`PyGinsimArchiveEntry`].

use crate::convert::repr;
use crate::errors::model_error;
use crate::macros::class;
use biodivine_lib_io_ginsim::{Annotation, ArchiveEntry, InitialState};
use pyo3::prelude::*;

class! {
    /// The links and the comment of a model, a variable or an edge.
    frozen "GinsimAnnotation", PyGinsimAnnotation(Annotation);
    repr |it| format!("GinsimAnnotation({:?}, {:?})", it.links(), it.comment());
    properties {
        links: Vec<String> = |it| it.links().to_vec();
        /// The comment, or an empty text when there is none.
        comment: &str;
        /// Whether there are no links and no comment.
        is_empty: bool;
    }

    #[new]
    #[pyo3(signature = (links = vec![], comment = String::new()))]
    fn new(links: Vec<String>, comment: String) -> PyResult<Self> {
        let annotation = links
            .into_iter()
            .try_fold(Annotation::new(), Annotation::with_link);
        let annotation = annotation.and_then(|it| it.with_comment(comment));
        Ok(annotation.map_err(model_error)?.into())
    }
}

class! {
    /// A set of initial states: the possible levels of some variables.
    frozen "GinsimInitialState", PyGinsimInitialState(InitialState);
    repr |it| repr("GinsimInitialState", it.name());
    properties {
        /// The name, or an empty text when there is none.
        name: &str;
    }

    /// Creates a set of states from its name, which can be empty, and from pairs of a variable and
    /// its possible levels.
    #[new]
    fn new(name: &str, levels: Vec<(String, Vec<u32>)>) -> PyResult<Self> {
        let state = InitialState::new(name, levels);
        Ok(state.map_err(model_error)?.into())
    }

    /// The pairs of a variable and its possible levels.
    #[getter]
    fn levels(&self) -> Vec<(String, Vec<u32>)> {
        let levels = self.inner.levels();
        let copy = |(variable, levels): (&str, &[u32])| (variable.to_owned(), levels.to_vec());
        levels.map(copy).collect()
    }
}

class! {
    /// A file in an archive that is not a part of the model, such as the simulation settings.
    frozen "GinsimArchiveEntry", PyGinsimArchiveEntry(ArchiveEntry);
    repr |it| repr("GinsimArchiveEntry", it.name());
    properties {
        /// The name with the path in the archive.
        name: &str;
        /// The content of the file (`bytes`).
        content: &[u8];
    }
}
