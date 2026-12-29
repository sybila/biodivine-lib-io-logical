//! The recognition of file formats: [`PyModelFormat`].

use crate::macros::enumeration;
use biodivine_lib_io_logical::ModelFormat;
use pyo3::prelude::*;
use std::path::PathBuf;

enumeration! {
    /// A file format of logical models.
    ///
    /// The static methods recognize the format of a file. They only look at typical parts of the
    /// content, so the file can still have errors.
    non_exhaustive "ModelFormat", PyModelFormat(ModelFormat) {
        /// The `.aeon` format.
        Aeon,
        /// The `.bnet` format.
        Bnet,
        /// The BooleanNet format.
        BooleanNet,
        /// The network of a MaBoSS model (`.bnd`).
        MaBoSS,
        /// The TabularQual format (`.xlsx` or `.csv`).
        TabularQual,
        /// The GINsim format (`.zginml` or `.ginml`).
        Ginsim,
        /// SBML (`.sbml` or `.xml`).
        Sbml,
        /// The format of BioModelAnalyzer (`.bma.json`, or XML).
        Bma,
    }
}

#[pymethods]
impl PyModelFormat {
    /// Recognizes a format by the content of the file (`bytes`), and by its path when the content
    /// does not say anything.
    #[staticmethod]
    fn detect(path: PathBuf, content: &[u8]) -> PyResult<Option<Self>> {
        wrap(ModelFormat::detect(path, content))
    }

    /// Recognizes a format by the name of the file.
    #[staticmethod]
    fn from_path(path: PathBuf) -> PyResult<Option<Self>> {
        wrap(ModelFormat::from_path(path))
    }

    /// Recognizes a format by the content of the file (`bytes`).
    #[staticmethod]
    fn from_content(content: &[u8]) -> PyResult<Option<Self>> {
        wrap(ModelFormat::from_content(content))
    }
}

fn wrap(format: Option<ModelFormat>) -> PyResult<Option<PyModelFormat>> {
    format.map(PyModelFormat::try_from).transpose()
}
