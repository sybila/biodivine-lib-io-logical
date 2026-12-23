//! The Python exceptions, and how the errors of the Rust libraries are mapped to them.
//!
//! | exception | reason | data |
//! | --- | --- | --- |
//! | [`ParseError`] | a file or an expression is not valid | `diagnostics`: a list of `Diagnostic` objects |
//! | [`ConversionError`] | a model cannot be converted | `reasons`: a list of `ReportEntry` objects |
//! | [`ModelError`] | a change or a new object is not valid | |
//! | [`DerivationError`] | the functions of a MaBoSS network cannot be computed | `node` and `attribute`: names, or `None` |
//! | [`EvaluationError`] | a MaBoSS expression has no value | |
//!
//! All of them are subclasses of [`IoLogicalError`]. The bindings also use exceptions of Python: an
//! `OSError` when a file cannot be read or written, an `IndexError` when a position does not exist,
//! and a `KeyboardInterrupt` when Ctrl+C stops a long operation.

use crate::conversion::PyReportEntry;
use crate::convert::wrap_all;
use crate::diagnostics::PyDiagnostic;
use biodivine_lib_io_maboss::DerivationError as RustDerivationError;
use pyo3::create_exception;
use pyo3::exceptions::{PyException, PyIndexError};
use pyo3::prelude::*;
use std::fmt::Display;

create_exception!(
    biodivine_sys.io_logical,
    IoLogicalError,
    PyException,
    "The base class of all errors of this module."
);
create_exception!(
    biodivine_sys.io_logical,
    ParseError,
    IoLogicalError,
    "A file or an expression is not valid. The attribute `diagnostics` is a list of all problems \
     that were found. Each is a `Diagnostic`."
);
create_exception!(
    biodivine_sys.io_logical,
    ConversionError,
    IoLogicalError,
    "A model cannot be converted. The attribute `reasons` is a list of all reasons that were \
     found. Each is a `ReportEntry`."
);
create_exception!(
    biodivine_sys.io_logical,
    ModelError,
    IoLogicalError,
    "A change of a model or a new object is not valid, for example because of its name."
);
create_exception!(
    biodivine_sys.io_logical,
    DerivationError,
    IoLogicalError,
    "The Boolean functions or the parameters of a MaBoSS model cannot be computed. The attributes \
     `node` and `attribute` are the names of the part with the problem, or `None`."
);
create_exception!(
    biodivine_sys.io_logical,
    EvaluationError,
    IoLogicalError,
    "The value of a MaBoSS expression cannot be computed."
);

/// Adds an attribute to an exception.
fn with_data<'py>(
    py: Python<'py>,
    error: PyErr,
    name: &str,
    data: impl IntoPyObject<'py>,
) -> PyErr {
    match error.value(py).setattr(name, data) {
        Ok(()) => error,
        Err(problem) => problem,
    }
}

pub(crate) fn parse_error(error: biodivine_lib_io_core::ParseError) -> PyErr {
    let diagnostics: Vec<PyDiagnostic> = wrap_all(error.diagnostics());
    let exception = ParseError::new_err(error.to_string());
    Python::attach(|py| with_data(py, exception, "diagnostics", diagnostics))
}

pub(crate) fn conversion_error(error: biodivine_lib_io_logical::ConversionError) -> PyErr {
    let reasons: Vec<PyReportEntry> = wrap_all(error.reasons());
    let exception = ConversionError::new_err(error.to_string());
    Python::attach(|py| with_data(py, exception, "reasons", reasons))
}

pub(crate) fn derivation_error(error: RustDerivationError) -> PyErr {
    let (node, attribute) = match &error {
        RustDerivationError::MissingParameter {
            node, attribute, ..
        }
        | RustDerivationError::UnknownReference {
            node, attribute, ..
        }
        | RustDerivationError::ReferenceCycle {
            node, attribute, ..
        }
        | RustDerivationError::UnknownNode {
            node, attribute, ..
        }
        | RustDerivationError::Evaluation {
            node, attribute, ..
        }
        | RustDerivationError::InvalidRate {
            node, attribute, ..
        } => (Some(node), Some(attribute)),
        RustDerivationError::FunctionTooLarge { node }
        | RustDerivationError::DuplicateNode { name: node } => (Some(node), None),
        _ => (None, None),
    };
    let exception = DerivationError::new_err(error.to_string());
    Python::attach(|py| {
        let exception = with_data(py, exception, "node", node);
        with_data(py, exception, "attribute", attribute)
    })
}

/// The errors of all libraries that say why a change or a new object is not valid.
pub(crate) fn model_error(error: impl Display) -> PyErr {
    ModelError::new_err(error.to_string())
}

pub(crate) fn evaluation_error(error: biodivine_lib_io_maboss::EvaluationError) -> PyErr {
    EvaluationError::new_err(error.to_string())
}

/// The object that was removed from the given position, or an `IndexError` when the position does
/// not exist.
pub(crate) fn at_index<T, P: From<T>>(object: Option<T>, index: usize) -> PyResult<P> {
    let error = || PyIndexError::new_err(format!("there is nothing at the position {index}"));
    object.map(P::from).ok_or_else(error)
}

/// Adds the exceptions to the Python module.
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    let py = module.py();
    module.add("IoLogicalError", py.get_type::<IoLogicalError>())?;
    module.add("ParseError", py.get_type::<ParseError>())?;
    module.add("ConversionError", py.get_type::<ConversionError>())?;
    module.add("ModelError", py.get_type::<ModelError>())?;
    module.add("DerivationError", py.get_type::<DerivationError>())?;
    module.add("EvaluationError", py.get_type::<EvaluationError>())
}
