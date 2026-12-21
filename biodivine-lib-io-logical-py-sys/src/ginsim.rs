//! The GINsim format: [`PyGinsimModel`] and the classes of its graph, and the two converter
//! functions.
//!
//! A GINsim model is an archive: the `.zginml` document plus the files stored beside it. The
//! model class reads and writes every entry of the archive and keeps the entries it does not
//! model, so a read/write cycle does not lose them. The graph internals beyond the nodes, edges,
//! layout and initial states are reachable through the archive entries and the ignored-element
//! accessors; the deep editing API of the crate (building variables and edges by hand) is the
//! Python package's business, as the module documentation of this crate explains.

use biodivine_lib_io_ginsim::{GinsimModel, InitialConditions, ReadOptions};
use pyo3::prelude::*;
use pyo3::types::PyModule;

use crate::conversion::{PyConversion, PyConversionOptions};
use crate::diagnostics::PyParsed;
use crate::errors::{Result, format_error, parse_error_to_pyerr};
use crate::format::path_string;
use crate::logical::PyLogicalModel;

/// Maps a reading error of the crate: a parse problem keeps its diagnostics, an I/O problem
/// becomes a [`FormatError`](crate::PyFormatError).
fn read_error_to_pyerr(py: Python<'_>, error: biodivine_lib_io_ginsim::ReadError) -> PyErr {
    use biodivine_lib_io_ginsim::ReadError;
    match error {
        ReadError::Parse(parse) => parse_error_to_pyerr(py, &parse),
        other => format_error(other),
    }
}

/// The resource limits an archive reading applies.
///
/// The mirror of `biodivine_lib_io_ginsim::ReadOptions`, without the DTD resolver (a Rust trait
/// object the Python layer cannot build; the bundled DTDs cover every document type the format
/// publishes, and the document type never causes a network request).
#[pyclass(
    module = "biodivine_sys.io_logical",
    from_py_object,
    name = "GinsimReadOptions"
)]
#[derive(Debug, Clone, Default)]
pub struct PyGinsimReadOptions {
    inner: ReadOptions,
}

#[pymethods]
impl PyGinsimReadOptions {
    /// The default limits.
    #[new]
    fn new() -> Self {
        Self::default()
    }

    /// The four default limits as a dictionary. The crate exposes the limits as constants, not
    /// as getters on the options, so this is how a caller reads them.
    #[staticmethod]
    fn defaults(py: Python<'_>) -> PyResult<Bound<'_, pyo3::types::PyDict>> {
        let dict = pyo3::types::PyDict::new(py);
        dict.set_item("max_entries", biodivine_lib_io_ginsim::DEFAULT_MAX_ENTRIES)?;
        dict.set_item(
            "max_entry_bytes",
            biodivine_lib_io_ginsim::DEFAULT_MAX_ENTRY_BYTES,
        )?;
        dict.set_item(
            "max_total_bytes",
            biodivine_lib_io_ginsim::DEFAULT_MAX_TOTAL_BYTES,
        )?;
        dict.set_item(
            "max_document_depth",
            biodivine_lib_io_ginsim::DEFAULT_MAX_DOCUMENT_DEPTH,
        )?;
        Ok(dict)
    }

    /// The options with the entry-count limit set.
    fn with_max_entries(&self, limit: usize) -> Self {
        PyGinsimReadOptions {
            inner: self.inner.clone().with_max_entries(limit),
        }
    }

    /// The options with the entry-size limit set.
    fn with_max_entry_bytes(&self, limit: u64) -> Self {
        PyGinsimReadOptions {
            inner: self.inner.clone().with_max_entry_bytes(limit),
        }
    }

    /// The options with the total-size limit set.
    fn with_max_total_bytes(&self, limit: u64) -> Self {
        PyGinsimReadOptions {
            inner: self.inner.clone().with_max_total_bytes(limit),
        }
    }

    /// The options with the document-depth limit set.
    fn with_max_document_depth(&self, limit: usize) -> Self {
        PyGinsimReadOptions {
            inner: self.inner.clone().with_max_document_depth(limit),
        }
    }
}

impl PyGinsimReadOptions {
    /// The Rust options behind the wrapper.
    pub(crate) fn inner(&self) -> &ReadOptions {
        &self.inner
    }
}

/// One node of a GINsim graph.
///
/// The mirror of `biodivine_lib_io_ginsim::Variable`, flattened to its scalar facts: `id`,
/// `name`, `max_level`, `base_value` and `is_input`. The rules, parameters, layout and ignored
/// content of a node stay in the document, which the archive entries and the writing side expose.
#[pyclass(
    module = "biodivine_sys.io_logical",
    frozen,
    from_py_object,
    name = "GinsimVariable"
)]
#[derive(Debug, Clone)]
pub struct PyGinsimVariable {
    inner: biodivine_lib_io_ginsim::Variable,
}

