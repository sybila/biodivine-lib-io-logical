//! The model: [`PyGinsimModel`].

use super::{
    PyGinsimAnnotation, PyGinsimArchiveEntry, PyGinsimEdge, PyGinsimInitialState,
    PyGinsimUpdateFunction, PyGinsimVariable, PyGinsimXmlElement,
};
use crate::convert::{unwrap_all, wrap_all};
use crate::diagnostics::{PyParsed, parsed};
use crate::errors::{at_index, model_error, parse_error};
use crate::macros::class;
use biodivine_lib_io_ginsim::{GinsimModel, InitialState, ModelError, ReadError, ReadOptions};
use pyo3::prelude::*;
use std::path::PathBuf;

fn read_options(max_entries: Option<usize>, max_total_bytes: Option<u64>) -> ReadOptions {
    let mut options = ReadOptions::default();
    if let Some(limit) = max_entries {
        options = options.with_max_entries(limit);
    }
    if let Some(limit) = max_total_bytes {
        options = options.with_max_total_bytes(limit);
    }
    options
}

class! {
    /// A GINsim model. `str(model)` gives the text of the `.ginml` document.
    mutable "GinsimModel", PyGinsimModel(GinsimModel);
    repr |it| {
        let (variables, edges) = (it.variables().len(), it.edges().len());
        format!("GinsimModel(variables={variables}, edges={edges})")
    };
    properties {
        /// The variables, in the order that the file defines.
        variables: Vec<PyGinsimVariable> = |it| wrap_all(it.variables());
        edges: Vec<PyGinsimEdge> = |it| wrap_all(it.edges());
        /// The initial states of the variables that are not inputs.
        initial_states: Vec<PyGinsimInitialState> =
            |it| it.initial_states().map(Into::into).collect();
        /// The initial states of the inputs.
        initial_input_states: Vec<PyGinsimInitialState> =
            |it| it.initial_input_states().map(Into::into).collect();
        /// The links and the comment of the whole model.
        annotation: PyGinsimAnnotation;
        /// The identifier of the graph, or `None`.
        id: Option<&str>;
        /// The identifier in the document type declaration, or `None`.
        document_type: Option<&str>;
        /// The elements in the document that the library does not interpret, except for the ones in
        /// variables and edges.
        unknown_elements: Vec<PyGinsimXmlElement> = |it| wrap_all(it.unknown_elements());
        /// The files in the archive that the library does not interpret.
        other_entries: Vec<PyGinsimArchiveEntry> = |it| wrap_all(it.other_entries());
    }

    /// Creates a model without variables.
    #[new]
    fn new() -> Self {
        GinsimModel::new().into()
    }

    /// Reads the text of a `.ginml` file.
    #[staticmethod]
    fn parse(py: Python<'_>, input: &str) -> PyResult<PyParsed> {
        parsed::<_, Self>(py.detach(|| GinsimModel::parse(input)))
    }

    /// Reads the content of a `.zginml` or `.ginml` file (`bytes`). The optional arguments limit
    /// the number of files in the archive and their size.
    #[staticmethod]
    #[pyo3(signature = (content, *, max_entries = None, max_total_bytes = None))]
    fn read_bytes(
        py: Python<'_>,
        content: &[u8],
        max_entries: Option<usize>,
        max_total_bytes: Option<u64>,
    ) -> PyResult<PyParsed> {
        let options = read_options(max_entries, max_total_bytes);
        parsed::<_, Self>(py.detach(|| GinsimModel::read_bytes_with(content, &options)))
    }

