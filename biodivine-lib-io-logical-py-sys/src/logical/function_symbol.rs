//! The declaration of an uninterpreted function: [`PyFunctionSymbol`].

use crate::errors::model_error;
use crate::macros::class;
use biodivine_lib_io_logical::{FunctionSymbol, Level};
use pyo3::prelude::*;

class! {
    /// The declaration of an uninterpreted function: its name, and the highest levels of its
    /// arguments and its result.
    ///
    /// The model does not say what the value of the function is. A function without arguments is an
    /// unknown constant.
    frozen "FunctionSymbol", PyFunctionSymbol(FunctionSymbol);
    repr |it| {
        let levels: Vec<u32> = it.argument_levels().iter().map(|it| it.value()).collect();
        format!("FunctionSymbol({:?}, {levels:?}, {})", it.name(), it.max_level())
    };
    properties {
        /// The name that conditions use for the function.
        name: &str;
        /// The number of arguments.
        arity: usize = |it| it.arity();
        /// The highest level of each argument.
        argument_levels: Vec<u32> = |it| it.argument_levels().iter().map(|it| it.value()).collect();
        /// The highest level of the result.
        max_level: u32 = |it| it.max_level().value();
    }

    #[new]
    fn new(name: String, argument_levels: Vec<u32>, max_level: u32) -> PyResult<Self> {
        let levels: Vec<Level> = argument_levels.into_iter().map(Level::new).collect();
        let function = FunctionSymbol::new(name, levels, Level::new(max_level));
        function.map(Into::into).map_err(model_error)
    }

    /// Creates the declaration of a Boolean function with the given number of Boolean arguments.
    #[staticmethod]
    fn boolean(name: String, arity: usize) -> PyResult<Self> {
        let function = FunctionSymbol::boolean(name, arity);
        function.map(Into::into).map_err(model_error)
    }
}
