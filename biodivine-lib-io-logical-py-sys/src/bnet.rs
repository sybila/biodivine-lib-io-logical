//! The `.bnet` format: [`PyBnetModel`] and [`PyBnetRule`].

use crate::conversion::{PyConversion, PyConversionOptions, convert_from, convert_to};
use crate::convert::{expression, name, repr, texts, wrap_all};
use crate::diagnostics::{PyParsed, parsed};
use crate::errors::{at_index, model_error};
use crate::logical::PyLogicalModel;
use crate::macros::class;
use biodivine_lib_io_bnet::{BnetModel, Rule, VariableName, dialect};
use biodivine_lib_io_logical::bnet::{from_logical, to_logical};
use pyo3::prelude::*;

class! {
    /// A line with an update function in a `.bnet` file.
    frozen "BnetRule", PyBnetRule(Rule);
    repr |it| repr("BnetRule", it);
    properties {
        target: &str = |it| it.target().as_str();
        /// The expression as a text.
        function: String = |it| dialect().print_expression(it.function());
        probability: Option<f64>;
    }

    fn __str__(&self) -> String {
        self.inner.to_string()
    }
}

class! {
    /// The content of a `.bnet` file. `str(model)` gives the text of the file.
    mutable "BnetModel", PyBnetModel(BnetModel);
    repr |it| format!("BnetModel(rules={})", it.rules().count());
    properties {
        /// The names of the variables that have a rule, in the order of their first rules.
        variables: Vec<String> = |it| texts(it.variables());
        rules: Vec<PyBnetRule> = |it| wrap_all(it.rules());
        /// The comments, without the `#`.
        comments: Vec<String> = |it| texts(it.comments());
    }

    /// Creates an empty model.
    #[new]
    fn new() -> Self {
        BnetModel::new().into()
    }

    /// Reads the text of a `.bnet` file.
    #[staticmethod]
    fn parse(py: Python<'_>, input: &str) -> PyResult<PyParsed> {
        parsed::<_, Self>(py.detach(|| BnetModel::parse(input)))
    }

    /// The rules of a variable. There can be more than one in a probabilistic network.
    fn rules_for(&self, target: &str) -> PyResult<Vec<PyBnetRule>> {
        let target: VariableName = name(target)?;
        Ok(wrap_all(self.inner.rules_for(&target)))
    }

    /// The first rule of a variable, or `None`.
    fn find_rule(&self, target: &str) -> PyResult<Option<PyBnetRule>> {
        let target: VariableName = name(target)?;
        Ok(self.inner.find_rule(&target).cloned().map(Into::into))
    }

    #[pyo3(signature = (target, function, probability = None))]
    fn add_rule(&mut self, target: &str, function: &str, probability: Option<f64>) -> PyResult<()> {
        let function = expression(dialect(), function)?;
        let result = self.inner.add_rule(name(target)?, function, probability);
        result.map_err(model_error)
    }

    /// Replaces the first rule of a variable, or adds it when there is none.
    #[pyo3(signature = (target, function, probability = None))]
    fn set_rule(&mut self, target: &str, function: &str, probability: Option<f64>) -> PyResult<()> {
        let function = expression(dialect(), function)?;
        let result = self.inner.set_rule(name(target)?, function, probability);
        result.map_err(model_error)
    }

    /// Adds a comment. The text does not include the `#`.
    fn add_comment(&mut self, text: &str) -> PyResult<()> {
        self.inner.add_comment(text).map_err(model_error)
    }

    /// Removes and returns the item of `rules` at the given position.
    fn remove_rule(&mut self, index: usize) -> PyResult<PyBnetRule> {
        at_index(self.inner.remove_rule(index), index)
    }

    /// Removes and returns the item of `comments` at the given position.
    fn remove_comment(&mut self, index: usize) -> PyResult<String> {
        at_index(self.inner.remove_comment(index), index)
    }

    fn __str__(&self, py: Python<'_>) -> String {
        py.detach(|| self.inner.to_string())
    }
}

/// Converts a `BnetModel` to a `LogicalModel`.
#[pyfunction]
fn bnet_to_logical(py: Python<'_>, model: &PyBnetModel) -> PyResult<PyConversion> {
    convert_from(py, || to_logical(&model.inner))
}

/// Converts a `LogicalModel` to a `BnetModel`.
#[pyfunction(signature = (model, options = None))]
fn bnet_from_logical(
    py: Python<'_>,
    model: &PyLogicalModel,
    options: Option<&PyConversionOptions>,
) -> PyResult<PyConversion> {
    convert_to(py, model, options, from_logical, PyBnetModel::from)
}

/// Adds the content of this file to the Python module.
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<PyBnetModel>()?;
    module.add_class::<PyBnetRule>()?;
    module.add_function(wrap_pyfunction!(bnet_to_logical, module)?)?;
    module.add_function(wrap_pyfunction!(bnet_from_logical, module)?)
}
