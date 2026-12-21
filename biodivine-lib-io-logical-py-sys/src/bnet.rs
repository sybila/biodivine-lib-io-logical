//! The `.bnet` truth-table format: [`PyBnetModel`] and [`PyBnetRule`], and the two converter
//! functions.

use biodivine_lib_io_bnet::{BnetModel, Rule};
use pyo3::prelude::*;
use pyo3::types::PyModule;

use crate::conversion::{PyConversion, PyConversionOptions};
use crate::diagnostics::PyParsed;
use crate::errors::{Result, format_error, parse_error_to_pyerr};
use crate::logical::PyLogicalModel;

/// Builds the `.bnet` variable name from a Python string.
fn name(value: &str) -> Result<biodivine_lib_io_bnet::VariableName> {
    biodivine_lib_io_bnet::VariableName::new(value).map_err(format_error)
}

/// The `.bnet` model: a `targets, factors` header and one line per target.
///
/// The mirror of `biodivine_lib_io_bnet::BnetModel`. `str(model)` is the file format. Update
/// functions are passed as text, parsed with the `.bnet` dialect the crate publishes; probabilistic
/// models parse, and their rules carry a `probability`.
#[pyclass(
    module = "biodivine_sys.io_logical",
    from_py_object,
    name = "BnetModel"
)]
#[derive(Debug, Clone)]
pub struct PyBnetModel {
    inner: BnetModel,
}

impl PyBnetModel {
    /// Wraps a Rust model.
    pub(crate) fn from_inner(inner: BnetModel) -> Self {
        PyBnetModel { inner }
    }
}