    /// Reads a `.zginml` or `.ginml` file. The optional arguments limit the number of files in the
    /// archive and their size.
    #[staticmethod]
    #[pyo3(signature = (path, *, max_entries = None, max_total_bytes = None))]
    fn read_path(
        py: Python<'_>,
        path: PathBuf,
        max_entries: Option<usize>,
        max_total_bytes: Option<u64>,
    ) -> PyResult<PyParsed> {
        let options = read_options(max_entries, max_total_bytes);
        match py.detach(|| GinsimModel::read_path_with(path, &options)) {
            Ok(model) => parsed::<_, Self>(Ok(model)),
            Err(ReadError::Io(error)) => Err(error.into()),
            Err(ReadError::Parse(error)) => Err(parse_error(error)),
            Err(other) => Err(model_error(other)),
        }
    }

    /// The content of a `.zginml` archive with this model (`bytes`).
    fn write_bytes(&self, py: Python<'_>) -> Vec<u8> {
        py.detach(|| self.inner.write_bytes())
    }

    /// The variable with the given identifier, or `None`.
    fn find_variable(&self, id: &str) -> Option<PyGinsimVariable> {
        self.inner.find_variable(id).cloned().map(Into::into)
    }

    /// Adds a variable after all other ones.
    fn add_variable(&mut self, variable: PyGinsimVariable) -> PyResult<()> {
        let result = self.inner.add_variable(variable.into());
        result.map_err(model_error)
    }

    /// Replaces the variable that has the same identifier as the given one.
    fn set_variable(&mut self, variable: PyGinsimVariable) -> PyResult<()> {
        let result = self.inner.set_variable(variable.into());
        result.map_err(model_error)
    }

    /// Removes a variable, together with its edges and its levels in the initial states, and
    /// returns the variable.
    fn remove_variable(&mut self, id: &str) -> PyResult<PyGinsimVariable> {
        let variable = self.inner.remove_variable(id).map(Into::into);
        let error = || model_error(ModelError::UnknownVariable { id: id.to_owned() });
        variable.ok_or_else(error)
    }

    /// Adds an edge after all other ones.
    fn add_edge(&mut self, edge: PyGinsimEdge) -> PyResult<()> {
        self.inner.add_edge(edge.into()).map_err(model_error)
    }

    /// Removes and returns the item of `edges` at the given position.
    fn remove_edge(&mut self, index: usize) -> PyResult<PyGinsimEdge> {
        at_index(self.inner.remove_edge(index), index)
    }

    /// Computes the update function of a variable from its parameters and expression terms. The
    /// result is `None` when there are none.
    fn update_function(&self, id: &str) -> PyResult<Option<PyGinsimUpdateFunction>> {
        let function = self.inner.update_function(id).map_err(parse_error)?;
        Ok(function.map(Into::into))
    }

    /// Computes the update functions of all variables, as pairs of an identifier and the function.
    /// This is faster than a separate call for each variable, but the first invalid function is an
    /// error.
    fn update_functions(&self) -> PyResult<Vec<(String, Option<PyGinsimUpdateFunction>)>> {
        let functions = self.inner.update_functions().map(|(variable, function)| {
            let function = function.map_err(parse_error)?.map(Into::into);
            Ok((variable.id().to_owned(), function))
        });
        functions.collect()
    }

    fn set_initial_states(&mut self, states: Vec<PyGinsimInitialState>) -> PyResult<()> {
        let states: Vec<InitialState> = unwrap_all(states);
        self.inner.set_initial_states(states).map_err(model_error)
    }

    fn set_initial_input_states(&mut self, states: Vec<PyGinsimInitialState>) -> PyResult<()> {
        let states: Vec<InitialState> = unwrap_all(states);
        let result = self.inner.set_initial_input_states(states);
        result.map_err(model_error)
    }

    /// Sets the identifier of the graph, which cannot have spaces.
    fn set_id(&mut self, id: String) -> PyResult<()> {
        self.inner.set_id(id).map_err(model_error)
    }

    fn set_annotation(&mut self, annotation: PyGinsimAnnotation) {
        self.inner.set_annotation(annotation.into());
    }

    fn __str__(&self, py: Python<'_>) -> String {
        py.detach(|| self.inner.to_string())
    }
}
