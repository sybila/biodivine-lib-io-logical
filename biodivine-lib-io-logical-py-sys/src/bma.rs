//! The conversions of BMA models. The class of the models is [`PyBmaModel`] of the crate
//! `biodivine-lib-io-bma-py-sys`, so models can be passed between both Python modules.

use crate::conversion::{PyConversion, PyConversionOptions, convert_from, convert_to};
use crate::logical::PyLogicalModel;
use biodivine_lib_io_bma_py_sys::PyBmaModel;
use biodivine_lib_io_logical::bma::{from_logical, to_logical};
use pyo3::prelude::*;

/// Converts a `BmaModel` of the module `io_bma` to a `LogicalModel`.
#[pyfunction]
fn bma_to_logical(py: Python<'_>, model: &PyBmaModel) -> PyResult<PyConversion> {
    convert_from(py, || to_logical(model.rust_model()))
}

/// Converts a `LogicalModel` to a `BmaModel` of the module `io_bma`.
#[pyfunction(signature = (model, options = None))]
fn bma_from_logical(
    py: Python<'_>,
    model: &PyLogicalModel,
    options: Option<&PyConversionOptions>,
) -> PyResult<PyConversion> {
    convert_to(py, model, options, from_logical, PyBmaModel::from)
}

/// Adds the content of this file to the Python module.
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(bma_to_logical, module)?)?;
    module.add_function(wrap_pyfunction!(bma_from_logical, module)?)
}
