//! The `.aeon` format: [`PyAeonModel`] and its parts.

use crate::conversion::{PyConversion, PyConversionOptions, convert_from, convert_to};
use crate::convert::{expression, name, repr, texts, wrap_all};
use crate::diagnostics::{PyParsed, parsed};
use crate::errors::{at_index, model_error};
use crate::logical::PyLogicalModel;
use crate::macros::{class, enumeration};
use biodivine_lib_io_aeon::{
    AeonModel, Annotation, Regulation, Sign, UpdateFunction, VariableName, dialect,
};
use biodivine_lib_io_logical::aeon::{from_logical, to_logical};
use pyo3::prelude::*;

enumeration! {
    /// The kind of an influence in an `.aeon` file.
    "AeonSign", PyAeonSign(Sign) {
        /// The source activates the target.
        Positive,
        /// The source inhibits the target.
        Negative,
        /// The influence is not known.
        Unknown,
    }
}

class! {
    /// An influence of one variable on another one in an `.aeon` file.
    frozen "AeonRegulation", PyAeonRegulation(Regulation);
    repr |it| repr("AeonRegulation", it);
    properties {
        source: &str = |it| it.source().as_str();
        target: &str = |it| it.target().as_str();
        sign: PyAeonSign;
        /// Whether the source must have an influence on the target.
        is_observable: bool;
    }

    /// Creates an observable regulation.
    #[new]
    fn new(source: &str, target: &str, sign: PyAeonSign) -> PyResult<Self> {
        Ok(Regulation::new(name(source)?, name(target)?, sign.into()).into())
    }

    /// Creates a regulation that does not have to be observable.
    #[staticmethod]
    fn unobservable(source: &str, target: &str, sign: PyAeonSign) -> PyResult<Self> {
        Ok(Regulation::unobservable(name(source)?, name(target)?, sign.into()).into())
    }

    fn __str__(&self) -> String {
        self.inner.to_string()
    }
}

class! {
    /// The update function of one variable in an `.aeon` file.
    frozen "AeonUpdateFunction", PyAeonUpdateFunction(UpdateFunction);
    repr |it| repr("AeonUpdateFunction", it);
    properties {
        target: &str = |it| it.target().as_str();
        /// The expression as a text.
        function: String = |it| dialect().print_expression(it.function());
    }

    fn __str__(&self) -> String {
        self.inner.to_string()
    }
}

class! {
    /// An annotation (`#! path: value`) in an `.aeon` file.
    frozen "AeonAnnotation", PyAeonAnnotation(Annotation);
    repr |it| repr("AeonAnnotation", it);
    properties {
        path: Vec<String> = |it| it.path().to_vec();
        /// The value. It is empty when the annotation only has a path.
        value: &str;
    }

    #[new]
    fn new(path: Vec<String>, value: &str) -> PyResult<Self> {
        let annotation = Annotation::new(path, value).map_err(model_error)?;
        Ok(annotation.into())
    }

    /// Reads the text after `#!`. Every text is valid.
    #[staticmethod]
    fn parse(line: &str) -> Self {
        Annotation::parse(line).into()
    }

    fn __str__(&self) -> String {
        self.inner.to_string()
    }
}

class! {
    /// The content of an `.aeon` file. `str(model)` gives the text of the file.
    mutable "AeonModel", PyAeonModel(AeonModel);
    repr |it| format!("AeonModel(variables={})", it.variables().count());
    properties {
        /// The names of the variables, in the order in which they first appear in the file.
        variables: Vec<String> = |it| texts(it.variables());
        regulations: Vec<PyAeonRegulation> = |it| wrap_all(it.regulations());
        update_functions: Vec<PyAeonUpdateFunction> = |it| wrap_all(it.update_functions());
        /// The comments, without the `#`.
        comments: Vec<String> = |it| texts(it.comments());
        annotations: Vec<PyAeonAnnotation> = |it| wrap_all(it.annotations());
    }

    /// Creates an empty model.
    #[new]
    fn new() -> Self {
        AeonModel::new().into()
    }

    /// Reads the text of an `.aeon` file.
    #[staticmethod]
    fn parse(py: Python<'_>, input: &str) -> PyResult<PyParsed> {
        parsed::<_, Self>(py.detach(|| AeonModel::parse(input)))
    }

    /// The update function of a variable, or `None`.
    fn find_update_function(&self, target: &str) -> PyResult<Option<PyAeonUpdateFunction>> {
        let target: VariableName = name(target)?;
        let function = self.inner.find_update_function(&target);
        Ok(function.cloned().map(Into::into))
    }

    fn add_regulation(&mut self, regulation: PyAeonRegulation) -> PyResult<()> {
        let result = self.inner.add_regulation(regulation.into());
        result.map_err(model_error)
    }

    fn add_update_function(&mut self, target: &str, function: &str) -> PyResult<()> {
        let function = expression(dialect(), function)?;
        let result = self.inner.add_update_function(name(target)?, function);
        result.map_err(model_error)
    }

    /// Replaces the update function of a variable, or adds it when there is none.
    fn set_update_function(&mut self, target: &str, function: &str) -> PyResult<()> {
        let function = expression(dialect(), function)?;
        let result = self.inner.set_update_function(name(target)?, function);
        result.map_err(model_error)
    }

    /// Adds a comment. The text does not include the `#`.
    fn add_comment(&mut self, text: &str) -> PyResult<()> {
        self.inner.add_comment(text).map_err(model_error)
    }

    fn add_annotation(&mut self, annotation: PyAeonAnnotation) {
        self.inner.add_annotation(annotation.into());
    }

    /// Removes and returns the item of `regulations` at the given position.
    fn remove_regulation(&mut self, index: usize) -> PyResult<PyAeonRegulation> {
        at_index(self.inner.remove_regulation(index), index)
    }

    /// Removes and returns the item of `update_functions` at the given position.
    fn remove_update_function(&mut self, index: usize) -> PyResult<PyAeonUpdateFunction> {
        at_index(self.inner.remove_update_function(index), index)
    }

    /// Removes and returns the item of `comments` at the given position.
    fn remove_comment(&mut self, index: usize) -> PyResult<String> {
        at_index(self.inner.remove_comment(index), index)
    }

    /// Removes and returns the item of `annotations` at the given position.
    fn remove_annotation(&mut self, index: usize) -> PyResult<PyAeonAnnotation> {
        at_index(self.inner.remove_annotation(index), index)
    }

    fn __str__(&self, py: Python<'_>) -> String {
        py.detach(|| self.inner.to_string())
    }
}

/// Converts an `AeonModel` to a `LogicalModel`.
#[pyfunction]
fn aeon_to_logical(py: Python<'_>, model: &PyAeonModel) -> PyResult<PyConversion> {
    convert_from(py, || to_logical(&model.inner))
}

/// Converts a `LogicalModel` to an `AeonModel`.
#[pyfunction(signature = (model, options = None))]
fn aeon_from_logical(
    py: Python<'_>,
    model: &PyLogicalModel,
    options: Option<&PyConversionOptions>,
) -> PyResult<PyConversion> {
    convert_to(py, model, options, from_logical, PyAeonModel::from)
}

/// Adds the content of this file to the Python module.
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<PyAeonModel>()?;
    module.add_class::<PyAeonRegulation>()?;
    module.add_class::<PyAeonSign>()?;
    module.add_class::<PyAeonUpdateFunction>()?;
    module.add_class::<PyAeonAnnotation>()?;
    module.add_function(wrap_pyfunction!(aeon_to_logical, module)?)?;
    module.add_function(wrap_pyfunction!(aeon_from_logical, module)?)
}
