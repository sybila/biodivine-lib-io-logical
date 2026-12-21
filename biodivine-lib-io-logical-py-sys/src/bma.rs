//! The BMA format: [`PyBmaModel`] and its network classes, the import options and the converter
//! functions.
//!
//! The wrapper mirrors the repaired API of `biodivine-lib-io-bma`: the model holds a network, a
//! layout and metadata, and reads and writes JSON and XML. The deprecated surface of the library
//! (the reporter plumbing and the two `get_*` methods) is not wrapped. The layout is reachable
//! through the JSON and XML text, not as a class tree.

use biodivine_lib_io_bma::BmaModel;
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyModule};

use crate::conversion::{PyConversion, PyConversionOptions};
use crate::errors::{Result, format_error};
use crate::logical::PyLogicalModel;

/// A BMA model: the network, the layout and the metadata of a Boolean or multi-valued model.
///
/// The mirror of `biodivine_lib_io_bma::BmaModel`. `from_json_string` and `from_xml_string` parse;
/// `to_json_string` and `to_xml_string` write; the metadata is a deterministic ordered mapping.
#[pyclass(module = "biodivine_sys.io_logical", from_py_object, name = "BmaModel")]
#[derive(Debug, Clone)]
pub struct PyBmaModel {
    inner: BmaModel,
}

impl PyBmaModel {
    /// Wraps a Rust model.
    pub(crate) fn from_inner(inner: BmaModel) -> Self {
        PyBmaModel { inner }
    }
}

#[pymethods]
impl PyBmaModel {
    /// Reads a model from its JSON text.
    ///
    /// Raises:
    ///     FormatError: if the text is not a BMA document.
    #[staticmethod]
    fn from_json_string(py: Python<'_>, json: String) -> Result<Self> {
        let model = py
            .detach(move || BmaModel::from_json_string(&json))
            .map_err(format_error)?;
        Ok(PyBmaModel { inner: model })
    }

    /// Reads a model from its XML text.
    ///
    /// Raises:
    ///     FormatError: if the text is not a BMA document.
    #[staticmethod]
    fn from_xml_string(py: Python<'_>, xml: String) -> Result<Self> {
        let model = py
            .detach(move || BmaModel::from_xml_string(&xml))
            .map_err(format_error)?;
        Ok(PyBmaModel { inner: model })
    }

    /// Writes the model as JSON text.
    fn to_json_string(&self, py: Python<'_>) -> Result<String> {
        let model = self.inner.clone();
        py.detach(move || model.to_json_string())
            .map_err(format_error)
    }

    /// Writes the model as pretty JSON text.
    fn to_json_string_pretty(&self, py: Python<'_>) -> Result<String> {
        let model = self.inner.clone();
        py.detach(move || model.to_json_string_pretty())
            .map_err(format_error)
    }

    /// Writes the model as XML text.
    fn to_xml_string(&self, py: Python<'_>) -> Result<String> {
        let model = self.inner.clone();
        py.detach(move || model.to_xml_string())
            .map_err(format_error)
    }

    /// Whether every variable is Boolean.
    #[getter]
    fn is_boolean(&self) -> bool {
        self.inner.is_boolean()
    }

    /// The highest level any variable of the model takes.
    #[getter]
    fn max_variable_level(&self) -> u32 {
        self.inner.max_variable_level()
    }

    /// The network of the model.
    #[getter]
    fn network(&self) -> PyBmaNetwork {
        PyBmaNetwork {
            inner: self.inner.network().clone(),
        }
    }

    /// The metadata of the model, in its deterministic order.
    #[getter]
    fn metadata<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let dict = PyDict::new(py);
        for (key, value) in self.inner.metadata() {
            dict.set_item(key, value)?;
        }
        Ok(dict)
    }
}

/// The network of a BMA model: its variables and relationships.
#[pyclass(
    module = "biodivine_sys.io_logical",
    frozen,
    from_py_object,
    name = "BmaNetwork"
)]
#[derive(Debug, Clone)]
pub struct PyBmaNetwork {
    inner: biodivine_lib_io_bma::BmaNetwork,
}

