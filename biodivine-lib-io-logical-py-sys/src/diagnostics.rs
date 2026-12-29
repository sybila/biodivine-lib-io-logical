//! The results of parsing: [`PyParsed`], [`PyDiagnostic`] and [`PySeverity`].

use crate::convert::{repr, wrap_all};
use crate::errors::parse_error;
use crate::macros::{class, enumeration};
use biodivine_lib_io_core::{Diagnostic, ParseError, Parsed, Severity};
use pyo3::PyClass;
use pyo3::prelude::*;

enumeration! {
    /// How serious a problem is.
    "Severity", PySeverity(Severity) {
        /// The problem makes the input or the model invalid.
        Error,
        /// The input or the model can be used, but it is probably not what was intended.
        Warning,
        /// This is not a problem, but it says more about the result, for example that a property could
        /// not be decided.
        Info,
    }
}

class! {
    /// A problem in a file or in an expression.
    frozen "Diagnostic", PyDiagnostic(Diagnostic);
    repr |it| repr("Diagnostic", it);
    properties {
        /// A stable identifier of the kind of the problem, such as `missing-header`.
        code: &str;
        severity: PySeverity;
        /// What is wrong, and what was expected.
        message: &str;
        /// The line of the problem. The first line has the number 1.
        line: usize = |it| it.position().line();
        /// The column of the problem, in characters. The first column has the number 1.
        column: usize = |it| it.position().column();
        /// The start of the problem in the input, in bytes of its UTF-8 encoding.
        span_start: usize = |it| it.span().start();
        /// The end of the problem in the input, in bytes of its UTF-8 encoding.
        span_end: usize = |it| it.span().end();
    }

    fn __str__(&self) -> String {
        self.inner.to_string()
    }
}

/// The result of reading a file: the model, and the warnings about the file.
#[pyclass(module = "biodivine_sys.io_logical", name = "Parsed", frozen)]
#[derive(Debug)]
pub struct PyParsed {
    /// The model. This is always the same object, and not a copy.
    #[pyo3(get)]
    value: Py<PyAny>,
    /// The warnings, in the order of the file. Each is a `Diagnostic`.
    #[pyo3(get)]
    warnings: Vec<PyDiagnostic>,
}

/// Creates the Python result of reading a file, where `P` is the class of the model.
pub(crate) fn parsed<T, P>(result: Result<Parsed<T>, ParseError>) -> PyResult<PyParsed>
where
    P: From<T> + PyClass + Into<PyClassInitializer<P>>,
{
    let parsed = result.map_err(parse_error)?;
    let warnings = wrap_all(parsed.warnings());
    let value = Python::attach(|py| Py::new(py, P::from(parsed.into_value())))?.into_any();
    Ok(PyParsed { value, warnings })
}
