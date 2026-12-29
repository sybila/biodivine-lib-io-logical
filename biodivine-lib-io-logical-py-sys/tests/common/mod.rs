//! The helper for tests that are written in Python.

use pyo3::prelude::*;
use pyo3::types::PyDict;
use std::ffi::CString;

/// Runs a Python script. The variables `io`, `bma` and `sbml` are the modules of this crate and
/// of the wrappers for BMA and SBML. The function `fails` calls a function, checks the exact class of its exception, and
/// returns the exception.
pub fn run(script: &str) {
    let prelude = r#"
def fails(kind, function, *args, **kwargs):
    try:
        result = function(*args, **kwargs)
    except Exception as error:
        assert type(error) is kind, repr(error)
        return error
    raise AssertionError(f"expected {kind}, got {result!r}")
"#;
    Python::attach(|py| {
        let run = || -> PyResult<()> {
            let globals = PyDict::new(py);
            let io = PyModule::new(py, "io_logical")?;
            biodivine_lib_io_logical_py_sys::register(&io)?;
            globals.set_item("io", io)?;
            let bma = PyModule::new(py, "io_bma")?;
            biodivine_lib_io_bma_py_sys::register(&bma)?;
            globals.set_item("bma", bma)?;
            let sbml = PyModule::new(py, "sbml")?;
            biodivine_lib_sbml_sys::register(&sbml)?;
            globals.set_item("sbml", sbml)?;
            py.run(&CString::new(prelude)?, Some(&globals), None)?;
            py.run(&CString::new(script)?, Some(&globals), None)
        };
        run().unwrap_or_else(|error| {
            error.print(py);
            panic!("the script failed");
        });
    });
}