#[pymethods]
impl PyBmaNetwork {
    /// The name of the network.
    #[getter]
    fn name(&self) -> &str {
        self.inner.name()
    }

    /// The variables, in the order the network holds them.
    #[getter]
    fn variables(&self) -> Vec<PyBmaVariable> {
        self.inner
            .variables()
            .iter()
            .map(|variable| PyBmaVariable {
                inner: variable.clone(),
            })
            .collect()
    }

    /// The relationships, in the order the network holds them.
    #[getter]
    fn relationships(&self) -> Vec<PyBmaRelationship> {
        self.inner
            .relationships()
            .iter()
            .map(|relationship| PyBmaRelationship {
                id: relationship.id(),
                source: relationship.source(),
                target: relationship.target(),
                relationship_type: match relationship.relationship_type() {
                    biodivine_lib_io_bma::RelationshipType::Activator => "Activator".to_owned(),
                    biodivine_lib_io_bma::RelationshipType::Inhibitor => "Inhibitor".to_owned(),
                    biodivine_lib_io_bma::RelationshipType::Unknown(text) => text.clone(),
                },
            })
            .collect()
    }
}

/// One variable of a BMA network.
#[pyclass(
    module = "biodivine_sys.io_logical",
    frozen,
    from_py_object,
    name = "BmaVariable"
)]
#[derive(Debug, Clone)]
pub struct PyBmaVariable {
    inner: biodivine_lib_io_bma::BmaVariable,
}

#[pymethods]
impl PyBmaVariable {
    /// The identifier of the variable.
    #[getter]
    fn id(&self) -> u32 {
        self.inner.id()
    }

    /// The name of the variable.
    #[getter]
    fn name(&self) -> &str {
        self.inner.name()
    }

    /// The `(min, max)` range of the variable.
    #[getter]
    fn range(&self) -> (u32, u32) {
        self.inner.range()
    }

    /// The minimum and maximum level, as the library names them.
    #[getter]
    fn min_level(&self) -> u32 {
        self.inner.min_level()
    }

    #[getter]
    fn max_level(&self) -> u32 {
        self.inner.max_level()
    }

    /// The formula of the variable, as text, or `None` when it has none. An invalid formula is
    /// the text the format holds.
    #[getter]
    fn formula(&self) -> Option<String> {
        self.inner.formula().map(|_| self.inner.formula_string())
    }

    /// Whether the variable is Boolean.
    #[getter]
    fn is_boolean(&self) -> bool {
        self.inner.is_boolean()
    }
}

/// One relationship of a BMA network.
#[pyclass(
    module = "biodivine_sys.io_logical",
    frozen,
    from_py_object,
    name = "BmaRelationship"
)]
#[derive(Debug, Clone)]
pub struct PyBmaRelationship {
    id: u32,
    source: u32,
    target: u32,
    relationship_type: String,
}

#[pymethods]
impl PyBmaRelationship {
    /// The identifier of the relationship.
    #[getter]
    fn id(&self) -> u32 {
        self.id
    }

    /// The variable the relationship starts at.
    #[getter]
    fn source(&self) -> u32 {
        self.source
    }

    /// The variable the relationship ends at.
    #[getter]
    fn target(&self) -> u32 {
        self.target
    }

    /// The kind of the relationship (`"activator"` or `"inhibitor"`).
    #[getter]
    fn relationship_type(&self) -> &str {
        &self.relationship_type
    }
}

/// The options of the BMA import.
///
/// The mirror of `biodivine_lib_io_logical::bma::BmaImportOptions`.
#[pyclass(
    module = "biodivine_sys.io_logical",
    from_py_object,
    name = "BmaImportOptions"
)]
#[derive(Debug, Clone, Default)]
pub struct PyBmaImportOptions {
    inner: biodivine_lib_io_logical::bma::BmaImportOptions,
}

