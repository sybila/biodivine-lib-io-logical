//! Conversions: the report and its entries, the conversion result, the options and their three
//! closed enums, and the name rewriting.

use biodivine_lib_io_logical::ReportEntry;
use pyo3::Py;
use pyo3::prelude::*;
use pyo3::types::PyAny;

/// One entry of a conversion report: something the conversion dropped, rewrote or could not
/// express.
///
/// The mirror of `biodivine_lib_io_logical::ReportEntry`: `code` is the stable kebab-case code,
/// `variable` is the affected variable (a `str`, or `None`), and `message` says what happened.
/// Read-only; entries are built by the converters.
#[pyclass(
    module = "biodivine_sys.io_logical",
    frozen,
    from_py_object,
    name = "ReportEntry"
)]
#[derive(Debug, Clone)]
pub struct PyReportEntry {
    code: String,
    variable: Option<String>,
    message: String,
}

impl From<&ReportEntry> for PyReportEntry {
    fn from(value: &ReportEntry) -> Self {
        PyReportEntry {
            code: value.code().to_owned(),
            variable: value.variable().map(|name| name.as_str().to_owned()),
            message: value.message().to_owned(),
        }
    }
}

#[pymethods]
impl PyReportEntry {
    /// The stable kebab-case code of the entry.
    #[getter]
    fn code(&self) -> &str {
        &self.code
    }

    /// The variable the entry is about, or `None`.
    #[getter]
    fn variable(&self) -> Option<&str> {
        self.variable.as_deref()
    }

    /// What happened, in one sentence.
    #[getter]
    fn message(&self) -> &str {
        &self.message
    }
}

impl std::fmt::Display for PyReportEntry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.variable {
            Some(variable) => write!(f, "[{}] {variable}: {}", self.code, self.message),
            None => write!(f, "[{}] {}", self.code, self.message),
        }
    }
}

/// Everything a conversion dropped, rewrote or could not express, in the order it was found.
///
/// The mirror of `biodivine_lib_io_logical::ConversionReport`.
#[pyclass(
    module = "biodivine_sys.io_logical",
    frozen,
    from_py_object,
    name = "ConversionReport"
)]
#[derive(Debug, Clone)]
pub struct PyConversionReport {
    entries: Vec<PyReportEntry>,
}

impl From<&biodivine_lib_io_logical::ConversionReport> for PyConversionReport {
    fn from(value: &biodivine_lib_io_logical::ConversionReport) -> Self {
        PyConversionReport {
            entries: value.entries().iter().map(PyReportEntry::from).collect(),
        }
    }
}

#[pymethods]
impl PyConversionReport {
    /// The entries, in the order they were found.
    #[getter]
    fn entries(&self) -> Vec<PyReportEntry> {
        self.entries.clone()
    }

    /// Whether nothing was dropped or rewritten.
    #[getter]
    fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The number of entries.
    fn __len__(&self) -> usize {
        self.entries.len()
    }
}

/// The result of a conversion: the converted value and the report.
///
/// The mirror of `biodivine_lib_io_logical::Conversion<T>`. `value` is the converted model in its
/// Python class; `report` is everything the conversion dropped or rewrote. A conversion that
/// failed raises [`ConversionError`](crate::PyConversionError) instead.
#[pyclass(module = "biodivine_sys.io_logical", frozen, name = "Conversion")]
#[derive(Debug)]
pub struct PyConversion {
    value: Py<PyAny>,
    report: PyConversionReport,
}

impl PyConversion {
    /// Wraps a converted value (already in its Python class) and its report.
    ///
    /// The Rust bridge: code in another crate that converts a model (the aggregate extension's
    /// conversions between the BMA wrapper and the common model) wraps its result through it.
    pub fn new(value: Py<PyAny>, report: &biodivine_lib_io_logical::ConversionReport) -> Self {
        PyConversion {
            value,
            report: PyConversionReport::from(report),
        }
    }
}

#[pymethods]
impl PyConversion {
    /// The converted model.
    #[getter]
    fn value(&self, py: Python<'_>) -> Py<PyAny> {
        self.value.clone_ref(py)
    }