impl From<&biodivine_lib_io_ginsim::Variable> for PyGinsimVariable {
    fn from(value: &biodivine_lib_io_ginsim::Variable) -> Self {
        PyGinsimVariable {
            inner: value.clone(),
        }
    }
}

#[pymethods]
impl PyGinsimVariable {
    /// The identifier of the node.
    #[getter]
    fn id(&self) -> &str {
        self.inner.id()
    }

    /// The display name, or `None`.
    #[getter]
    fn name(&self) -> Option<&str> {
        self.inner.name()
    }

    /// The highest level the node takes.
    #[getter]
    fn max_level(&self) -> u32 {
        self.inner.max_level()
    }

    /// The base value, or `None`.
    #[getter]
    fn base_value(&self) -> Option<u32> {
        self.inner.base_value()
    }

    /// Whether the node is an input.
    #[getter]
    fn is_input(&self) -> bool {
        self.inner.is_input()
    }
}

/// One edge of a GINsim graph.
///
/// The mirror of `biodivine_lib_io_ginsim::Edge`, flattened to its scalar facts: `id`, `source`,
/// `target`, `min_value`, `max_value`, `sign` and the `effects` list.
#[pyclass(
    module = "biodivine_sys.io_logical",
    frozen,
    from_py_object,
    name = "GinsimEdge"
)]
#[derive(Debug, Clone)]
pub struct PyGinsimEdge {
    inner: biodivine_lib_io_ginsim::Edge,
}

impl From<&biodivine_lib_io_ginsim::Edge> for PyGinsimEdge {
    fn from(value: &biodivine_lib_io_ginsim::Edge) -> Self {
        PyGinsimEdge {
            inner: value.clone(),
        }
    }
}

#[pymethods]
impl PyGinsimEdge {
    /// The identifier of the edge, or `None`.
    #[getter]
    fn id(&self) -> Option<&str> {
        self.inner.id()
    }

    /// The node the edge starts at.
    #[getter]
    fn source(&self) -> &str {
        self.inner.source()
    }

    /// The node the edge ends at.
    #[getter]
    fn target(&self) -> &str {
        self.inner.target()
    }

    /// The lowest level the edge is active at, or `None`.
    #[getter]
    fn min_value(&self) -> Option<u32> {
        self.inner.min_value()
    }

    /// The highest level the edge is active at, or `None`.
    #[getter]
    fn max_value(&self) -> Option<u32> {
        self.inner.max_value()
    }

    /// The sign of the edge, as the format spells it (`"positive"`, `"negative"`, `"dual"`,
    /// `"unknown"`), or `None`.
    #[getter]
    fn sign(&self) -> Option<&'static str> {
        self.inner.sign().map(|sign| sign.as_str())
    }

    /// The `level:sign` pairs of the edge's `effects` attribute, as `(level, sign)` tuples.
    #[getter]
    fn effects(&self) -> Vec<(u32, &'static str)> {
        self.inner
            .effects()
            .iter()
            .map(|effect| (effect.level(), effect.sign().as_str()))
            .collect()
    }
}

/// The graph of a GINsim model.
///
/// The mirror of `biodivine_lib_io_ginsim::GinmlGraph`, flattened to its identity, its nodes,
/// its edges and its node order. The styles, annotations and ignored content stay in the
/// document.
#[pyclass(
    module = "biodivine_sys.io_logical",
    frozen,
    from_py_object,
    name = "GinsimGraph"
)]
#[derive(Debug, Clone)]
pub struct PyGinsimGraph {
    inner: biodivine_lib_io_ginsim::GinmlGraph,
}

impl From<&biodivine_lib_io_ginsim::GinmlGraph> for PyGinsimGraph {
    fn from(value: &biodivine_lib_io_ginsim::GinmlGraph) -> Self {
        PyGinsimGraph {
            inner: value.clone(),
        }
    }
}

#[pymethods]
impl PyGinsimGraph {
    /// The identifier of the graph.
    #[getter]
    fn id(&self) -> &str {
        self.inner.id()
    }

