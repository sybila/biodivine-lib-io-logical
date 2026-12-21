//! The `.aeon` format: [`PyAeonModel`] and its value classes, and the two converter functions.

use biodivine_lib_io_aeon::{AeonModel, Annotation, Regulation, Sign, UpdateFunction};
use pyo3::prelude::*;
use pyo3::types::PyModule;

use crate::conversion::{PyConversion, PyConversionOptions};
use crate::diagnostics::PyParsed;
use crate::errors::{Result, format_error, parse_error_to_pyerr};
use crate::logical::PyLogicalModel;

/// Builds the `.aeon` variable name from a Python string.
fn name(value: &str) -> Result<biodivine_lib_io_aeon::VariableName> {
    biodivine_lib_io_aeon::VariableName::new(value).map_err(format_error)
}

/// Parses an update function text with the `.aeon` dialect.
fn parse_function(py: Python<'_>, text: &str) -> Result<biodivine_lib_io_core::Expression> {
    biodivine_lib_io_core::parse_expression(&biodivine_lib_io_aeon::dialect(), text)
        .map(|parsed| parsed.into_value())
        .map_err(|error| parse_error_to_pyerr(py, &error))
}

/// The `.aeon` model: regulations, update functions with parameters, comments and `#!`
/// annotations.
///
/// The mirror of `biodivine_lib_io_aeon::AeonModel`. `str(model)` is the file format. Update
/// functions are passed as text, parsed with the `.aeon` dialect the crate publishes; a text that
/// does not parse raises [`ParseError`](crate::PyParseError) with its diagnostics.
#[pyclass(
    module = "biodivine_sys.io_logical",
    from_py_object,
    name = "AeonModel"
)]
#[derive(Debug, Clone)]
pub struct PyAeonModel {
    inner: AeonModel,
}

impl PyAeonModel {
    /// Wraps a Rust model.
    pub(crate) fn from_inner(inner: AeonModel) -> Self {
        PyAeonModel { inner }
    }
}

#[pymethods]
impl PyAeonModel {
    /// An empty model.
    #[new]
    fn new() -> Self {
        PyAeonModel {
            inner: AeonModel::new(),
        }
    }

    /// Parses a model from its text.
    ///
    /// Raises:
    ///     ParseError: if the text does not parse; the exception carries every diagnostic with
    ///         its `code`, `message`, `line` and `column`.
    #[staticmethod]
    fn parse(py: Python<'_>, input: String) -> PyResult<PyParsed> {
        let parsed = py
            .detach(move || AeonModel::parse(&input))
            .map_err(|error| parse_error_to_pyerr(py, &error))?;
        let warnings = parsed.warnings().to_vec();
        let value = PyAeonModel::from_inner(parsed.into_value())
            .into_pyobject(py)?
            .into_any()
            .into();
        Ok(PyParsed::new(py, value, &warnings))
    }

    /// The variable names, in source order.
    #[getter]
    fn variables(&self) -> Vec<String> {
        self.inner
            .variables()
            .map(|name| name.as_str().to_owned())
            .collect()
    }

    /// The regulations, in source order.
    #[getter]
    fn regulations(&self) -> Vec<PyAeonRegulation> {
        self.inner
            .regulations()
            .map(|regulation| PyAeonRegulation::from_inner(regulation.clone()))
            .collect()
    }

    /// The update functions, in source order.
    #[getter]
    fn update_functions(&self) -> Vec<PyAeonUpdateFunction> {
        self.inner
            .update_functions()
            .map(|function| PyAeonUpdateFunction::from_inner(function.clone()))
            .collect()
    }

    /// The update function of `target`, or `None`.
    fn find_update_function(&self, target: &str) -> Result<Option<PyAeonUpdateFunction>> {
        let target = name(target)?;
        Ok(self
            .inner
            .find_update_function(&target)
            .map(|function| PyAeonUpdateFunction::from_inner(function.clone())))
    }

    /// The comments, in source order.
    #[getter]
    fn comments(&self) -> Vec<String> {
        self.inner.comments().map(str::to_owned).collect()
    }

    /// The `#!` annotations, in source order.
    #[getter]
    fn annotations(&self) -> Vec<PyAeonAnnotation> {
        self.inner
            .annotations()
            .map(|annotation| PyAeonAnnotation::from_inner(annotation.clone()))
            .collect()
    }

    /// Appends a regulation. Fails when it duplicates or contradicts one already there.
    fn add_regulation(&mut self, regulation: &PyAeonRegulation) -> Result<()> {
        self.inner
            .add_regulation(regulation.inner.clone())
            .map_err(format_error)
    }

    /// Appends an update function.
    fn add_update_function(&mut self, function: &PyAeonUpdateFunction) -> Result<()> {
        self.inner
            .add_update_function(function.inner.clone())
            .map_err(format_error)
    }

