//! The `_sys` layer of the Biodivine model I/O bindings: a thin PyO3 mirror of
//! [`biodivine-lib-io-logical`](https://docs.rs/biodivine-lib-io-logical) and of the format
//! crates it converts through, one Python class or function per Rust item, delegating without
//! adding behaviour.
//!
//! # Where this layer sits
//!
//! A model reaches Python through four layers, and this crate is the second one:
//!
//! ```text
//! biodivine-lib-io-*         the Rust libraries (no PyO3 anywhere, by design)
//! this crate                 one Python class/function per Rust item
//! biodivine-sys              the native extension of the Biodivine Python bindings: links every
//!                            `_sys` crate into one module and calls [`register`] to fill its
//!                            `biodivine_sys.io_logical` submodule
//! biodivine                  the pure-Python package; `biodivine.io_logical` adds the Pythonic
//!                            API on top
//! ```
//!
//! The last two layers live in the `biodivine-py` repository. This crate is not a Python
//! extension on its own: it is a library of `#[pyclass]` types that the aggregate extension links
//! in. Because every `_sys` crate ends up in the same native module, the SBML converter here takes
//! and returns the SBML wrapper crate's `Sbml` class: Python sees one SBML document class, made by
//! `biodivine-lib-sbml-py-sys`, and passes it to the converter and back.
//!
//! # The rules this layer follows
//!
//! * **No policy.** A binding does what the Rust method does, with the same name (in `snake_case`)
//!   and the same arguments. Three shapes differ, and each is documented where it appears:
//!   * a *newtype over a string or an integer* (`VariableName`, `Level`, `Position`) becomes a
//!     Python `str`/`int`, validated where the Rust constructor validates it;
//!   * an *expression tree* (the shared `biodivine-lib-io-core` expression) becomes a Python
//!     `str`: a getter prints the tree with the format's own printer, and a setter parses the text
//!     with the format crate's own dialect (each format crate publishes its dialect for exactly
//!     this);
//!   * a *nested structure this layer does not mirror item for item* (the deep sheets of
//!     TabularQual, the graph internals of GINsim, …) is exposed by the model class through
//!     inspection accessors; the file format itself is always fully available through reading and
//!     writing (`str(model)` is the file format), so nothing is unreachable, only not typed.
//! * **No panics cross the boundary.** Every fallible Rust call becomes a Python exception; the
//!   mapping is in the exception module of the crate, and the exception classes carry data
//!   (diagnostics, report entries)
//!   beyond their message.
//! * **Long operations release the GIL.** Parsing, reading, writing and converting run with the
//!   GIL released (`Python::detach`); the GIL policy is the table below.
//!
//! # GIL policy
//!
//! Every entry point that parses, reads, writes or converts a model — the `parse`, `read_*`,
//! `write_*`, `to_*_logical` and `from_*_logical` functions — releases the GIL around the Rust
//! call. Everything else (accessors, editing, report inspection) holds the GIL: it is a bounded
//! read or write of already parsed data.
//!
//! # Features
//!
//! The crate has one feature per format, mirroring the features of
//! `biodivine-lib-io-logical` one for one: a format wrapper exists exactly when its converter
//! exists. `default` is `aeon`, `bnet` and `booleannet`; `tabular-qual`, `xlsx`, `ginsim`,
//! `maboss`, `sbml` and `bma` are opt-in.
#![deny(rustdoc::broken_intra_doc_links, rustdoc::private_intra_doc_links)]
// With no format feature at all, the crate holds only the common model, the exceptions and the
// detection; the shared parse/conversion helpers then have no caller in the crate. The allow is
// scoped to exactly that build, so any format feature turns the lint back on.
#![cfg_attr(
    not(any(
        feature = "aeon",
        feature = "bnet",
        feature = "booleannet",
        feature = "tabular-qual",
        feature = "ginsim",
        feature = "maboss",
        feature = "sbml",
        feature = "bma"
    )),
    allow(dead_code)
)]

mod conversion;
mod diagnostics;
mod errors;
mod format;
mod logical;

#[cfg(feature = "aeon")]
mod aeon;
#[cfg(feature = "bma")]
mod bma;
#[cfg(feature = "bnet")]
mod bnet;
#[cfg(feature = "booleannet")]
mod booleannet;
#[cfg(feature = "ginsim")]
mod ginsim;
#[cfg(feature = "maboss")]
mod maboss;
#[cfg(feature = "sbml")]
mod sbml;
#[cfg(feature = "tabular-qual")]
mod tabular_qual;