    /// The class of the graph, or `None`.
    #[getter]
    fn class(&self) -> Option<&str> {
        self.inner.class()
    }

    /// The identifiers of the nodes, in the order the document lists them.
    #[getter]
    fn node_order(&self) -> Vec<String> {
        self.inner.node_order().to_vec()
    }

    /// The nodes, in the order the document lists them.
    #[getter]
    fn variables(&self) -> Vec<PyGinsimVariable> {
        self.inner
            .variables()
            .iter()
            .map(PyGinsimVariable::from)
            .collect()
    }

    /// The node with the identifier `id`, or `None`.
    fn find_variable(&self, id: &str) -> Option<PyGinsimVariable> {
        self.inner.find_variable(id).map(PyGinsimVariable::from)
    }

    /// The edges, in the order the document lists them.
    #[getter]
    fn edges(&self) -> Vec<PyGinsimEdge> {
        self.inner.edges().iter().map(PyGinsimEdge::from).collect()
    }
}

/// The initial conditions of a GINsim model: the states and the inputs.
///
/// The mirror of `biodivine_lib_io_ginsim::InitialConditions`. Each condition is a
/// `(name, value)` pair plus its `(variable, level)` assignments; `malformed_tokens` are the
/// tokens the value parser could not read, kept as written.
#[pyclass(
    module = "biodivine_sys.io_logical",
    frozen,
    from_py_object,
    name = "GinsimInitialConditions"
)]
#[derive(Debug, Clone)]
pub struct PyGinsimInitialConditions {
    inner: InitialConditions,
}

impl From<&InitialConditions> for PyGinsimInitialConditions {
    fn from(value: &InitialConditions) -> Self {
        PyGinsimInitialConditions {
            inner: value.clone(),
        }
    }
}

#[pymethods]
impl PyGinsimInitialConditions {
    /// The initial state conditions, in order.
    #[getter]
    fn states(&self) -> Vec<PyGinsimInitialCondition> {
        self.inner
            .states()
            .iter()
            .map(PyGinsimInitialCondition::from)
            .collect()
    }

    /// The initial input conditions, in order.
    #[getter]
    fn inputs(&self) -> Vec<PyGinsimInitialCondition> {
        self.inner
            .inputs()
            .iter()
            .map(PyGinsimInitialCondition::from)
            .collect()
    }
}

/// One initial condition: the state or input it names, the value as written, its
/// `(variable, level)` assignments and the tokens the value parser could not read.
///
/// The mirror of `biodivine_lib_io_ginsim::InitialCondition`.
#[pyclass(
    module = "biodivine_sys.io_logical",
    frozen,
    from_py_object,
    name = "GinsimInitialCondition"
)]
#[derive(Debug, Clone)]
pub struct PyGinsimInitialCondition {
    name: Option<String>,
    value: String,
    assignments: Vec<(String, u32)>,
    malformed_tokens: Vec<String>,
}

impl From<&biodivine_lib_io_ginsim::InitialCondition> for PyGinsimInitialCondition {
    fn from(value: &biodivine_lib_io_ginsim::InitialCondition) -> Self {
        PyGinsimInitialCondition {
            name: value.name().map(str::to_owned),
            value: value.value().to_owned(),
            assignments: value
                .assignments()
                .iter()
                .map(|assignment| (assignment.variable().to_owned(), assignment.level()))
                .collect(),
            malformed_tokens: value
                .malformed_tokens()
                .iter()
                .map(|token| (*token).to_owned())
                .collect(),
        }
    }
}

#[pymethods]
impl PyGinsimInitialCondition {
    /// The name of the state or input, or `None`.
    #[getter]
    fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// The value as the document writes it.
    #[getter]
    fn value(&self) -> &str {
        &self.value
    }

    /// The `(variable, level)` assignments the value parses into.
    #[getter]
    fn assignments(&self) -> Vec<(String, u32)> {
        self.assignments.clone()
    }

    /// The tokens the value parser could not read, kept as written.
    #[getter]
    fn malformed_tokens(&self) -> Vec<String> {
        self.malformed_tokens.clone()
    }
}

/// The GINsim model: the archive of the `.zginml` document and the files stored beside it.
///
/// The mirror of `biodivine_lib_io_ginsim::GinsimModel`. Reading accepts the three document type
/// declarations the format publishes and never causes a network request; writing reproduces every
/// entry of the archive, including the ones the reading kept unmodelled.
#[pyclass(
    module = "biodivine_sys.io_logical",
    from_py_object,
    name = "GinsimModel"
)]
#[derive(Debug, Clone)]
pub struct PyGinsimModel {
    inner: GinsimModel,
}

