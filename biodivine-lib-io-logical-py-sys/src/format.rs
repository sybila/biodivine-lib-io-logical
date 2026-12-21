//! The format detection: [`PyModelFormat`], the mirror of
//! `biodivine_lib_io_logical::ModelFormat`.

use std::path::Path;

use biodivine_lib_io_logical::ModelFormat;
use pyo3::prelude::*;

/// A logical model format: which of the file formats a model is in.
///
/// The mirror of `biodivine_lib_io_logical::ModelFormat`: every format of the library has a
/// variant, and `kind` is the format's name (`"aeon"`, `"bnet"`, `"booleannet"`,
/// `"tabular-qual"`, `"ginsim"`, `"maboss"`, `"sbml"`, `"bma"`). Build one only through the
/// static constructors, which are the Rust type's own.
#[pyclass(
    module = "biodivine_sys.io_logical",
    frozen,
    from_py_object,
    name = "ModelFormat"
)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PyModelFormat {
    inner: ModelFormat,
}

impl From<ModelFormat> for PyModelFormat {
    fn from(value: ModelFormat) -> Self {
        PyModelFormat { inner: value }
    }
}

#[pymethods]
impl PyModelFormat {
    /// The format the file extension suggests, or `None`. This is only a hint: [`detect`](Self::detect)
    /// prefers the content, because the extension alone can be wrong or missing.
    ///
    /// `path` is a path-like object: a `str`, a `bytes`, or anything `os.fspath` accepts.
    #[staticmethod]
    fn from_path(path: &Bound<'_, PyAny>) -> PyResult<Option<PyModelFormat>> {
        let path = path_string(path)?;
        Ok(ModelFormat::from_path(Path::new(&path)).map(PyModelFormat::from))
    }

    /// The format the text is, or `None`.
    #[staticmethod]
    fn from_content(text: &str) -> Option<PyModelFormat> {
        ModelFormat::from_content(text).map(PyModelFormat::from)
    }

    /// The format the bytes are, or `None`: the zip containers (a GINsim archive, an XLSX
    /// workbook) by their signature and entry names, every text format by its content read as
    /// UTF-8.
    #[staticmethod]
    fn from_bytes(data: &[u8]) -> Option<PyModelFormat> {
        ModelFormat::from_bytes(data).map(PyModelFormat::from)
    }

    /// The format of a file with this extension (when there is one) and this content: the content
    /// decides when it speaks, the extension is the fallback.
    #[staticmethod]
    fn detect(path: Option<&Bound<'_, PyAny>>, text: &str) -> PyResult<Option<PyModelFormat>> {
        let path = path.map(path_string).transpose()?;
        Ok(ModelFormat::detect(path.as_deref().map(Path::new), text).map(PyModelFormat::from))
    }

    /// The format of a file with this extension (when there is one) and these bytes: the content
    /// decides when it speaks, the extension is the fallback. Use this for files whose content
    /// may be binary (a `.zginml` archive, an XLSX workbook), which [`detect`](Self::detect)
    /// cannot take as text.
    #[staticmethod]
    fn detect_bytes(
        path: Option<&Bound<'_, PyAny>>,
        data: &[u8],
    ) -> PyResult<Option<PyModelFormat>> {
        let path = path.map(path_string).transpose()?;
        Ok(
            ModelFormat::detect_bytes(path.as_deref().map(Path::new), data)
                .map(PyModelFormat::from),
        )
    }

    /// The name of the format.
    #[getter]
    fn kind(&self) -> &'static str {
        match self.inner {
            ModelFormat::Aeon => "aeon",
            ModelFormat::Bnet => "bnet",
            ModelFormat::Booleannet => "booleannet",
            ModelFormat::TabularQual => "tabular-qual",
            ModelFormat::Ginsim => "ginsim",
            ModelFormat::MaBoSS => "maboss",
            ModelFormat::Sbml => "sbml",
            ModelFormat::Bma => "bma",
            // The enum is `#[non_exhaustive]`: a format whose detection arrives later reports
            // as unknown until this match grows with it.
            _ => "unknown",
        }
    }
}

/// Extracts a path-like argument as a string.
pub(crate) fn path_string(path: &Bound<'_, PyAny>) -> PyResult<String> {
    path.extract::<std::path::PathBuf>()
        .map(|path| path.to_string_lossy().into_owned())
}