    /// Sets the update function of its target, replacing the existing one in place.
    fn set_update_function(&mut self, function: &PyAeonUpdateFunction) -> Result<()> {
        self.inner
            .set_update_function(function.inner.clone())
            .map_err(format_error)
    }

    /// Appends a comment line.
    fn add_comment(&mut self, text: &str) -> Result<()> {
        self.inner.add_comment(text).map_err(format_error)
    }

    /// Appends a `#!` annotation.
    fn add_annotation(&mut self, annotation: &PyAeonAnnotation) {
        self.inner.add_annotation(annotation.inner.clone());
    }

    /// Removes and returns the regulation at `index`.
    fn remove_regulation(&mut self, index: usize) -> Result<PyAeonRegulation> {
        self.inner
            .remove_regulation(index)
            .map(PyAeonRegulation::from_inner)
            .map_err(format_error)
    }

    /// Removes and returns the update function at `index`.
    fn remove_update_function(&mut self, index: usize) -> Result<PyAeonUpdateFunction> {
        self.inner
            .remove_update_function(index)
            .map(PyAeonUpdateFunction::from_inner)
            .map_err(format_error)
    }

    /// Removes and returns the comment at `index`.
    fn remove_comment(&mut self, index: usize) -> Result<String> {
        self.inner.remove_comment(index).map_err(format_error)
    }

    /// Removes and returns the annotation at `index`.
    fn remove_annotation(&mut self, index: usize) -> Result<PyAeonAnnotation> {
        self.inner
            .remove_annotation(index)
            .map(PyAeonAnnotation::from_inner)
            .map_err(format_error)
    }

    /// The file format.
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

/// The sign of an `.aeon` regulation.
///
/// The mirror of `biodivine_lib_io_aeon::Sign`.
#[pyclass(
    module = "biodivine_sys.io_logical",
    eq,
    eq_int,
    frozen,
    from_py_object,
    name = "AeonSign"
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PyAeonSign {
    /// The source increases the target (`>`).
    Positive,
    /// The source decreases the target (`|`).
    Negative,
    /// The format does not say (`?`).
    Unknown,
}

impl From<Sign> for PyAeonSign {
    fn from(value: Sign) -> Self {
        match value {
            Sign::Positive => PyAeonSign::Positive,
            Sign::Negative => PyAeonSign::Negative,
            Sign::Unknown => PyAeonSign::Unknown,
        }
    }
}

impl From<PyAeonSign> for Sign {
    fn from(value: PyAeonSign) -> Self {
        match value {
            PyAeonSign::Positive => Sign::Positive,
            PyAeonSign::Negative => Sign::Negative,
            PyAeonSign::Unknown => Sign::Unknown,
        }
    }
}

/// One `.aeon` regulation: `source sign target`.
///
/// The mirror of `biodivine_lib_io_aeon::Regulation`.
#[pyclass(
    module = "biodivine_sys.io_logical",
    frozen,
    from_py_object,
    name = "AeonRegulation"
)]
#[derive(Debug, Clone)]
pub struct PyAeonRegulation {
    inner: Regulation,
}

impl PyAeonRegulation {
    /// Wraps a Rust regulation.
    pub(crate) fn from_inner(inner: Regulation) -> Self {
        PyAeonRegulation { inner }
    }
}

#[pymethods]
impl PyAeonRegulation {
    /// The regulation `source sign target`.
    #[new]
    fn new(source: &str, target: &str, sign: PyAeonSign) -> Result<Self> {
        Ok(PyAeonRegulation {
            inner: Regulation::new(name(source)?, name(target)?, sign.into()),
        })
    }

    /// The unobservable regulation `source sign target`.
    #[staticmethod]
    fn unobservable(source: &str, target: &str, sign: PyAeonSign) -> Result<Self> {
        Ok(PyAeonRegulation {
            inner: Regulation::unobservable(name(source)?, name(target)?, sign.into()),
        })
    }

    /// The variable the regulation starts at.
    #[getter]
    fn source(&self) -> &str {
        self.inner.source().as_str()
    }

    /// The variable the regulation ends at.
    #[getter]
    fn target(&self) -> &str {
        self.inner.target().as_str()
    }

    /// The sign of the regulation.
    #[getter]
    fn sign(&self) -> PyAeonSign {
        self.inner.sign().into()
    }

    /// Whether the regulation is observable.
    #[getter]
    fn observable(&self) -> bool {
        self.inner.observable()
    }

    /// The regulation line, as the format writes it.
    fn __str__(&self) -> String {
        self.inner.to_string()
    }
}

/// One `.aeon` update function: `target = function`.
///
/// The mirror of `biodivine_lib_io_aeon::UpdateFunction`. The function is passed and returned as
/// text, in the `.aeon` dialect.
#[pyclass(
    module = "biodivine_sys.io_logical",
    frozen,
    from_py_object,
    name = "AeonUpdateFunction"
)]
#[derive(Debug, Clone)]
pub struct PyAeonUpdateFunction {
    inner: UpdateFunction,
}