#[pymethods]
impl PyBmaImportOptions {
    /// The default options.
    #[new]
    fn new() -> Self {
        Self::default()
    }

    /// The maximum number of rows a formula evaluation may enumerate.
    #[getter]
    fn table_size_limit(&self) -> usize {
        self.inner.table_size_limit()
    }

    /// The options with the table size limit set.
    fn with_table_size_limit(&self, limit: usize) -> Self {
        PyBmaImportOptions {
            inner: self.inner.with_table_size_limit(limit),
        }
    }
}

impl PyBmaImportOptions {
    /// The Rust options behind the wrapper. Public for the bridge of the aggregate extension
    /// (`biodivine-py-sys`), which converts BMA models through the converters of this crate
    /// with the options of the caller.
    pub fn inner(&self) -> &biodivine_lib_io_logical::bma::BmaImportOptions {
        &self.inner
    }
}

/// Reads a BMA model into the common model, with the default options.
///
/// The mirror of `biodivine_lib_io_logical::bma::to_logical`. The GIL is released around the
/// conversion.
#[pyfunction]
fn bma_to_logical(py: Python<'_>, model: &PyBmaModel) -> PyResult<PyConversion> {
    let source = model.inner.clone();
    let conversion = py
        .detach(move || biodivine_lib_io_logical::bma::to_logical(&source))
        .map_err(|error| crate::errors::conversion_error_to_pyerr(py, &error))?;
    let report = conversion.report().clone();
    let value = PyLogicalModel::from_inner(conversion.into_value())
        .into_pyobject(py)?
        .into_any()
        .into();
    Ok(PyConversion::new(value, &report))
}

/// Reads a BMA model into the common model, with the import options.
///
/// The mirror of `biodivine_lib_io_logical::bma::to_logical_with`: the only import whose limit is
/// raisable, because a large function table is a legitimate model the default bound refuses.
/// The GIL is released around the conversion.
#[pyfunction]
fn bma_to_logical_with(
    py: Python<'_>,
    model: &PyBmaModel,
    options: &PyBmaImportOptions,
) -> PyResult<PyConversion> {
    let source = model.inner.clone();
    let import_options = options.inner;
    let conversion = py
        .detach(move || biodivine_lib_io_logical::bma::to_logical_with(&source, &import_options))
        .map_err(|error| crate::errors::conversion_error_to_pyerr(py, &error))?;
    let report = conversion.report().clone();
    let value = PyLogicalModel::from_inner(conversion.into_value())
        .into_pyobject(py)?
        .into_any()
        .into();
    Ok(PyConversion::new(value, &report))
}

/// Converts the common model to a BMA model.
///
/// The mirror of `biodivine_lib_io_logical::bma::from_logical`. The GIL is released around the
/// conversion.
#[pyfunction]
fn bma_from_logical(
    py: Python<'_>,
    model: &PyLogicalModel,
    options: &PyConversionOptions,
) -> PyResult<PyConversion> {
    let source = model.inner().clone();
    let conversion_options = options.inner().clone();
    let conversion = py
        .detach(move || biodivine_lib_io_logical::bma::from_logical(&source, &conversion_options))
        .map_err(|error| crate::errors::conversion_error_to_pyerr(py, &error))?;
    let report = conversion.report().clone();
    let value = PyBmaModel::from_inner(conversion.into_value())
        .into_pyobject(py)?
        .into_any()
        .into();
    Ok(PyConversion::new(value, &report))
}

/// Registers the BMA classes and functions on `module`.
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<PyBmaModel>()?;
    module.add_class::<PyBmaNetwork>()?;
    module.add_class::<PyBmaVariable>()?;
    module.add_class::<PyBmaRelationship>()?;
    module.add_class::<PyBmaImportOptions>()?;
    module.add_function(wrap_pyfunction!(bma_to_logical, module)?)?;
    module.add_function(wrap_pyfunction!(bma_to_logical_with, module)?)?;
    module.add_function(wrap_pyfunction!(bma_from_logical, module)?)?;
    Ok(())
}
