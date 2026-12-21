//! The MaBoSS format: [`PyMaBoSSModel`] (a `.bnd` network plus its `.cfg` files), [`PyBndModel`],
//! [`PyRunConfigModel`] and the two converter functions.
//!
//! The rates define the dynamics, not the `logic` attribute; the converter derives the Boolean
//! function of a node from its rates (the crate's `derive` module, used by the converter), and
//! this layer exposes the conversion, not the derivation on its own.

use biodivine_lib_io_maboss::{Attribute, BndModel, ConfigPart, MaBoSSModel, RunConfigModel};
use pyo3::prelude::*;
use pyo3::types::PyModule;

use crate::conversion::{PyConversion, PyConversionOptions};
use crate::diagnostics::PyParsed;
use crate::errors::parse_error_to_pyerr;
use crate::logical::PyLogicalModel;

/// The MaBoSS model: one `.bnd` network and an optional list of `.cfg` files.
///
/// The mirror of `biodivine_lib_io_maboss::MaBoSSModel`. `write_parts` gives the
/// `(file name, text)` pairs of the model; population models are recognized and refused by the
/// reader with their own diagnostic.
#[pyclass(
    module = "biodivine_sys.io_logical",
    from_py_object,
    name = "MaBoSSModel"
)]
#[derive(Debug, Clone)]
pub struct PyMaBoSSModel {
    inner: MaBoSSModel,
}

impl PyMaBoSSModel {
    /// Wraps a Rust model.
    pub(crate) fn from_inner(inner: MaBoSSModel) -> Self {
        PyMaBoSSModel { inner }
    }
}

#[pymethods]
impl PyMaBoSSModel {
    /// An empty model.
    #[new]
    fn new() -> Self {
        PyMaBoSSModel {
            inner: MaBoSSModel::new(),
        }
    }

    /// Reads a model from `(file name, text)` pairs: one `.bnd` and any number of `.cfg` files.
    ///
    /// Raises:
    ///     ParseError: if a part does not parse, or if the model is a population model; the
    ///         exception carries every diagnostic with its `code`, `message`, `line` and
    ///         `column`.
    #[staticmethod]
    fn read_parts(py: Python<'_>, parts: Vec<(String, String)>) -> PyResult<PyParsed> {
        let parsed = py
            .detach(move || MaBoSSModel::read_parts(parts))
            .map_err(|error| parse_error_to_pyerr(py, &error))?;
        let warnings = parsed.warnings().to_vec();
        let value = PyMaBoSSModel::from_inner(parsed.into_value())
            .into_pyobject(py)?
            .into_any()
            .into();
        Ok(PyParsed::new(py, value, &warnings))
    }

    /// Writes the model as `(file name, text)` pairs.
    fn write_parts(&self, py: Python<'_>) -> Vec<(String, String)> {
        let model = self.inner.clone();
        py.detach(move || model.write_parts())
    }

    /// Two models are equal when the Rust models they hold are equal, which for these formats is
    /// equality of everything the file formats record.
    fn __eq__(&self, other: &Bound<'_, PyAny>) -> bool {
        other
            .extract::<Self>()
            .is_ok_and(|other| self.inner == other.inner)
    }

    /// The network name, as the `.bnd` file declares it.
    #[getter]
    fn network_name(&self) -> &str {
        self.inner.network_name()
    }

    /// The network of the model.
    #[getter]
    fn network(&self) -> PyBndModel {
        PyBndModel {
            inner: self.inner.network().clone(),
        }
    }

    /// Replaces the network of the model.
    fn set_network(&mut self, network: &PyBndModel) {
        self.inner.set_network(network.inner.clone());
    }

    /// The names of the `.cfg` parts, in order.
    #[getter]
    fn configs(&self) -> Vec<String> {
        self.inner
            .configs()
            .iter()
            .map(|part| part.name().to_owned())
            .collect()
    }

    /// The `.cfg` parts: `(name, configuration)` pairs, in order.
    fn config_parts(&self) -> Vec<PyConfigPart> {
        self.inner
            .configs()
            .iter()
            .map(|part| PyConfigPart {
                name: part.name().to_owned(),
                config: PyRunConfigModel {
                    inner: part.config().clone(),
                },
            })
            .collect()
    }

    /// Appends a `.cfg` part.
    fn add_config(&mut self, part: &PyConfigPart) {
        self.inner.add_config(ConfigPart::new(
            part.name.clone(),
            part.config.inner.clone(),
        ));
    }
}

/// One `.cfg` file of a MaBoSS model: its name and its parsed configuration.
#[pyclass(
    module = "biodivine_sys.io_logical",
    from_py_object,
    name = "ConfigPart"
)]
#[derive(Debug, Clone)]
pub struct PyConfigPart {
    name: String,
    config: PyRunConfigModel,
}

#[pymethods]
impl PyConfigPart {
    /// The name of the part.
    #[getter]
    fn name(&self) -> &str {
        &self.name
    }

