//! Python classes for the libraries that read, write and convert logical models.
//!
//! This crate is a thin layer: each class holds one value of a Rust type, and each method calls the
//! Rust method with the same name. The function [`register`] adds everything to a Python module.
//! The repository [`biodivine-py`](https://github.com/sybila/biodivine-py) calls it to create the
//! module `biodivine_sys.io_logical`, and has a more convenient Python package on top of it.
//!
//! # Example
//!
//! This example reads a `.bnet` file and converts it to the BooleanNet format.
//!
//! ```
//! use biodivine_lib_io_logical_py_sys::register;
//! use pyo3::prelude::*;
//! use pyo3::types::PyDict;
//!
//! # fn main() -> PyResult<()> {
//! Python::attach(|py| {
//!     let io = PyModule::new(py, "io_logical")?;
//!     register(&io)?;
//!     let globals = PyDict::new(py);
//!     globals.set_item("io", io)?;
//!     let script = cr#"
//! file = io.BnetModel.parse("targets, factors\n# A toggle.\na, !b\nb, !a\n").value
//!
//! conversion = io.bnet_to_logical(file)
//! assert conversion.report[0].code == "comments-dropped"
//!
//! result = io.booleannet_from_logical(conversion.value)
//! assert str(result.value) == "a* = not b\nb* = not a\n"
//! "#;
//!     py.run(script, Some(&globals), None)
//! })
//! # }
//! ```
//!
//! # Content of the Python module
//!
//! The names in Python are the names of the classes below without the prefix `Py`.
//!
//! - The common model: [`PyLogicalModel`] has [`PyVariable`]s with a [`PyUpdateFunction`], and
//!   [`PyRegulation`]s. The parts of an update function are [`PyTerm`], [`PyCondition`]
//!   and [`PyLevelExpression`]. A
//!   [`PyFunctionSymbol`] declares an uninterpreted function. All of them can have [`PyAnnotations`]
//!   with links ([`PyAnnotation`]), notes and [`PyProperty`] objects. The [`PyModelHistory`] of a model
//!   has its authors ([`PyPerson`]) and dates.
//! - One model for each format: [`PyAeonModel`], [`PyBnetModel`], [`PyBooleannetModel`],
//!   [`PyMaBoSSModel`] (with [`PyBndModel`] and [`PyRunConfigModel`]), [`PyTabularQualModel`] and
//!   [`PyGinsimModel`]. The classes for BMA models and SBML documents are in the crates
//!   `biodivine-lib-io-bma-py-sys` and `biodivine-lib-sbml-py-sys`.
//! - Two functions for each format, such as `bnet_to_logical(model)` and
//!   `bnet_from_logical(model, options)`. The formats are `aeon`, `bma`, `bnet`, `booleannet`,
//!   `ginsim`, `maboss`, `sbml` and `tabular_qual`. The options are [`PyConversionOptions`], and the result is a [`PyConversion`] with a
//!   list of [`PyReportEntry`] objects.
//! - [`PyParsed`] is the result of reading a file, with a list of [`PyDiagnostic`] objects.
//!   [`PyModelFormat`] recognizes the format of a file.
//! - The module [`errors`] describes the exceptions.
//!
//! # Rules for all classes
//!
//! - **Objects are never shared.** Everything that a model returns is a copy, and everything that
//!   is added to a model is copied. A change of a copy has no effect on the model until the copy
//!   is passed to a method such as `GinsimModel.set_variable`:
//!
//!   ```python
//!   variable = model.find_variable("a")
//!   variable.set_max_level(2)
//!   model.set_variable(variable)
//!   ```
//!
//!   For the same reason, a property that returns a list creates a new one each time. Store it in a
//!   Python variable before a loop.
//! - Objects of all classes can be compared with `==`. The ones that cannot be changed also have a
//!   hash.
//! - Expressions are texts in the syntax of the format. A [`ParseError`](errors::ParseError) about
//!   an expression has positions in this text. Levels are `int`, and names of variables are `str`.
//! - A property has no arguments and does not change the object. Everything else is a method.
//!
//! Reading, writing and converting models releases the global interpreter lock, so other Python
//! threads can run. Another thread that changes the same object at that time gets a `RuntimeError`.
//! The methods `validate` and `make_terms_disjoint` of [`PyLogicalModel`] can take long, and Ctrl+C
//! stops them.

mod aeon;
mod bma;
mod bnet;
mod booleannet;
mod conversion;
mod convert;
mod diagnostics;
pub mod errors;
mod ginsim;
mod logical;
mod maboss;
mod macros;
mod model_format;
mod sbml;
mod tabular_qual;

pub use aeon::{PyAeonAnnotation, PyAeonModel, PyAeonRegulation, PyAeonSign, PyAeonUpdateFunction};
pub use bnet::{PyBnetModel, PyBnetRule};
pub use booleannet::{PyBooleannetModel, PyBooleannetRule, PyInitialValue};
pub use conversion::{PyConversion, PyConversionOptions, PyDynamics, PyRenaming, PyReportEntry};
pub use diagnostics::{PyDiagnostic, PyParsed, PySeverity};
pub use ginsim::{
    PyGinsimAnnotation, PyGinsimArchiveEntry, PyGinsimEdge, PyGinsimExpressionTerm,
    PyGinsimInitialState, PyGinsimModel, PyGinsimParameter, PyGinsimSign, PyGinsimUpdateFunction,
    PyGinsimUpdateTerm, PyGinsimVariable, PyGinsimXmlElement,
};
pub use logical::{
    PyAnnotation, PyAnnotations, PyComparisonOperator, PyCondition, PyEssentiality,
    PyFunctionSymbol, PyLevelExpression, PyLogicalModel, PyModelHistory, PyPerson, PyProperty,
    PyRegulation, PySign, PyTerm, PyUpdateFunction, PyValidationIssue, PyVariable,
};
pub use maboss::{
    PyBndAttribute, PyBndModel, PyBndNode, PyDerivedNode, PyDynamicsSource, PyIStateGroup,
    PyIStateTerm, PyLogicComparison, PyMaBoSSComment, PyMaBoSSModel, PyNodeAttribute,
    PyNodeSchedule, PyParameterAssignment, PyRunConfigModel, PyRunSetting, PyScheduleEntry,
};
pub use model_format::PyModelFormat;
pub use tabular_qual::{
    PyTabularQualInfo, PyTabularQualInteraction, PyTabularQualModel, PyTabularQualSheet,
    PyTabularQualSign, PyTabularQualSpecies, PyTabularQualSpeciesType, PyTabularQualTransition,
};

use pyo3::prelude::*;

/// Adds all classes, functions and exceptions to a Python module, which should have the name
/// `biodivine_sys.io_logical`.
///
/// # Errors
///
/// Returns the Python exception when the module cannot be changed.
pub fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add("__version__", env!("CARGO_PKG_VERSION"))?;
    errors::register(module)?;
    module.add_class::<PyParsed>()?;
    module.add_class::<PyDiagnostic>()?;
    module.add_class::<PySeverity>()?;
    module.add_class::<PyConversion>()?;
    module.add_class::<PyReportEntry>()?;
    module.add_class::<PyConversionOptions>()?;
    module.add_class::<PyRenaming>()?;
    module.add_class::<PyDynamics>()?;
    module.add_class::<PyModelFormat>()?;
    logical::register(module)?;
    aeon::register(module)?;
    bma::register(module)?;
    bnet::register(module)?;
    booleannet::register(module)?;
    ginsim::register(module)?;
    maboss::register(module)?;
    sbml::register(module)?;
    tabular_qual::register(module)
}
