//! The MaBoSS format: [`PyMaBoSSModel`], the network ([`PyBndModel`]) and the configurations
//! ([`PyRunConfigModel`]).

mod config;
mod network;

pub use config::{
    PyIStateGroup, PyIStateTerm, PyNodeAttribute, PyNodeSchedule, PyParameterAssignment,
    PyRunConfigModel, PyRunSetting, PyScheduleEntry,
};
pub use network::{
    PyBndAttribute, PyBndModel, PyBndNode, PyDerivedNode, PyDynamicsSource, PyLogicComparison,
};

use crate::conversion::{PyConversion, PyConversionOptions, convert_from, convert_to};
use crate::convert::{expression, repr};
use crate::diagnostics::{PyParsed, parsed};
use crate::errors::{evaluation_error, model_error};
use crate::logical::PyLogicalModel;
use crate::macros::class;
use biodivine_lib_io_logical::maboss::{from_logical, to_logical};
use biodivine_lib_io_maboss::{BndModel, Comment, MaBoSSModel, RunConfigModel, dialect, evaluate};
use pyo3::prelude::*;
use std::collections::BTreeMap;

class! {
    /// A comment in a `.bnd` or `.cfg` file.
    frozen "MaBoSSComment", PyMaBoSSComment(Comment);
    repr |it| repr("MaBoSSComment", it.text());
    properties {
        /// The text of the comment, without the marks around it.
        text: &str;
    }

    /// Creates a comment. The text does not include the marks around it.
    #[new]
    fn new(text: &str) -> PyResult<Self> {
        Ok(Comment::new(text).map_err(model_error)?.into())
    }

    fn __str__(&self) -> String {
        self.inner.to_string()
    }
}

class! {
    /// The files of a MaBoSS model: a network (`.bnd`) and any number of configurations (`.cfg`).
    mutable "MaBoSSModel", PyMaBoSSModel(MaBoSSModel);
    repr |it| {
        let nodes = it.network().nodes().count();
        let configs = it.configs().count();
        format!("MaBoSSModel(nodes={nodes}, configs={configs})")
    };
    properties {
        /// The name of the `.bnd` file.
        network_name: &str;
        network: PyBndModel = |it| it.network().clone().into();
    }

    /// Creates a model without configurations. The name is the name of the `.bnd` file.
    #[new]
    fn new(network_name: &str, network: PyBndModel) -> PyResult<Self> {
        let model = MaBoSSModel::new(network_name, network.into());
        Ok(model.map_err(model_error)?.into())
    }

    /// Reads the files of a model. Each file is a pair of a name and a text.
    #[staticmethod]
    fn read_parts(py: Python<'_>, parts: Vec<(String, String)>) -> PyResult<PyParsed> {
        parsed::<_, Self>(py.detach(|| MaBoSSModel::read_parts(parts)))
    }

    /// The names and texts of all files. The first one is the network.
    fn write_parts(&self, py: Python<'_>) -> Vec<(String, String)> {
        py.detach(|| self.inner.write_parts())
    }

    fn set_network(&mut self, network: PyBndModel) {
        *self.inner.network_mut() = network.into();
    }

    /// The names and contents of the `.cfg` files.
    #[getter]
    fn configs(&self) -> Vec<(String, PyRunConfigModel)> {
        let configs = self.inner.configs();
        let configs = configs.map(|(name, config)| (name.to_owned(), config.clone().into()));
        configs.collect()
    }

    /// Adds a `.cfg` file with a new name.
    fn add_config(&mut self, name: &str, config: PyRunConfigModel) -> PyResult<()> {
        let result = self.inner.add_config(name, config.into());
        result.map_err(model_error)
    }

    /// Replaces the content of an existing `.cfg` file.
    fn set_config(&mut self, name: &str, config: PyRunConfigModel) -> PyResult<()> {
        let old = self.inner.config_mut(name);
        let error = || model_error(format!("the model has no file `{name}`"));
        *old.ok_or_else(error)? = config.into();
        Ok(())
    }
}

/// Computes the value of an expression in the same way as MaBoSS. The dictionary gives the value of
/// each name in the expression. The names of parameters start with `$`.
#[pyfunction]
fn maboss_evaluate(text: &str, values: BTreeMap<String, f64>) -> PyResult<f64> {
    let expression = expression(dialect(), text)?;
    evaluate(&expression, |name| values.get(name).copied()).map_err(evaluation_error)
}

/// Converts a `BndModel` to a `LogicalModel`. The `RunConfigModel` gives the values of the
/// parameters and the initial states.
#[pyfunction]
fn maboss_to_logical(
    py: Python<'_>,
    network: &PyBndModel,
    config: &PyRunConfigModel,
) -> PyResult<PyConversion> {
    convert_from(py, || to_logical(&network.inner, &config.inner))
}

/// Converts a `LogicalModel` to a pair of a `BndModel` and a `RunConfigModel`.
#[pyfunction(signature = (model, options = None))]
fn maboss_from_logical(
    py: Python<'_>,
    model: &PyLogicalModel,
    options: Option<&PyConversionOptions>,
) -> PyResult<PyConversion> {
    let wrap = |(network, config): (BndModel, RunConfigModel)| {
        (PyBndModel::from(network), PyRunConfigModel::from(config))
    };
    convert_to(py, model, options, from_logical, wrap)
}

/// Adds the content of this module to the Python module.
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<PyMaBoSSModel>()?;
    module.add_class::<PyMaBoSSComment>()?;
    network::register(module)?;
    config::register(module)?;
    module.add_function(wrap_pyfunction!(maboss_evaluate, module)?)?;
    module.add_function(wrap_pyfunction!(maboss_to_logical, module)?)?;
    module.add_function(wrap_pyfunction!(maboss_from_logical, module)?)
}
