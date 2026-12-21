//! The diagnostics of the shared expression and parse layers: [`PyDiagnostic`], the severity
//! enum, and [`PyParsed`], the Python shape of the crates' `Parsed<T>` result.

use biodivine_lib_io_core::Diagnostic;
use pyo3::Py;
use pyo3::prelude::*;
use pyo3::types::PyAny;

/// One problem a parser found, at the position it found it.
///
/// The mirror of `biodivine_lib_io_core::Diagnostic`: `code` is the stable kebab-case code,
/// `message` says what is wrong, `line` and `column` are 1-based positions in the parsed text,
/// and `severity` is `"error"` or `"warning"`. The attributes are read-only; a diagnostic is
/// built by the parser, never by a caller.
#[pyclass(
    module = "biodivine_sys.io_logical",
    frozen,
    from_py_object,
    name = "Diagnostic"
)]
#[derive(Debug, Clone)]
pub struct PyDiagnostic {
    code: String,
    severity: PySeverity,
    message: String,
    line: usize,
    column: usize,
    span_start: usize,
    span_end: usize,
}

impl From<&Diagnostic> for PyDiagnostic {
    fn from(value: &Diagnostic) -> Self {
        let position = value.position();
        PyDiagnostic {
            code: value.code().to_owned(),
            severity: PySeverity::from(value.severity()),
            message: value.message().to_owned(),
            line: position.line(),
            column: position.column(),
            span_start: value.span().start(),
            span_end: value.span().end(),
        }
    }
}

#[pymethods]
impl PyDiagnostic {
    /// The stable kebab-case code of the diagnostic.
    #[getter]
    fn code(&self) -> &str {
        &self.code
    }

    /// `"error"` or `"warning"`.
    #[getter]
    fn severity(&self) -> PySeverity {
        self.severity
    }

    /// What is wrong, in one sentence.
    #[getter]
    fn message(&self) -> &str {
        &self.message
    }

    /// The 1-based line the diagnostic starts at.
    #[getter]
    fn line(&self) -> usize {
        self.line
    }

    /// The 1-based column the diagnostic starts at.
    #[getter]
    fn column(&self) -> usize {
        self.column
    }

    /// The byte offset the diagnostic starts at, in the parsed text.
    #[getter]
    fn span_start(&self) -> usize {
        self.span_start
    }

    /// The byte offset the diagnostic ends at, in the parsed text.
    #[getter]
    fn span_end(&self) -> usize {
        self.span_end
    }
}

impl std::fmt::Display for PyDiagnostic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} at {}:{}: {}",
            self.code, self.line, self.column, self.message
        )
    }
}

/// Builds the Python list of diagnostics, in order.
pub(crate) fn diagnostics_to_list(diagnostics: &[Diagnostic]) -> Vec<PyDiagnostic> {
    diagnostics.iter().map(PyDiagnostic::from).collect()
}

/// The severity of a diagnostic: `"error"` or `"warning"`.
///
/// The mirror of `biodivine_lib_io_core::Severity`. A simple enum: the variants are the two the
/// Rust type has.
#[pyclass(
    module = "biodivine_sys.io_logical",
    eq,
    eq_int,
    frozen,
    from_py_object,
    name = "Severity"
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PySeverity {
    /// The problem is an error: the input did not parse.
    Error,
    /// The problem is a warning: the input parsed, with something a reader should know.
    Warning,
}

impl From<biodivine_lib_io_core::Severity> for PySeverity {
    fn from(value: biodivine_lib_io_core::Severity) -> Self {
        match value {
            biodivine_lib_io_core::Severity::Error => PySeverity::Error,
            biodivine_lib_io_core::Severity::Warning => PySeverity::Warning,
        }
    }
}

/// The result of a parse: the parsed value and the warnings it was parsed with.
///
/// The mirror of `biodivine_lib_io_core::Parsed<T>`. A failed parse is not this class: it is the
/// [`ParseError`](crate::PyParseError) exception, which carries every diagnostic. `value` is the
/// format model the parse produced (one of the format classes of this module); `warnings` holds
/// the diagnostics of severity warning.
#[pyclass(module = "biodivine_sys.io_logical", frozen, name = "Parsed")]
#[derive(Debug)]
pub struct PyParsed {
    value: Py<PyAny>,
    warnings: Vec<PyDiagnostic>,
}

impl PyParsed {
    /// Wraps a parsed value (already in its Python class) and the warnings of the parse.
    pub(crate) fn new(py: Python<'_>, value: Py<PyAny>, warnings: &[Diagnostic]) -> Self {
        let _ = py;
        PyParsed {
            value,
            warnings: diagnostics_to_list(warnings),
        }
    }
}

#[pymethods]
impl PyParsed {
    /// The parsed model.
    #[getter]
    fn value(&self, py: Python<'_>) -> Py<PyAny> {
        self.value.clone_ref(py)
    }

    /// The warnings the parse produced, in the order they were found.
    #[getter]
    fn warnings(&self) -> Vec<PyDiagnostic> {
        self.warnings.clone()
    }
}