    /// The report of everything the conversion dropped or rewrote.
    #[getter]
    fn report(&self) -> PyConversionReport {
        self.report.clone()
    }
}

/// What a conversion does with names the target format cannot express.
///
/// The mirror of `biodivine_lib_io_logical::Renaming`.
#[pyclass(
    module = "biodivine_sys.io_logical",
    eq,
    eq_int,
    frozen,
    from_py_object,
    name = "Renaming"
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PyRenaming {
    /// Refuse: a conversion that meets a name the target cannot express fails. The default.
    #[default]
    Refuse,
    /// Rewrite every such name injectively, and record the mapping in the report.
    Allow,
}

impl From<PyRenaming> for biodivine_lib_io_logical::Renaming {
    fn from(value: PyRenaming) -> Self {
        match value {
            PyRenaming::Refuse => biodivine_lib_io_logical::Renaming::Refuse,
            PyRenaming::Allow => biodivine_lib_io_logical::Renaming::Allow,
        }
    }
}

impl From<biodivine_lib_io_logical::Renaming> for PyRenaming {
    fn from(value: biodivine_lib_io_logical::Renaming) -> Self {
        match value {
            biodivine_lib_io_logical::Renaming::Refuse => PyRenaming::Refuse,
            biodivine_lib_io_logical::Renaming::Allow => PyRenaming::Allow,
        }
    }
}

/// What a conversion does when expressing the model in the target would change its dynamics.
///
/// The mirror of `biodivine_lib_io_logical::Dynamics`.
#[pyclass(
    module = "biodivine_sys.io_logical",
    eq,
    eq_int,
    frozen,
    from_py_object,
    name = "Dynamics"
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PyDynamics {
    /// Refuse: a conversion that would change the dynamics fails. The default.
    #[default]
    Forbid,
    /// Perform the conversion anyway; the report records every change.
    Allow,
}

impl From<PyDynamics> for biodivine_lib_io_logical::Dynamics {
    fn from(value: PyDynamics) -> Self {
        match value {
            PyDynamics::Forbid => biodivine_lib_io_logical::Dynamics::Forbid,
            PyDynamics::Allow => biodivine_lib_io_logical::Dynamics::Allow,
        }
    }
}

impl From<biodivine_lib_io_logical::Dynamics> for PyDynamics {
    fn from(value: biodivine_lib_io_logical::Dynamics) -> Self {
        match value {
            biodivine_lib_io_logical::Dynamics::Forbid => PyDynamics::Forbid,
            biodivine_lib_io_logical::Dynamics::Allow => PyDynamics::Allow,
        }
    }
}

/// What a conversion does with the inputs of the model.
///
/// The mirror of `biodivine_lib_io_logical::InputHandling`.
#[pyclass(
    module = "biodivine_sys.io_logical",
    eq,
    eq_int,
    frozen,
    from_py_object,
    name = "InputHandling"
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PyInputHandling {
    /// Write every input with its identity update function. The default.
    #[default]
    Identity,
    /// Leave the update function out where the target format can represent an input without one.
    Omit,
}

impl From<PyInputHandling> for biodivine_lib_io_logical::InputHandling {
    fn from(value: PyInputHandling) -> Self {
        match value {
            PyInputHandling::Identity => biodivine_lib_io_logical::InputHandling::Identity,
            PyInputHandling::Omit => biodivine_lib_io_logical::InputHandling::Omit,
        }
    }
}

impl From<biodivine_lib_io_logical::InputHandling> for PyInputHandling {
    fn from(value: biodivine_lib_io_logical::InputHandling) -> Self {
        match value {
            biodivine_lib_io_logical::InputHandling::Identity => PyInputHandling::Identity,
            biodivine_lib_io_logical::InputHandling::Omit => PyInputHandling::Omit,
        }
    }
}

/// The options of a conversion.
///
/// The mirror of `biodivine_lib_io_logical::ConversionOptions`: the `with_*` methods return the
/// new options, and the getters read them back. The default is the strictest behaviour.
#[pyclass(
    module = "biodivine_sys.io_logical",
    from_py_object,
    name = "ConversionOptions"
)]
#[derive(Debug, Clone, Default)]
pub struct PyConversionOptions {
    inner: biodivine_lib_io_logical::ConversionOptions,
}

