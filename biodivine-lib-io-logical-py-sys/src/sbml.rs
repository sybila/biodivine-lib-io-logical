//! The conversions of SBML documents. The class of the documents is [`PySbml`] of the crate
//! `biodivine-lib-sbml-py-sys`, so documents can be passed between both Python modules.

use crate::conversion::{PyConversion, PyConversionOptions, convert_from, convert_to};
use crate::logical::PyLogicalModel;
use biodivine_lib_io_logical::sbml::{from_logical, to_logical};
use biodivine_lib_sbml::Sbml;
use biodivine_lib_sbml::xml::{SbmlObject, XmlElement};
use biodivine_lib_sbml_sys::PySbml;
use biodivine_lib_xml_dom_sys::PyElement;
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;

/// Converts an `Sbml` document of the module `sbml` to a `LogicalModel`.
#[pyfunction]
fn sbml_to_logical(py: Python<'_>, document: &Bound<'_, PySbml>) -> PyResult<PyConversion> {
    // The class has no Rust method for the document, but its root element is the same object.
    let root = document.getattr("element")?;
    let root = root.cast::<PyElement>()?.borrow().rust_element().clone();
    let document = Sbml::try_from_element(XmlElement::new(root));
    let document = document.ok_or_else(|| {
        PyValueError::new_err("the root of the document is not an `sbml` element")
    })?;
    convert_from(py, || to_logical(&document))
}

/// Converts a `LogicalModel` to an `Sbml` document of the module `sbml`.
#[pyfunction(signature = (model, options = None))]
fn sbml_from_logical(
    py: Python<'_>,
    model: &PyLogicalModel,
    options: Option<&PyConversionOptions>,
) -> PyResult<PyConversion> {
    convert_to(py, model, options, from_logical, PySbml::from)
}

/// Adds the content of this file to the Python module.
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(sbml_to_logical, module)?)?;
    module.add_function(wrap_pyfunction!(sbml_from_logical, module)?)
}
