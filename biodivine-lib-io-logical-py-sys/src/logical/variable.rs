//! The variables of the common model: [`PyVariable`].

use super::{PyAnnotations, PyUpdateFunction};
use crate::convert::{name, repr};
use crate::errors::model_error;
use crate::macros::class;
use biodivine_lib_io_logical::{Level, Variable};
use pyo3::prelude::*;

class! {
    /// A variable of a `LogicalModel`, with its update function.
    mutable "Variable", PyVariable(Variable);
    repr |it| repr("Variable", it.name());
    properties {
        /// The name that identifies the variable.
        name: &str = |it| it.name().as_str();
        /// The name for people, or `None`.
        display_name: Option<&str>;
        /// The highest level. All levels from zero to this one are possible.
        max_level: u32 = |it| it.max_level().value();
        /// The level at the start of a simulation, or `None`.
        initial_level: Option<u32> = |it| it.initial_level().map(Level::value);
        annotations: PyAnnotations = |it| it.annotations().clone().into();
        /// The update function, or `None`.
        update_function: Option<PyUpdateFunction> =
            |it| it.update_function().cloned().map(Into::into);
        /// Whether the variable has an update function that keeps its level.
        is_input: bool;
        /// Whether the variable has an update function that uses no uninterpreted functions.
        is_fully_specified: bool;
    }

    /// Creates a Boolean variable without an update function.
    #[new]
    fn new(name: &str) -> PyResult<Self> {
        Ok(Variable::new(self::name(name)?).into())
    }

    fn set_display_name(&mut self, display_name: Option<String>) {
        self.inner.set_display_name(display_name);
    }

    fn set_max_level(&mut self, max_level: u32) -> PyResult<()> {
        let result = self.inner.set_max_level(Level::new(max_level));
        result.map_err(model_error)
    }

    fn set_initial_level(&mut self, initial_level: Option<u32>) -> PyResult<()> {
        let result = self.inner.set_initial_level(initial_level.map(Level::new));
        result.map_err(model_error)
    }

    fn set_annotations(&mut self, annotations: PyAnnotations) {
        *self.inner.annotations_mut() = annotations.into();
    }

    fn set_update_function(&mut self, update_function: Option<PyUpdateFunction>) -> PyResult<()> {
        let function = update_function.map(Into::into);
        self.inner
            .set_update_function(function)
            .map_err(model_error)
    }
}
