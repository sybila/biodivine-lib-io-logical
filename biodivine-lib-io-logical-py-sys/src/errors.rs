//! The Python exception hierarchy of the bindings, and the mapping from the Rust errors.
//!
//! | Rust | Python | carries |
//! | --- | --- | --- |
//! | `biodivine_lib_io_core::ParseError` | `ParseError` | `diagnostics`: one [`PyDiagnostic`] per problem, each with `code`, `message`, `line` and `column` |
//! | `biodivine_lib_io_logical::ConversionError` | `ConversionError` | `entries`: one [`PyReportEntry`] per problem, each with `code`, `variable` and `message` |
//! | every other typed error (the editing, reading and writing errors of the crates, `io::Error`) | `FormatError` | the message of the Rust error |
//!
//! Every class derives from `IoLogicalError`, which derives from `Exception`: a caller that wants
//! all failures of the library catches `IoLogicalError`; a caller that wants the diagnostics
//! catches `ParseError`.
//!
//! The parse errors of every format crate are the same type — the crates share
//! `biodivine_lib_io_core`'s `ParseError` — and one `ParseError` class covers them all. The other
//! errors keep their Rust type in the message; the mapping deliberately stays one class wide,
//! because these errors carry no structure beyond their message that a caller could act on.

use pyo3::create_exception;
use pyo3::exceptions::PyException;
use pyo3::prelude::*;
use pyo3::types::PyModule;

use crate::conversion::PyReportEntry;

create_exception!(
    biodivine_sys.io_logical,
    IoLogicalError,
    PyException,
    "Base class of every error the model I/O bindings raise."
);
create_exception!(
    biodivine_sys.io_logical,
    ParseError,
    IoLogicalError,
    "A file could not be parsed. The exception carries `diagnostics`: a list of objects with \
     `code` (a stable kebab-case code), `message`, `line` and `column` (1-based, or `None` when \
     the problem has no position), and `severity` (`\"error\"` or `\"warning\"`)."
);
create_exception!(
    biodivine_sys.io_logical,
    ConversionError,
    IoLogicalError,
    "A conversion failed. The exception carries `entries`: a list of objects with `code` (a \
     stable kebab-case code), `variable` (the affected variable, or `None`) and `message`."
);
create_exception!(
    biodivine_sys.io_logical,
    FormatError,
    IoLogicalError,
    "An editing, reading or writing operation failed: a name was rejected, a file could not be \
     read or written, or a model was edited into an invalid state. The message is the Rust \
     error's own."
);

/// Builds the `ParseError` exception for a Rust parse error, with every diagnostic as its
/// `diagnostics` attribute.
///
/// # Panics
///
/// Does not panic: building the attribute list fails only if the interpreter is gone, which
/// cannot happen while `py` is alive.
pub(crate) fn parse_error_to_pyerr(
    py: Python<'_>,
    error: &biodivine_lib_io_core::ParseError,
) -> PyErr {
    let diagnostics = crate::diagnostics::diagnostics_to_list(error.diagnostics());
    let err = ParseError::new_err(error.to_string());
    // `PyErr::value` is always present for an exception built from a class.
    let value = err.value(py);
    let _ = value.setattr("diagnostics", diagnostics);
    err
}

/// Builds the `ConversionError` exception for a Rust conversion error, with every entry as its
/// `entries` attribute.
///
/// The Rust bridge: code in another crate that converts a model (the aggregate extension's
/// conversions between the BMA wrapper and the common model) maps its errors through it.
pub fn conversion_error_to_pyerr(
    py: Python<'_>,
    error: &biodivine_lib_io_logical::ConversionError,
) -> PyErr {
    use pyo3::types::PyList;

    let entries: Vec<PyReportEntry> = error.entries().iter().map(PyReportEntry::from).collect();
    let err = ConversionError::new_err(error.to_string());
    let value = err.value(py);
    let list = PyList::empty(py);
    for entry in entries {
        let _ = list.append(entry);
    }
    let _ = value.setattr("entries", list);
    err
}

/// Adds every exception class of the hierarchy to `module`, under its Python name.
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    let py = module.py();
    module.add("IoLogicalError", py.get_type::<IoLogicalError>())?;
    module.add("ParseError", py.get_type::<ParseError>())?;
    module.add("ConversionError", py.get_type::<ConversionError>())?;
    module.add("FormatError", py.get_type::<FormatError>())?;
    Ok(())
}

/// Maps any error with a `Display` implementation to `FormatError`.
pub(crate) fn format_error(error: impl std::fmt::Display) -> PyErr {
    FormatError::new_err(error.to_string())
}

/// The result type the wrappers of this module return.
pub(crate) type Result<T> = std::result::Result<T, PyErr>;

// The `Py` names the rest of the crate uses, for the classes `create_exception!` builds under
// their Python names.
pub use ConversionError as PyConversionError;
pub use FormatError as PyFormatError;
pub use IoLogicalError as PyIoLogicalError;
pub use ParseError as PyParseError;