use pyo3::prelude::*;
use pyo3::types::PyModule;

#[cfg(feature = "bma")]
pub use crate::bma::PyBmaImportOptions;
pub use crate::conversion::{
    PyConversion, PyConversionOptions, PyConversionReport, PyDynamics, PyInputHandling,
    PyNameChange, PyNameRewriting, PyRenaming, PyReportEntry,
};
pub use crate::diagnostics::{PyDiagnostic, PyParsed, PySeverity};
pub use crate::errors::{PyConversionError, PyFormatError, PyIoLogicalError, PyParseError};
// The error mapping, for the Rust bridge: the aggregate extension converts a wrapped BMA model to
// the common model and back, and maps the conversion errors through the same function.
pub use crate::errors::conversion_error_to_pyerr;
pub use crate::format::PyModelFormat;
pub use crate::logical::{
    PyAnnotation, PyAnnotations, PyComparisonOperator, PyCondition, PyEssentiality, PyLogicalModel,
    PyPerson, PyRegulation, PySign, PyTerm, PyUpdateFunction, PyValidationIssue,
    PyValidationReport, PyVariable,
};

/// Adds every class, exception and function of the bindings to `module`.
///
/// The aggregate extension (`biodivine-sys`) creates the `biodivine_sys.io_logical` submodule and
/// calls this function on it; the module path is also the one every class of this crate declares,
/// so the classes and the module agree on where they live.
///
/// # Errors
///
/// Fails with the Python exception raised by the interpreter when an attribute cannot be added to
/// `module`.
pub fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add("__doc__", crate_docs::DOC)?;
    // The version of the library the wrappers wrap, as every submodule of the extension reports.
    module.add("__version__", env!("CARGO_PKG_VERSION"))?;
    errors::register(module)?;

    // The diagnostics, parse results and conversions, which every format shares.
    module.add_class::<PyDiagnostic>()?;
    module.add_class::<PySeverity>()?;
    module.add_class::<PyParsed>()?;
    module.add_class::<PyConversion>()?;
    module.add_class::<PyConversionReport>()?;
    module.add_class::<PyReportEntry>()?;
    module.add_class::<PyConversionOptions>()?;
    module.add_class::<PyRenaming>()?;
    module.add_class::<PyDynamics>()?;
    module.add_class::<PyInputHandling>()?;

    // The common intermediate model.
    module.add_class::<PyLogicalModel>()?;
    module.add_class::<PyVariable>()?;
    module.add_class::<PyRegulation>()?;
    module.add_class::<PyUpdateFunction>()?;
    module.add_class::<PyTerm>()?;
    module.add_class::<PyCondition>()?;
    module.add_class::<PyComparisonOperator>()?;
    module.add_class::<PySign>()?;
    module.add_class::<PyEssentiality>()?;
    module.add_class::<PyAnnotations>()?;
    module.add_class::<PyAnnotation>()?;
    module.add_class::<PyPerson>()?;
    module.add_class::<PyNameChange>()?;
    module.add_class::<PyNameRewriting>()?;
    module.add_class::<PyValidationIssue>()?;
    module.add_class::<PyValidationReport>()?;

    // The format detection.
    module.add_class::<PyModelFormat>()?;

    // One block per format: the model classes and the two converter functions (plus, for BMA,
    // the import options and the `to_logical_with` entry point).
    #[cfg(feature = "aeon")]
    aeon::register(module)?;
    #[cfg(feature = "bnet")]
    bnet::register(module)?;
    #[cfg(feature = "booleannet")]
    booleannet::register(module)?;
    #[cfg(feature = "tabular-qual")]
    tabular_qual::register(module)?;
    #[cfg(feature = "ginsim")]
    ginsim::register(module)?;
    #[cfg(feature = "maboss")]
    maboss::register(module)?;
    #[cfg(feature = "sbml")]
    sbml::register(module)?;
    #[cfg(feature = "bma")]
    bma::register(module)?;

    // `__all__` is derived from the module itself, after every registration, so a name added to
    // the module cannot be forgotten here.
    let mut names: Vec<String> = module
        .dict()
        .iter()
        .filter_map(|(key, _)| key.extract().ok())
        .filter(|name: &String| !name.starts_with('_') || name == "__version__")
        .collect();
    names.sort();
    module.setattr("__all__", names)?;
    Ok(())
}

/// The module documentation as a string, kept apart so [`register`] stays readable.
mod crate_docs {
    /// See the crate documentation.
    pub const DOC: &str = include_str!(concat!("../README.md"));
}
