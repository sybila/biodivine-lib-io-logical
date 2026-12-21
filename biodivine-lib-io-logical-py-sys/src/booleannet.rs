//! The BooleanNet format: [`PyBooleannetModel`], [`PyBooleannetRule`] and
//! [`PyInitialValue`], and the two converter functions.

use biodivine_lib_io_booleannet::{BooleannetModel, InitialValue, Rule};
use pyo3::prelude::*;
use pyo3::types::PyModule;

use crate::conversion::{PyConversion, PyConversionOptions};
use crate::diagnostics::PyParsed;
use crate::errors::{Result, format_error, parse_error_to_pyerr};
use crate::logical::PyLogicalModel;

/// Builds the BooleanNet variable name from a Python string.
fn name(value: &str) -> Result<biodivine_lib_io_booleannet::VariableName> {
    biodivine_lib_io_booleannet::VariableName::new(value).map_err(format_error)
}

/// Parses an update function text with the BooleanNet dialect.
fn parse_function(py: Python<'_>, text: &str) -> Result<biodivine_lib_io_core::Expression> {
    biodivine_lib_io_core::parse_expression(&biodivine_lib_io_booleannet::dialect(), text)
        .map(|parsed| parsed.into_value())
        .map_err(|error| parse_error_to_pyerr(py, &error))
}

/// The BooleanNet model: `name* = expression` rules with ranks and initial values.
///
/// The mirror of `biodivine_lib_io_booleannet::BooleannetModel`. `str(model)` is the file format.
/// Update functions are passed as text, parsed with the BooleanNet dialect the crate publishes.
#[pyclass(
    module = "biodivine_sys.io_logical",
    from_py_object,
    name = "BooleannetModel"
)]
#[derive(Debug, Clone)]
pub struct PyBooleannetModel {
    inner: BooleannetModel,
}

impl PyBooleannetModel {
    /// Wraps a Rust model.
    pub(crate) fn from_inner(inner: BooleannetModel) -> Self {
        PyBooleannetModel { inner }
    }
}

