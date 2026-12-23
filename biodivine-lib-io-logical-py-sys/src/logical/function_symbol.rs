//! The declaration of an uninterpreted function: [`PyFunctionSymbol`].

use crate::errors::model_error;
use crate::macros::class;
use biodivine_lib_io_logical::FunctionSymbol;
use pyo3::prelude::*;

class! {
    /// The declaration of an uninterpreted function: its name and the number of its arguments.
    ///
    /// The model does not say what the value of the function is. A function without arguments is an
    /// unknown constant.
    frozen "FunctionSymbol", PyFunctionSymbol(FunctionSymbol);
    repr |it| format!("FunctionSymbol({:?}, {})", it.name(), it.arity());
    properties {
        /// The name that conditions use for the function.
        name: &str;
        /// The number of arguments.
        arity: usize = |it| it.arity();
    }

    #[new]
    fn new(name: String, arity: usize) -> PyResult<Self> {
        let function = FunctionSymbol::new(name, arity);
        function.map(Into::into).map_err(model_error)
    }
}
