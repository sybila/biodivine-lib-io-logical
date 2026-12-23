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

use crate::conversion::{PyConversion, PyConversionOptions, convert_from, convert_to};
use crate::logical::PyLogicalModel;
use biodivine_lib_io_logical::ginsim::{from_logical, to_logical};
use pyo3::prelude::*;

/// Converts a `GinsimModel` to a `LogicalModel`.
#[pyfunction]
fn ginsim_to_logical(py: Python<'_>, model: &PyGinsimModel) -> PyResult<PyConversion> {
    convert_from(py, || to_logical(&model.inner))
}

/// Converts a `LogicalModel` to a `GinsimModel`.
#[pyfunction(signature = (model, options = None))]
fn ginsim_from_logical(
    py: Python<'_>,
    model: &PyLogicalModel,
    options: Option<&PyConversionOptions>,
) -> PyResult<PyConversion> {
    convert_to(py, model, options, from_logical, PyGinsimModel::from)
}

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
    module.add_class::<PyGinsimXmlElement>()?;
    module.add_function(wrap_pyfunction!(ginsim_to_logical, module)?)?;
    module.add_function(wrap_pyfunction!(ginsim_from_logical, module)?)
}
