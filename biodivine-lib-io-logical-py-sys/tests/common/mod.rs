//! Shared test helpers: the module tree the aggregate extension builds, in miniature.
//!
//! The tests register the wrapper crates into `biodivine_sys` submodules exactly as the native
//! extension does, so the Python-level identity of a class (one class per Rust item, shared
//! across the `_sys` crates) is what the tests exercise.

#![allow(dead_code)] // not every test file uses every helper

use pyo3::prelude::*;
use pyo3::types::PyModule;

/// The `biodivine_sys.io_logical` submodule, filled by this crate's `register`.
pub fn io_module(py: Python<'_>) -> Bound<'_, PyModule> {
    let module = PyModule::new(py, "biodivine_sys.io_logical").expect("the module can be created");
    biodivine_lib_io_logical_py_sys::register(&module).expect("register fills the module");
    module
}

/// The `biodivine_sys.sbml` submodule, filled by the SBML wrapper's `register`.
#[cfg(feature = "sbml")]
pub fn sbml_module(py: Python<'_>) -> Bound<'_, PyModule> {
    let module = PyModule::new(py, "biodivine_sys.sbml").expect("the module can be created");
    biodivine_lib_sbml_sys::register(&module).expect("register fills the module");
    module
}

/// Runs `code` with both submodules bound as `io` and `sbml` in the namespace.
#[cfg(feature = "sbml")]
pub fn run_both(py: Python<'_>, code: &str) -> PyResult<()> {
    let io = io_module(py);
    let sbml = sbml_module(py);
    let globals = pyo3::types::PyDict::new(py);
    globals.set_item("io", io)?;
    globals.set_item("sbml", sbml)?;
    py.run(
        &std::ffi::CString::new(code).expect("the test code holds no NUL"),
        Some(&globals),
        None,
    )
}