impl PyGinsimModel {
    /// Wraps a Rust model.
    pub(crate) fn from_inner(inner: GinsimModel) -> Self {
        PyGinsimModel { inner }
    }
}

#[pymethods]
impl PyGinsimModel {
    /// An empty model.
    #[new]
    fn new() -> Self {
        PyGinsimModel {
            inner: GinsimModel::new(),
        }
    }

    /// Reads a model from the bytes of a `.zginml` archive.
    #[staticmethod]
    fn read_bytes(py: Python<'_>, bytes: Vec<u8>) -> PyResult<PyParsed> {
        read_bytes_inner(py, bytes, None)
    }

    /// Reads a model from the bytes of a `.zginml` archive, with the resource limits of
    /// `options`.
    #[staticmethod]
    fn read_bytes_with(
        py: Python<'_>,
        bytes: Vec<u8>,
        options: &PyGinsimReadOptions,
    ) -> PyResult<PyParsed> {
        read_bytes_inner(py, bytes, Some(options.inner().clone()))
    }

    /// Reads a model from the `.zginml` file at `path`. Touches the file system.
    #[staticmethod]
    fn read_path(py: Python<'_>, path: &Bound<'_, PyAny>) -> PyResult<PyParsed> {
        let path = path_string(path)?;
        read_path_inner(py, path, None)
    }

    /// Reads a model from the `.zginml` file at `path`, with the resource limits of `options`.
    /// Touches the file system.
    #[staticmethod]
    fn read_path_with(
        py: Python<'_>,
        path: &Bound<'_, PyAny>,
        options: &PyGinsimReadOptions,
    ) -> PyResult<PyParsed> {
        let path = path_string(path)?;
        read_path_inner(py, path, Some(options.inner().clone()))
    }

    /// Reads a model from `(entry name, entry bytes)` pairs, without touching the file system.
    #[staticmethod]
    fn read_parts(py: Python<'_>, parts: Vec<(String, Vec<u8>)>) -> PyResult<PyParsed> {
        read_parts_inner(py, parts, None)
    }

    /// Reads a model from `(entry name, entry bytes)` pairs, with the resource limits of
    /// `options`.
    #[staticmethod]
    fn read_parts_with(
        py: Python<'_>,
        parts: Vec<(String, Vec<u8>)>,
        options: &PyGinsimReadOptions,
    ) -> PyResult<PyParsed> {
        read_parts_inner(py, parts, Some(options.inner().clone()))
    }

    /// Writes the model as the bytes of a `.zginml` archive.
    fn write_bytes(&self, py: Python<'_>) -> Vec<u8> {
        let model = self.inner.clone();
        py.detach(move || model.write_bytes())
    }

    /// Writes the model as `(entry name, entry bytes)` pairs.
    fn write_parts(&self, py: Python<'_>) -> Vec<(String, Vec<u8>)> {
        let model = self.inner.clone();
        py.detach(move || model.write_parts())
    }

    /// Writes the model to the `.zginml` file at `path`. Touches the file system.
    fn write_path(&self, py: Python<'_>, path: &Bound<'_, PyAny>) -> Result<()> {
        let path = path_string(path)?;
        let model = self.inner.clone();
        py.detach(move || model.write_path(&path))
            .map_err(format_error)
    }

    /// Two models are equal when the Rust models they hold are equal, which for these formats is
    /// equality of everything the file formats record.
    fn __eq__(&self, other: &Bound<'_, PyAny>) -> bool {
        other
            .extract::<Self>()
            .is_ok_and(|other| self.inner == other.inner)
    }

    /// The names of the archive entries, in the order the archive holds them.
    #[getter]
    fn entries(&self) -> Vec<String> {
        self.inner
            .entries()
            .iter()
            .map(|e| e.name().to_owned())
            .collect()
    }

    /// The graph of the model.
    #[getter]
    fn graph(&self) -> PyGinsimGraph {
        PyGinsimGraph::from(self.inner.graph())
    }

    /// The initial conditions, or `None` when the document holds none.
    #[getter]
    fn initial_conditions(&self) -> Option<PyGinsimInitialConditions> {
        self.inner
            .initial_conditions()
            .map(PyGinsimInitialConditions::from)
    }

    /// The document type declaration of the `.zginml` document: its root name and system id.
    fn document_type(&self) -> (String, Option<String>) {
        let document = self.inner.document_type();
        (
            document.root_name().to_owned(),
            document.system_id().map(str::to_owned),
        )
    }