    /// The parsed configuration.
    #[getter]
    fn config(&self) -> PyRunConfigModel {
        self.config.clone()
    }
}

/// The `.bnd` network of a MaBoSS model.
///
/// The mirror of `biodivine_lib_io_maboss::BndModel`, flattened to its nodes and their
/// attributes: `str(model)` is the `.bnd` text. The elements the network holds beyond node
/// declarations stay in the text.
#[pyclass(module = "biodivine_sys.io_logical", from_py_object, name = "BndModel")]
#[derive(Debug, Clone)]
pub struct PyBndModel {
    inner: BndModel,
}

#[pymethods]
impl PyBndModel {
    /// An empty network.
    #[new]
    fn new() -> Self {
        PyBndModel {
            inner: BndModel::new(),
        }
    }

    /// Parses a network from its text.
    ///
    /// Raises:
    ///     ParseError: if the text does not parse; the exception carries every diagnostic with
    ///         its `code`, `message`, `line` and `column`.
    #[staticmethod]
    fn parse(py: Python<'_>, input: String) -> PyResult<PyParsed> {
        let parsed = py
            .detach(move || BndModel::parse(&input))
            .map_err(|error| parse_error_to_pyerr(py, &error))?;
        let warnings = parsed.warnings().to_vec();
        let value = PyBndModel::from_inner(parsed.into_value())
            .into_pyobject(py)?
            .into_any()
            .into();
        Ok(PyParsed::new(py, value, &warnings))
    }

    /// The declared nodes, in source order.
    #[getter]
    fn nodes(&self) -> Vec<PyBndNode> {
        self.inner
            .nodes()
            .map(|node| PyBndNode {
                name: node.name().to_owned(),
                attributes: node
                    .attributes()
                    .map(|attribute| (attribute.name().to_owned(), attribute_value_text(attribute)))
                    .collect(),
            })
            .collect()
    }

    /// The node named `name`, or `None`.
    fn find_node(&self, name: &str) -> Option<PyBndNode> {
        self.inner.find_node(name).map(|node| PyBndNode {
            name: node.name().to_owned(),
            attributes: node
                .attributes()
                .map(|attribute| (attribute.name().to_owned(), attribute_value_text(attribute)))
                .collect(),
        })
    }

    /// The `.bnd` text.
    fn __str__(&self, py: Python<'_>) -> String {
        let model = self.inner.clone();
        py.detach(move || model.to_string())
    }

    /// Two models are equal when the Rust models they hold are equal, which for these formats is
    /// equality of everything the file formats record.
    fn __eq__(&self, other: &Bound<'_, PyAny>) -> bool {
        other
            .extract::<Self>()
            .is_ok_and(|other| self.inner == other.inner)
    }
}

impl PyBndModel {
    /// Wraps a Rust network.
    pub(crate) fn from_inner(inner: BndModel) -> Self {
        PyBndModel { inner }
    }
}

/// One declared node of a `.bnd` network: its name and its attributes as `(name, value)` pairs.
/// An expression value is printed with the MaBoSS dialect; a text value is the text.
#[pyclass(
    module = "biodivine_sys.io_logical",
    frozen,
    from_py_object,
    name = "BndNode"
)]
#[derive(Debug, Clone)]
pub struct PyBndNode {
    name: String,
    attributes: Vec<(String, String)>,
}

#[pymethods]
impl PyBndNode {
    /// The name of the node.
    #[getter]
    fn name(&self) -> &str {
        &self.name
    }

    /// The attributes of the node, in source order.
    #[getter]
    fn attributes(&self) -> Vec<(String, String)> {
        self.attributes.clone()
    }
}

/// Renders an attribute value: the expression printed with the dialect, or the text.
fn attribute_value_text(attribute: &Attribute) -> String {
    match attribute.value().as_expression() {
        Some(expression) => biodivine_lib_io_maboss::dialect().print_expression(expression),
        None => attribute
            .value()
            .as_text()
            .map(str::to_owned)
            .unwrap_or_default(),
    }
}

/// The `.cfg` configuration of a MaBoSS model.
///
/// The mirror of `biodivine_lib_io_maboss::RunConfigModel`, flattened to its parameter
/// assignments, run settings and node attributes as `(name, expression text)` pairs. `str(model)`
/// is the `.cfg` text, which holds everything (schedules, initial-state groups included).
#[pyclass(
    module = "biodivine_sys.io_logical",
    from_py_object,
    name = "RunConfigModel"
)]
#[derive(Debug, Clone)]
pub struct PyRunConfigModel {
    inner: RunConfigModel,
}

#[pymethods]
impl PyRunConfigModel {
    /// An empty configuration.
    #[new]
    fn new() -> Self {
        PyRunConfigModel {
            inner: RunConfigModel::new(),
        }
    }