#[pymethods]
impl PyBooleannetModel {
    /// An empty model.
    #[new]
    fn new() -> Self {
        PyBooleannetModel {
            inner: BooleannetModel::new(),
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
            .detach(move || BooleannetModel::parse(&input))
            .map_err(|error| parse_error_to_pyerr(py, &error))?;
        let warnings = parsed.warnings().to_vec();
        let value = PyBooleannetModel::from_inner(parsed.into_value())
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

    /// The rules, in source order.
    #[getter]
    fn rules(&self) -> Vec<PyBooleannetRule> {
        self.inner
            .rules()
            .map(|rule| PyBooleannetRule::from_inner(rule.clone()))
            .collect()
    }

    /// The rules whose target is `target`, in source order.
    fn rules_for(&self, target: &str) -> Result<Vec<PyBooleannetRule>> {
        let target = name(target)?;
        Ok(self
            .inner
            .rules_for(&target)
            .map(|rule| PyBooleannetRule::from_inner(rule.clone()))
            .collect())
    }

    /// The initial values, as `(variable, value)` pairs in source order.
    #[getter]
    fn initial_values(&self) -> Vec<(String, PyInitialValue)> {
        self.inner
            .initial_values()
            .map(|(name, value)| (name.as_str().to_owned(), PyInitialValue::from(value)))
            .collect()
    }

    /// The initial value of `variable`, or `None`.
    fn find_initial_value(&self, variable: &str) -> Result<Option<PyInitialValue>> {
        let variable = name(variable)?;
        Ok(self
            .inner
            .find_initial_value(&variable)
            .map(PyInitialValue::from))
    }

    /// The comments, in source order.
    #[getter]
    fn comments(&self) -> Vec<String> {
        self.inner.comments().map(str::to_owned).collect()
    }

    /// Appends a rule. `function` is text in the BooleanNet dialect; `rank` is the number before
    /// the colon, or `None`.
    fn add_rule(
        &mut self,
        py: Python<'_>,
        target: &str,
        function: &str,
        rank: Option<u64>,
    ) -> Result<()> {
        self.inner
            .add_rule(name(target)?, parse_function(py, function)?, rank);
        Ok(())
    }

    /// Sets the rule of a variable: the first rule of the target is replaced in place.
    fn set_rule(
        &mut self,
        py: Python<'_>,
        target: &str,
        function: &str,
        rank: Option<u64>,
    ) -> Result<()> {
        self.inner
            .set_rule(name(target)?, parse_function(py, function)?, rank);
        Ok(())
    }

    /// Sets the initial value of `variable`.
    fn add_initial_value(&mut self, target: &str, value: PyInitialValue) -> Result<()> {
        self.inner.add_initial_value(name(target)?, value.into());
        Ok(())
    }

    /// Appends a comment line.
    fn add_comment(&mut self, text: &str) -> Result<()> {
        self.inner.add_comment(text).map_err(format_error)
    }

    /// Removes and returns the rule at `index`.
    fn remove_rule(&mut self, index: usize) -> Result<PyBooleannetRule> {
        self.inner
            .remove_rule(index)
            .map(PyBooleannetRule::from_inner)
            .map_err(format_error)
    }

    /// Removes and returns the initial value at `index` (the order of `initial_values`).
    fn remove_initial_value(&mut self, index: usize) -> Result<(String, PyInitialValue)> {
        self.inner
            .remove_initial_value(index)
            .map(|(name, value)| (name.as_str().to_owned(), PyInitialValue::from(value)))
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

/// One BooleanNet rule: the target, its update function and its rank.
///
/// The mirror of `biodivine_lib_io_booleannet::Rule`. Read-only: the format crate builds rules
/// through `BooleannetModel::add_rule` and `BooleannetModel::set_rule`, and so does this wrapper.
#[pyclass(
    module = "biodivine_sys.io_logical",
    frozen,
    from_py_object,
    name = "BooleannetRule"
)]
#[derive(Debug, Clone)]
pub struct PyBooleannetRule {
    inner: Rule,
}

impl PyBooleannetRule {
    /// Wraps a Rust rule.
    pub(crate) fn from_inner(inner: Rule) -> Self {
        PyBooleannetRule { inner }
    }
}

#[pymethods]
impl PyBooleannetRule {
    /// The variable the rule updates.
    #[getter]
    fn target(&self) -> &str {
        self.inner.target().as_str()
    }

    /// The rank the rule was written with, or `None`.
    #[getter]
    fn rank(&self) -> Option<u64> {
        self.inner.rank()
    }

    /// The update function, printed with the BooleanNet dialect.
    #[getter]
    fn function(&self) -> String {
        biodivine_lib_io_booleannet::dialect().print_expression(self.inner.function())
    }
}

/// The initial value of a BooleanNet variable: `True`, `False` or `Random`.
///
/// The mirror of `biodivine_lib_io_booleannet::InitialValue`. `PyInitialValue.from_name(text)`
/// builds one from the literal the format writes.
#[pyclass(
    module = "biodivine_sys.io_logical",
    eq,
    eq_int,
    frozen,
    from_py_object,
    name = "InitialValue"
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PyInitialValue {
    /// The literal `True`.
    True,
    /// The literal `False`.
    False,
    /// The literal `Random`.
    Random,
}

impl From<InitialValue> for PyInitialValue {
    fn from(value: InitialValue) -> Self {
        match value {
            InitialValue::True => PyInitialValue::True,
            InitialValue::False => PyInitialValue::False,
            InitialValue::Random => PyInitialValue::Random,
        }
    }
}

impl From<PyInitialValue> for InitialValue {
    fn from(value: PyInitialValue) -> Self {
        match value {
            PyInitialValue::True => InitialValue::True,
            PyInitialValue::False => InitialValue::False,
            PyInitialValue::Random => InitialValue::Random,
        }
    }
}

#[pymethods]
impl PyInitialValue {
    /// The literal `name`, when it is one of `True`, `False` and `Random`.
    #[staticmethod]
    fn from_name(name: &str) -> Option<PyInitialValue> {
        match name {
            "True" => Some(PyInitialValue::True),
            "False" => Some(PyInitialValue::False),
            "Random" => Some(PyInitialValue::Random),
            _ => None,
        }
    }

    /// The literal as the format writes it.
    fn __str__(&self) -> &'static str {
        match self {
            PyInitialValue::True => "True",
            PyInitialValue::False => "False",
            PyInitialValue::Random => "Random",
        }
    }
}

/// Converts a BooleanNet model to the common model.
///
/// The mirror of `biodivine_lib_io_logical::booleannet::to_logical`. The GIL is released around
/// the conversion.
#[pyfunction]
fn booleannet_to_logical(py: Python<'_>, model: &PyBooleannetModel) -> PyResult<PyConversion> {
    let source = model.inner.clone();
    let conversion = py
        .detach(move || biodivine_lib_io_logical::booleannet::to_logical(&source))
        .map_err(|error| crate::errors::conversion_error_to_pyerr(py, &error))?;
    let report = conversion.report().clone();
    let value = PyLogicalModel::from_inner(conversion.into_value())
        .into_pyobject(py)?
        .into_any()
        .into();
    Ok(PyConversion::new(value, &report))
}

/// Converts the common model to a BooleanNet model.
///
/// The mirror of `biodivine_lib_io_logical::booleannet::from_logical`. The GIL is released around
/// the conversion.
#[pyfunction]
fn booleannet_from_logical(
    py: Python<'_>,
    model: &PyLogicalModel,
    options: &PyConversionOptions,
) -> PyResult<PyConversion> {
    let source = model.inner().clone();
    let options = options.inner().clone();
    let conversion = py
        .detach(move || biodivine_lib_io_logical::booleannet::from_logical(&source, &options))
        .map_err(|error| crate::errors::conversion_error_to_pyerr(py, &error))?;
    let report = conversion.report().clone();
    let value = PyBooleannetModel::from_inner(conversion.into_value())
        .into_pyobject(py)?
        .into_any()
        .into();
    Ok(PyConversion::new(value, &report))
}

/// Registers the BooleanNet classes and functions on `module`.
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<PyBooleannetModel>()?;
    module.add_class::<PyBooleannetRule>()?;
    module.add_class::<PyInitialValue>()?;
    module.add_function(wrap_pyfunction!(booleannet_to_logical, module)?)?;
    module.add_function(wrap_pyfunction!(booleannet_from_logical, module)?)?;
    Ok(())
}