#[pymethods]
impl PyConversionOptions {
    /// The default options: refuse renaming, refuse dynamics changes, write inputs as identities.
    #[new]
    fn new() -> Self {
        Self::default()
    }

    /// The renaming policy.
    #[getter]
    fn renaming(&self) -> PyRenaming {
        self.inner.renaming().into()
    }

    /// The dynamics policy.
    #[getter]
    fn dynamics(&self) -> PyDynamics {
        self.inner.dynamics().into()
    }

    /// The input handling.
    #[getter]
    fn input_handling(&self) -> PyInputHandling {
        self.inner.input_handling().into()
    }

    /// The options with the renaming policy set.
    fn with_renaming(&self, renaming: PyRenaming) -> Self {
        PyConversionOptions {
            inner: self.inner.clone().with_renaming(renaming.into()),
        }
    }

    /// The options with the dynamics policy set.
    fn with_dynamics(&self, dynamics: PyDynamics) -> Self {
        PyConversionOptions {
            inner: self.inner.clone().with_dynamics(dynamics.into()),
        }
    }

    /// The options with the input handling set.
    fn with_input_handling(&self, input_handling: PyInputHandling) -> Self {
        PyConversionOptions {
            inner: self
                .inner
                .clone()
                .with_input_handling(input_handling.into()),
        }
    }
}

impl PyConversionOptions {
    /// The Rust options behind the wrapper. Public for the bridge of the aggregate extension
    /// (`biodivine-py-sys`), which converts BMA models through the converters of this crate
    /// with the options of the caller.
    pub fn inner(&self) -> &biodivine_lib_io_logical::ConversionOptions {
        &self.inner
    }
}

/// One name a conversion rewrote: the old name and the new one.
///
/// The mirror of `biodivine_lib_io_logical::NameChange`.
#[pyclass(
    module = "biodivine_sys.io_logical",
    frozen,
    from_py_object,
    name = "NameChange"
)]
#[derive(Debug, Clone)]
pub struct PyNameChange {
    source: String,
    target: String,
}

#[pymethods]
impl PyNameChange {
    /// The name the model had.
    #[getter]
    fn source(&self) -> &str {
        &self.source
    }

    /// The name the model got.
    #[getter]
    fn target(&self) -> &str {
        &self.target
    }
}

/// The result of rewriting the invalid names of a model: the rewritten model, the mapping and
/// the report entries.
///
/// The mirror of `biodivine_lib_io_logical::NameRewriting`.
#[pyclass(module = "biodivine_sys.io_logical", frozen, name = "NameRewriting")]
#[derive(Debug)]
pub struct PyNameRewriting {
    model: Py<PyAny>,
    mapping: Vec<PyNameChange>,
    report: PyConversionReport,
}

impl PyNameRewriting {
    /// Wraps a rewritten model (already in its Python class), the mapping and the report.
    pub(crate) fn new(
        model: Py<PyAny>,
        mapping: &[biodivine_lib_io_logical::NameChange],
        report: &biodivine_lib_io_logical::ConversionReport,
    ) -> Self {
        PyNameRewriting {
            model,
            mapping: mapping
                .iter()
                .map(|change| PyNameChange {
                    source: change.source().as_str().to_owned(),
                    target: change.target().as_str().to_owned(),
                })
                .collect(),
            report: PyConversionReport::from(report),
        }
    }
}

#[pymethods]
impl PyNameRewriting {
    /// The rewritten model.
    #[getter]
    fn model(&self, py: Python<'_>) -> Py<PyAny> {
        self.model.clone_ref(py)
    }

    /// The old-to-new mapping, in the order of the variables.
    #[getter]
    fn mapping(&self) -> Vec<PyNameChange> {
        self.mapping.clone()
    }

    /// The report of the rewriting.
    #[getter]
    fn report(&self) -> PyConversionReport {
        self.report.clone()
    }
}