    /// The name of the model document entry.
    #[getter]
    fn model_document(&self) -> &str {
        self.inner.model_document()
    }
}

/// Converts a GINsim model to the common model.
///
/// The mirror of `biodivine_lib_io_logical::ginsim::to_logical`. The GIL is released around the
/// conversion.
#[pyfunction]
fn ginsim_to_logical(py: Python<'_>, model: &PyGinsimModel) -> PyResult<PyConversion> {
    let source = model.inner.clone();
    let conversion = py
        .detach(move || biodivine_lib_io_logical::ginsim::to_logical(&source))
        .map_err(|error| crate::errors::conversion_error_to_pyerr(py, &error))?;
    let report = conversion.report().clone();
    let value = PyLogicalModel::from_inner(conversion.into_value())
        .into_pyobject(py)?
        .into_any()
        .into();
    Ok(PyConversion::new(value, &report))
}

/// Converts the common model to a GINsim model.
///
/// The mirror of `biodivine_lib_io_logical::ginsim::from_logical`. The GIL is released around the
/// conversion.
#[pyfunction]
fn ginsim_from_logical(
    py: Python<'_>,
    model: &PyLogicalModel,
    options: &PyConversionOptions,
) -> PyResult<PyConversion> {
    let source = model.inner().clone();
    let options = options.inner().clone();
    let conversion = py
        .detach(move || biodivine_lib_io_logical::ginsim::from_logical(&source, &options))
        .map_err(|error| crate::errors::conversion_error_to_pyerr(py, &error))?;
    let report = conversion.report().clone();
    let value = PyGinsimModel::from_inner(conversion.into_value())
        .into_pyobject(py)?
        .into_any()
        .into();
    Ok(PyConversion::new(value, &report))
}

fn read_bytes_inner(
    py: Python<'_>,
    bytes: Vec<u8>,
    options: Option<ReadOptions>,
) -> PyResult<PyParsed> {
    let parsed = py
        .detach(move || match options {
            None => GinsimModel::read_bytes(&bytes),
            Some(options) => GinsimModel::read_bytes_with(&bytes, &options),
        })
        .map_err(|error| parse_error_to_pyerr(py, &error))?;
    let warnings = parsed.warnings().to_vec();
    let value = PyGinsimModel::from_inner(parsed.into_value())
        .into_pyobject(py)?
        .into_any()
        .into();
    Ok(PyParsed::new(py, value, &warnings))
}

fn read_path_inner(
    py: Python<'_>,
    path: String,
    options: Option<ReadOptions>,
) -> PyResult<PyParsed> {
    let parsed = py
        .detach(move || match options {
            None => GinsimModel::read_path(&path),
            Some(options) => GinsimModel::read_path_with(&path, &options),
        })
        .map_err(|error| read_error_to_pyerr(py, error))?;
    let warnings = parsed.warnings().to_vec();
    let value = PyGinsimModel::from_inner(parsed.into_value())
        .into_pyobject(py)?
        .into_any()
        .into();
    Ok(PyParsed::new(py, value, &warnings))
}

fn read_parts_inner(
    py: Python<'_>,
    parts: Vec<(String, Vec<u8>)>,
    options: Option<ReadOptions>,
) -> PyResult<PyParsed> {
    let parsed = py
        .detach(move || match options {
            None => GinsimModel::read_parts(parts),
            Some(options) => GinsimModel::read_parts_with(parts, &options),
        })
        .map_err(|error| parse_error_to_pyerr(py, &error))?;
    let warnings = parsed.warnings().to_vec();
    let value = PyGinsimModel::from_inner(parsed.into_value())
        .into_pyobject(py)?
        .into_any()
        .into();
    Ok(PyParsed::new(py, value, &warnings))
}

/// Registers the GINsim classes and functions on `module`.
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<PyGinsimModel>()?;
    module.add_class::<PyGinsimReadOptions>()?;
    module.add_class::<PyGinsimGraph>()?;
    module.add_class::<PyGinsimVariable>()?;
    module.add_class::<PyGinsimEdge>()?;
    module.add_class::<PyGinsimInitialConditions>()?;
    module.add_class::<PyGinsimInitialCondition>()?;
    module.add_function(wrap_pyfunction!(ginsim_to_logical, module)?)?;
    module.add_function(wrap_pyfunction!(ginsim_from_logical, module)?)?;
    Ok(())
}
