//! The GINsim format: [`PyGinsimModel`] and its parts.

mod edge;
mod model;
mod parts;
mod variable;
mod xml;

pub use edge::{PyGinsimEdge, PyGinsimSign};
pub use model::PyGinsimModel;
pub use parts::{PyGinsimAnnotation, PyGinsimArchiveEntry, PyGinsimInitialState};
pub use variable::{
    PyGinsimExpressionTerm, PyGinsimParameter, PyGinsimUpdateFunction, PyGinsimUpdateTerm,
    PyGinsimVariable,
};
pub use xml::PyGinsimXmlElement;

use pyo3::prelude::*;

/// Adds the content of this module to the Python module.
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<PyGinsimModel>()?;
    module.add_class::<PyGinsimVariable>()?;
    module.add_class::<PyGinsimParameter>()?;
    module.add_class::<PyGinsimExpressionTerm>()?;
    module.add_class::<PyGinsimUpdateFunction>()?;
    module.add_class::<PyGinsimUpdateTerm>()?;
    module.add_class::<PyGinsimEdge>()?;
    module.add_class::<PyGinsimSign>()?;
    module.add_class::<PyGinsimAnnotation>()?;
    module.add_class::<PyGinsimInitialState>()?;
    module.add_class::<PyGinsimArchiveEntry>()?;
    module.add_class::<PyGinsimXmlElement>()
}