impl PyAeonUpdateFunction {
    /// Wraps a Rust update function.
    pub(crate) fn from_inner(inner: UpdateFunction) -> Self {
        PyAeonUpdateFunction { inner }
    }
}

#[pymethods]
impl PyAeonUpdateFunction {
    /// The update function of `target`, given as function text in the `.aeon` dialect.
    #[new]
    fn new(py: Python<'_>, target: &str, function: &str) -> Result<Self> {
        Ok(PyAeonUpdateFunction {
            inner: UpdateFunction::new(name(target)?, parse_function(py, function)?),
        })
    }

    /// The variable the function updates.
    #[getter]
    fn target(&self) -> &str {
        self.inner.target().as_str()
    }

    /// The function, printed with the `.aeon` dialect.
    #[getter]
    fn function(&self) -> String {
        biodivine_lib_io_aeon::dialect().print_expression(self.inner.function())
    }

    /// The whole line, as the format writes it.
    fn __str__(&self) -> String {
        self.inner.to_string()
    }
}

/// One `#!` annotation: a path of `key` segments and a value.
///
/// The mirror of `biodivine_lib_io_aeon::Annotation`.
#[pyclass(
    module = "biodivine_sys.io_logical",
    frozen,
    from_py_object,
    name = "AeonAnnotation"
)]
#[derive(Debug, Clone)]
pub struct PyAeonAnnotation {
    inner: Annotation,
}

impl PyAeonAnnotation {
    /// Wraps a Rust annotation.
    pub(crate) fn from_inner(inner: Annotation) -> Self {
        PyAeonAnnotation { inner }
    }
}

#[pymethods]
impl PyAeonAnnotation {
    /// The annotation with the path `path` and the value `value`.
    #[new]
    fn new(path: Vec<String>, value: &str) -> Result<Self> {
        Ok(PyAeonAnnotation {
            inner: Annotation::new(path, value).map_err(format_error)?,
        })
    }

    /// The path segments.
    #[getter]
    fn path(&self) -> Vec<String> {
        self.inner.path().to_vec()
    }

    /// The value.
    #[getter]
    fn value(&self) -> &str {
        self.inner.value()
    }

    /// The annotation line, as the format writes it.
    fn __str__(&self) -> String {
        self.inner.to_string()
    }
}

/// Converts an `.aeon` model to the common model.
///
/// The mirror of `biodivine_lib_io_logical::aeon::to_logical`. The GIL is released around the
/// conversion.
///
/// # Errors
///
/// Raises [`ConversionError`](crate::PyConversionError) with every entry that made the conversion
/// fail.
#[pyfunction]
fn aeon_to_logical(py: Python<'_>, model: &PyAeonModel) -> PyResult<PyConversion> {
    let source = model.inner.clone();
    let conversion = py
        .detach(move || biodivine_lib_io_logical::aeon::to_logical(&source))
        .map_err(|error| crate::errors::conversion_error_to_pyerr(py, &error))?;
    let report = conversion.report().clone();
    let value = PyLogicalModel::from_inner(conversion.into_value())
        .into_pyobject(py)?
        .into_any()
        .into();
    Ok(PyConversion::new(value, &report))
}

/// Converts the common model to an `.aeon` model.
///
/// The mirror of `biodivine_lib_io_logical::aeon::from_logical`. The GIL is released around the
/// conversion.
///
/// # Errors
///
/// Raises [`ConversionError`](crate::PyConversionError) with every entry that made the conversion
/// fail.
#[pyfunction]
fn aeon_from_logical(
    py: Python<'_>,
    model: &PyLogicalModel,
    options: &PyConversionOptions,
) -> PyResult<PyConversion> {
    let source = model.inner().clone();
    let options = options.inner().clone();
    let conversion = py
        .detach(move || biodivine_lib_io_logical::aeon::from_logical(&source, &options))
        .map_err(|error| crate::errors::conversion_error_to_pyerr(py, &error))?;
    let report = conversion.report().clone();
    let value = PyAeonModel::from_inner(conversion.into_value())
        .into_pyobject(py)?
        .into_any()
        .into();
    Ok(PyConversion::new(value, &report))
}

/// Registers the `.aeon` classes and functions on `module`.
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<PyAeonModel>()?;
    module.add_class::<PyAeonRegulation>()?;
    module.add_class::<PyAeonUpdateFunction>()?;
    module.add_class::<PyAeonAnnotation>()?;
    module.add_class::<PyAeonSign>()?;
    module.add_function(wrap_pyfunction!(aeon_to_logical, module)?)?;
    module.add_function(wrap_pyfunction!(aeon_from_logical, module)?)?;
    Ok(())
}
