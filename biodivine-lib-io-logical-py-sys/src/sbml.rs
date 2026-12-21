//! The SBML-qual converter: the two converter functions, over the SBML wrapper crate's `Sbml`
//! class.
//!
//! This module defines no SBML class of its own. The converter takes and returns
//! `biodivine_lib_sbml_py_sys::PySbml` — the one Python class per SBML type, defined by
//! `biodivine-lib-sbml-py-sys` — so a document built or read by the SBML wrapper is accepted here
//! unchanged, and a converted document is one the SBML wrapper accepts.

use biodivine_lib_sbml_sys::PySbml;
use pyo3::exceptions::PyTypeError;
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::PyModule;

use crate::conversion::{PyConversion, PyConversionOptions};
use crate::errors::Result;
use crate::logical::PyLogicalModel;

/// Reads the Rust document behind an SBML wrapper instance.
///
/// The wrapper keeps the document as an XML DOM handle; its `rust_element` bridge (the method the
/// XML DOM wrapper crate publishes for exactly this) hands the element back, and the SBML library
/// recognises the document it belongs to.
fn rust_document(document: &Bound<'_, PyAny>) -> Result<biodivine_lib_sbml::Sbml> {
    let wrapper = document.cast::<PySbml>().map_err(|_| {
        let name = document
            .get_type()
            .name()
            .ok()
            .and_then(|name| name.extract::<String>().ok())
            .unwrap_or_else(|| "<unknown>".to_owned());
        PyTypeError::new_err(format!(
            "expected an SBML document (the `Sbml` class of the SBML wrapper), got {name}"
        ))
    })?;
    // The wrapper hands its `<sbml>` element out as the XML DOM `Element` class (the one class
    // both libraries share); the SBML library recognises the document that element belongs to.
    let element = wrapper.getattr("element")?;
    let element = element.extract::<pyo3::PyRef<'_, biodivine_lib_xml_dom_sys::PyElement>>()?;
    let xml_element = biodivine_lib_sbml::xml::XmlElement::new(element.rust_element().clone());
    biodivine_lib_sbml::Sbml::try_for_child_element(&xml_element).ok_or_else(|| {
        PyValueError::new_err("the object is not an SBML document: its root element is not <sbml>")
    })
}

/// Converts an SBML-qual document to the common model.
///
/// The mirror of `biodivine_lib_io_logical::sbml::to_logical`. The argument is the `Sbml` class
/// of the SBML wrapper (`biodivine-lib-sbml-py-sys`); anything else raises a `TypeError`. The GIL
/// is released around the conversion.
///
/// # Errors
///
/// Raises [`ConversionError`](crate::PyConversionError) with every entry that made the conversion
/// fail.
#[pyfunction]
fn sbml_to_logical(py: Python<'_>, document: &Bound<'_, PyAny>) -> PyResult<PyConversion> {
    let source = rust_document(document)?;
    let conversion = py
        .detach(move || biodivine_lib_io_logical::sbml::to_logical(&source))
        .map_err(|error| crate::errors::conversion_error_to_pyerr(py, &error))?;
    let report = conversion.report().clone();
    let value = PyLogicalModel::from_inner(conversion.into_value())
        .into_pyobject(py)?
        .into_any()
        .into();
    Ok(PyConversion::new(value, &report))
}

/// Converts the common model to an SBML-qual document.
///
/// The mirror of `biodivine_lib_io_logical::sbml::from_logical`. The result is an instance of the
/// `Sbml` class of the SBML wrapper, so the SBML wrapper reads, validates and writes it. The GIL
/// is released around the conversion.
///
/// # Errors
///
/// Raises [`ConversionError`](crate::PyConversionError) with every entry that made the conversion
/// fail.
#[pyfunction]
fn sbml_from_logical(
    py: Python<'_>,
    model: &PyLogicalModel,
    options: &PyConversionOptions,
) -> PyResult<PyConversion> {
    let source = model.inner().clone();
    let options = options.inner().clone();
    let conversion = py
        .detach(move || biodivine_lib_io_logical::sbml::from_logical(&source, &options))
        .map_err(|error| crate::errors::conversion_error_to_pyerr(py, &error))?;
    let report = conversion.report().clone();
    let value = PySbml::from(conversion.into_value())
        .into_pyobject(py)?
        .into_any()
        .into();
    Ok(PyConversion::new(value, &report))
}

/// Registers the SBML converter functions on `module`.
///
/// No class is registered: the SBML classes are the SBML wrapper crate's, and this module only
/// adds the two converter functions.
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(sbml_to_logical, module)?)?;
    module.add_function(wrap_pyfunction!(sbml_from_logical, module)?)?;
    Ok(())
}