#[pymethods]
impl PyBnetModel {
    /// An empty model.
    #[new]
    fn new() -> Self {
        PyBnetModel {
            inner: BnetModel::new(),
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
            .detach(move || BnetModel::parse(&input))
            .map_err(|error| parse_error_to_pyerr(py, &error))?;
        let warnings = parsed.warnings().to_vec();
        let value = PyBnetModel::from_inner(parsed.into_value())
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

    /// The rules, in source order. A probabilistic model has one rule per probability.
    #[getter]
    fn rules(&self) -> Vec<PyBnetRule> {
        self.inner
            .rules()
            .map(|rule| PyBnetRule::from_inner(rule.clone()))
            .collect()
    }

    /// The rules whose target is `target`, in source order.
    fn rules_for(&self, target: &str) -> Result<Vec<PyBnetRule>> {
        let target = name(target)?;
        Ok(self
            .inner
            .rules_for(&target)
            .map(|rule| PyBnetRule::from_inner(rule.clone()))
            .collect())
    }

    /// The first rule whose target is `target`, or `None`.
    fn find_rule(&self, target: &str) -> Result<Option<PyBnetRule>> {
        let target = name(target)?;
        Ok(self
            .inner
            .find_rule(&target)
            .map(|rule| PyBnetRule::from_inner(rule.clone())))
    }

    /// The comments, in source order.
    #[getter]
    fn comments(&self) -> Vec<String> {
        self.inner.comments().map(str::to_owned).collect()
    }

    /// Appends a rule. `function` is text in the `.bnet` dialect; `probability` is the
    /// probability of a probabilistic model, or `None`.
    fn add_rule(
        &mut self,
        py: Python<'_>,
        target: &str,
        function: &str,
        probability: Option<f64>,
    ) -> Result<()> {
        let function =
            biodivine_lib_io_core::parse_expression(&biodivine_lib_io_bnet::dialect(), function)
                .map(|parsed| parsed.into_value())
                .map_err(|error| parse_error_to_pyerr(py, &error))?;
        self.inner
            .add_rule(name(target)?, function, probability)
            .map_err(format_error)
    }

    /// Sets the rule of a variable: the first rule of the target is replaced in place.
    fn set_rule(
        &mut self,
        py: Python<'_>,
        target: &str,
        function: &str,
        probability: Option<f64>,
    ) -> Result<()> {
        let function =
            biodivine_lib_io_core::parse_expression(&biodivine_lib_io_bnet::dialect(), function)
                .map(|parsed| parsed.into_value())
                .map_err(|error| parse_error_to_pyerr(py, &error))?;
        self.inner
            .set_rule(name(target)?, function, probability)
            .map_err(format_error)
    }

    /// Appends a comment line.
    fn add_comment(&mut self, text: &str) -> Result<()> {
        self.inner.add_comment(text).map_err(format_error)
    }

    /// Removes and returns the rule at `index`.
    fn remove_rule(&mut self, index: usize) -> Result<PyBnetRule> {
        self.inner
            .remove_rule(index)
            .map(PyBnetRule::from_inner)
            .map_err(format_error)
    }

    /// Removes and returns the comment at `index`.
    fn remove_comment(&mut self, index: usize) -> Result<String> {
        self.inner.remove_comment(index).map_err(format_error)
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

/// One `.bnet` rule: the target, its update function and, for a probabilistic model, its
/// probability.
///
/// The mirror of `biodivine_lib_io_bnet::Rule`. Read-only: the format crate builds rules through
/// `BnetModel::add_rule` and `BnetModel::set_rule`, and so does this wrapper.
#[pyclass(
    module = "biodivine_sys.io_logical",
    frozen,
    from_py_object,
    name = "BnetRule"
)]
#[derive(Debug, Clone)]
pub struct PyBnetRule {
    inner: Rule,
}

impl PyBnetRule {
    /// Wraps a Rust rule.
    pub(crate) fn from_inner(inner: Rule) -> Self {
        PyBnetRule { inner }
    }
}

#[pymethods]
impl PyBnetRule {
    /// The variable the rule updates.
    #[getter]
    fn target(&self) -> &str {
        self.inner.target().as_str()
    }

    /// The update function, printed with the `.bnet` dialect.
    #[getter]
    fn function(&self) -> String {
        biodivine_lib_io_bnet::dialect().print_expression(self.inner.function())
    }

    /// The probability of a probabilistic model, or `None`.
    #[getter]
    fn probability(&self) -> Option<f64> {
        self.inner.probability()
    }
}

/// Converts a `.bnet` model to the common model.
///
/// The mirror of `biodivine_lib_io_logical::bnet::to_logical`. The GIL is released around the
/// conversion. A probabilistic model or a repeated target is a
/// [`ConversionError`](crate::PyConversionError) with a clear entry.
#[pyfunction]
fn bnet_to_logical(py: Python<'_>, model: &PyBnetModel) -> PyResult<PyConversion> {
    let source = model.inner.clone();
    let conversion = py
        .detach(move || biodivine_lib_io_logical::bnet::to_logical(&source))
        .map_err(|error| crate::errors::conversion_error_to_pyerr(py, &error))?;
    let report = conversion.report().clone();
    let value = PyLogicalModel::from_inner(conversion.into_value())
        .into_pyobject(py)?
        .into_any()
        .into();
    Ok(PyConversion::new(value, &report))
}

/// Converts the common model to a `.bnet` model.
///
/// The mirror of `biodivine_lib_io_logical::bnet::from_logical`. The GIL is released around the
/// conversion.
#[pyfunction]
fn bnet_from_logical(
    py: Python<'_>,
    model: &PyLogicalModel,
    options: &PyConversionOptions,
) -> PyResult<PyConversion> {
    let source = model.inner().clone();
    let options = options.inner().clone();
    let conversion = py
        .detach(move || biodivine_lib_io_logical::bnet::from_logical(&source, &options))
        .map_err(|error| crate::errors::conversion_error_to_pyerr(py, &error))?;
    let report = conversion.report().clone();
    let value = PyBnetModel::from_inner(conversion.into_value())
        .into_pyobject(py)?
        .into_any()
        .into();
    Ok(PyConversion::new(value, &report))
}

/// Registers the `.bnet` classes and functions on `module`.
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<PyBnetModel>()?;
    module.add_class::<PyBnetRule>()?;
    module.add_function(wrap_pyfunction!(bnet_to_logical, module)?)?;
    module.add_function(wrap_pyfunction!(bnet_from_logical, module)?)?;
    Ok(())
}