    /// Parses a configuration from its text.
    ///
    /// Raises:
    ///     ParseError: if the text does not parse; the exception carries every diagnostic with
    ///         its `code`, `message`, `line` and `column`.
    #[staticmethod]
    fn parse(py: Python<'_>, input: String) -> PyResult<PyParsed> {
        let parsed = py
            .detach(move || RunConfigModel::parse(&input))
            .map_err(|error| parse_error_to_pyerr(py, &error))?;
        let warnings = parsed.warnings().to_vec();
        let value = PyRunConfigModel::from_inner(parsed.into_value())
            .into_pyobject(py)?
            .into_any()
            .into();
        Ok(PyParsed::new(py, value, &warnings))
    }

    /// The parameter assignments, as `(name, expression)` pairs in source order.
    #[getter]
    fn parameters(&self) -> Vec<(String, String)> {
        self.inner
            .parameters()
            .map(|parameter| {
                (
                    parameter.name().to_owned(),
                    biodivine_lib_io_maboss::dialect().print_expression(parameter.expression()),
                )
            })
            .collect()
    }

    /// The run settings, as `(key, expression)` pairs in source order.
    #[getter]
    fn run_settings(&self) -> Vec<(String, String)> {
        self.inner
            .run_settings()
            .map(|setting| {
                (
                    setting.key().to_owned(),
                    biodivine_lib_io_maboss::dialect().print_expression(setting.expression()),
                )
            })
            .collect()
    }

    /// The node attributes, as `(node, attribute, expression)` triples in source order.
    #[getter]
    fn node_attributes(&self) -> Vec<(String, String, String)> {
        self.inner
            .node_attributes()
            .map(|attribute| {
                (
                    attribute.node().to_owned(),
                    attribute.attribute().to_owned(),
                    biodivine_lib_io_maboss::dialect().print_expression(attribute.expression()),
                )
            })
            .collect()
    }

    /// The `.cfg` text.
    fn __str__(&self, py: Python<'_>) -> String {
        let model = self.inner.clone();
        py.detach(move || model.to_string())
    }

    /// Two models are equal when the Rust models they hold are equal, which for these formats is
    /// equality of everything the file formats record.
    fn __eq__(&self, other: &Bound<'_, PyAny>) -> bool {
        other
            .extract::<Self>()
            .is_ok_and(|other| self.inner == other.inner)
    }
}

impl PyRunConfigModel {
    /// Wraps a Rust configuration.
    pub(crate) fn from_inner(inner: RunConfigModel) -> Self {
        PyRunConfigModel { inner }
    }
}

/// Converts a MaBoSS model to the common model.
///
/// The mirror of `biodivine_lib_io_logical::maboss::to_logical`: the Boolean function of a node
/// is derived from its rates, and the loss of the rates and a `logic` attribute that disagrees
/// are reported. The GIL is released around the conversion.
#[pyfunction]
fn maboss_to_logical(py: Python<'_>, model: &PyMaBoSSModel) -> PyResult<PyConversion> {
    let source = model.inner.clone();
    let conversion = py
        .detach(move || biodivine_lib_io_logical::maboss::to_logical(&source))
        .map_err(|error| crate::errors::conversion_error_to_pyerr(py, &error))?;
    let report = conversion.report().clone();
    let value = PyLogicalModel::from_inner(conversion.into_value())
        .into_pyobject(py)?
        .into_any()
        .into();
    Ok(PyConversion::new(value, &report))
}

/// Converts the common model to a MaBoSS model.
///
/// The mirror of `biodivine_lib_io_logical::maboss::from_logical`: the rates are written from the
/// update functions (`rate_up = @logic ? $u_x : 0`, `rate_down = @logic ? 0 : $d_x`, all
/// parameters 1 in the `.cfg`). The GIL is released around the conversion.
#[pyfunction]
fn maboss_from_logical(
    py: Python<'_>,
    model: &PyLogicalModel,
    options: &PyConversionOptions,
) -> PyResult<PyConversion> {
    let source = model.inner().clone();
    let options = options.inner().clone();
    let conversion = py
        .detach(move || biodivine_lib_io_logical::maboss::from_logical(&source, &options))
        .map_err(|error| crate::errors::conversion_error_to_pyerr(py, &error))?;
    let report = conversion.report().clone();
    let value = PyMaBoSSModel::from_inner(conversion.into_value())
        .into_pyobject(py)?
        .into_any()
        .into();
    Ok(PyConversion::new(value, &report))
}

/// Registers the MaBoSS classes and functions on `module`.
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<PyMaBoSSModel>()?;
    module.add_class::<PyConfigPart>()?;
    module.add_class::<PyBndModel>()?;
    module.add_class::<PyBndNode>()?;
    module.add_class::<PyRunConfigModel>()?;
    module.add_function(wrap_pyfunction!(maboss_to_logical, module)?)?;
    module.add_function(wrap_pyfunction!(maboss_from_logical, module)?)?;
    Ok(())
}
