//! The BooleanNet format: [`PyBooleannetModel`] and its parts.

use crate::conversion::{PyConversion, PyConversionOptions, convert_from, convert_to};
use crate::convert::{expression, name, repr, texts, wrap_all};
use crate::diagnostics::{PyParsed, parsed};
use crate::errors::{at_index, model_error};
use crate::logical::PyLogicalModel;
use crate::macros::{class, enumeration};
use biodivine_lib_io_booleannet::{BooleannetModel, InitialValue, Rule, VariableName, dialect};
use biodivine_lib_io_logical::booleannet::{from_logical, to_logical};
use pyo3::prelude::*;

enumeration! {
    /// The initial value of a variable in a BooleanNet file.
    "InitialValue", PyInitialValue(InitialValue) {
        /// The variable starts as true.
        #[pyo3(name = "True_")]
        True,
        /// The variable starts as false.
        #[pyo3(name = "False_")]
        False,
        /// The variable starts with a random value.
        Random,
    }
}

class! {
    /// An update function in a BooleanNet file.
    frozen "BooleannetRule", PyBooleannetRule(Rule);
    repr |it| repr("BooleannetRule", it);
    properties {
        target: &str = |it| it.target().as_str();
        /// The number before the colon, or `None`.
        rank: Option<u64>;
        /// The expression as a text.
        function: String = |it| dialect().print_expression(it.function());
    }

    fn __str__(&self) -> String {
        self.inner.to_string()
    }
}

class! {
    /// The content of a BooleanNet file. `str(model)` gives the text of the file.
    mutable "BooleannetModel", PyBooleannetModel(BooleannetModel);
    repr |it| format!("BooleannetModel(rules={})", it.rules().count());
    properties {
        /// The names of the variables that have a rule or an initial value, in the order in which
        /// these first appear in the file.
        variables: Vec<String> = |it| texts(it.variables());
        rules: Vec<PyBooleannetRule> = |it| wrap_all(it.rules());
        /// The comments, without the `#`.
        comments: Vec<String> = |it| texts(it.comments());
    }

    /// Creates an empty model.
    #[new]
    fn new() -> Self {
        BooleannetModel::new().into()
    }

    /// Reads the text of a BooleanNet file.
    #[staticmethod]
    fn parse(py: Python<'_>, input: &str) -> PyResult<PyParsed> {
        parsed::<_, Self>(py.detach(|| BooleannetModel::parse(input)))
    }

    /// The rules of a variable.
    fn rules_for(&self, target: &str) -> PyResult<Vec<PyBooleannetRule>> {
        let target: VariableName = name(target)?;
        Ok(wrap_all(self.inner.rules_for(&target)))
    }

    /// The names of variables with their initial values, in the order of the file.
    #[getter]
    fn initial_values(&self) -> Vec<(String, PyInitialValue)> {
        let values = self.inner.initial_values();
        values
            .map(|(name, value)| (name.to_string(), value.into()))
            .collect()
    }

    /// The initial value of a variable, or `None`. When there are more of them, it is the last one.
    fn find_initial_value(&self, variable: &str) -> PyResult<Option<PyInitialValue>> {
        let value = self.inner.find_initial_value(&name(variable)?);
        Ok(value.map(Into::into))
    }

    #[pyo3(signature = (target, function, rank = None))]
    fn add_rule(&mut self, target: &str, function: &str, rank: Option<u64>) -> PyResult<()> {
        let function = expression(dialect(), function)?;
        let result = self.inner.add_rule(name(target)?, function, rank);
        result.map_err(model_error)
    }

    /// Replaces the first rule of a variable, or adds it when there is none.
    #[pyo3(signature = (target, function, rank = None))]
    fn set_rule(&mut self, target: &str, function: &str, rank: Option<u64>) -> PyResult<()> {
        let function = expression(dialect(), function)?;
        let result = self.inner.set_rule(name(target)?, function, rank);
        result.map_err(model_error)
    }

    /// Adds an initial value. It replaces the earlier initial values of the variable.
    fn add_initial_value(&mut self, target: &str, value: PyInitialValue) -> PyResult<()> {
        self.inner.add_initial_value(name(target)?, value.into());
        Ok(())
    }

    /// Adds a comment. The text does not include the `#`.
    fn add_comment(&mut self, text: &str) -> PyResult<()> {
        self.inner.add_comment(text).map_err(model_error)
    }

    /// Removes and returns the item of `rules` at the given position.
    fn remove_rule(&mut self, index: usize) -> PyResult<PyBooleannetRule> {
        at_index(self.inner.remove_rule(index), index)
    }

    /// Removes and returns the item of `initial_values` at the given position.
    fn remove_initial_value(&mut self, index: usize) -> PyResult<(String, PyInitialValue)> {
        let removed = self.inner.remove_initial_value(index);
        let removed = removed.map(|(name, value)| (name.to_string(), value.into()));
        at_index(removed, index)
    }

    /// Removes and returns the item of `comments` at the given position.
    fn remove_comment(&mut self, index: usize) -> PyResult<String> {
        at_index(self.inner.remove_comment(index), index)
    }

    fn __str__(&self, py: Python<'_>) -> String {
        py.detach(|| self.inner.to_string())
    }
}

/// Converts a `BooleannetModel` to a `LogicalModel`.
#[pyfunction]
fn booleannet_to_logical(py: Python<'_>, model: &PyBooleannetModel) -> PyResult<PyConversion> {
    convert_from(py, || to_logical(&model.inner))
}

/// Converts a `LogicalModel` to a `BooleannetModel`.
#[pyfunction(signature = (model, options = None))]
fn booleannet_from_logical(
    py: Python<'_>,
    model: &PyLogicalModel,
    options: Option<&PyConversionOptions>,
) -> PyResult<PyConversion> {
    convert_to(py, model, options, from_logical, PyBooleannetModel::from)
}

/// Adds the content of this file to the Python module.
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<PyBooleannetModel>()?;
    module.add_class::<PyBooleannetRule>()?;
    module.add_class::<PyInitialValue>()?;
    module.add_function(wrap_pyfunction!(booleannet_to_logical, module)?)?;
    module.add_function(wrap_pyfunction!(booleannet_from_logical, module)?)
}
