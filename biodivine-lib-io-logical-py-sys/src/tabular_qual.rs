//! The TabularQual format: [`PyTabularQualModel`], its read options and the two converter
//! functions.
//!
//! The deep sheet types (the species rows, the transition rules, the interactions) are not
//! mirrored item for item: the model class exposes the sheets by name and kind, and the file
//! format itself — the CSV text of every sheet — through reading and writing (`str(model)` is
//! the text form). Editing a sheet row by row is the Python package's business (it can build the
//! text and read it back); what this layer guarantees is that nothing the format holds is
//! unreachable.

use biodivine_lib_io_tabular_qual::{ReadOptions, Sheet, TabularQualModel};
use pyo3::prelude::*;
use pyo3::types::PyModule;

use crate::conversion::{PyConversion, PyConversionOptions};
use crate::diagnostics::PyParsed;
use crate::errors::{Result, format_error, parse_error_to_pyerr};
use crate::format::path_string;
use crate::logical::PyLogicalModel;

/// Maps a reading error of the crate: a parse problem keeps its diagnostics, an I/O problem
/// becomes a [`FormatError`](crate::PyFormatError).
fn read_error_to_pyerr(py: Python<'_>, error: biodivine_lib_io_tabular_qual::ReadError) -> PyErr {
    use biodivine_lib_io_tabular_qual::ReadError;
    match error {
        ReadError::Parse(parse) => parse_error_to_pyerr(py, &parse),
        other => format_error(other),
    }
}

/// The resource limits a reading applies, so that a file never costs memory or work out of
/// proportion to what the format holds.
///
/// The mirror of `biodivine_lib_io_tabular_qual::ReadOptions`. The `with_*` methods return the
/// new options; a reading that crosses a limit fails with the diagnostic the crate names
/// (`too-many-rows`, `part-too-large`, `too-many-sheets`, `worksheet-too-large`).
#[pyclass(
    module = "biodivine_sys.io_logical",
    from_py_object,
    name = "TqReadOptions"
)]
#[derive(Debug, Clone)]
pub struct PyTqReadOptions {
    inner: ReadOptions,
}

#[pymethods]
impl PyTqReadOptions {
    /// The default limits.
    #[new]
    fn new() -> Self {
        PyTqReadOptions {
            inner: ReadOptions::new(),
        }
    }

    /// The limit on the rows of one sheet.
    #[getter]
    fn max_rows_per_sheet(&self) -> usize {
        self.inner.max_rows_per_sheet()
    }

    /// The limit on the bytes of one CSV part.
    #[getter]
    fn max_part_bytes(&self) -> usize {
        self.inner.max_part_bytes()
    }

    /// The limit on the number of sheets.
    #[getter]
    fn max_sheets(&self) -> usize {
        self.inner.max_sheets()
    }

    /// The limit on the cells of one worksheet of a workbook.
    #[getter]
    fn max_worksheet_cells(&self) -> usize {
        self.inner.max_worksheet_cells()
    }

    /// The options with the row limit set.
    fn with_max_rows_per_sheet(&self, limit: usize) -> Self {
        PyTqReadOptions {
            inner: self.inner.clone().with_max_rows_per_sheet(limit),
        }
    }

    /// The options with the part-size limit set.
    fn with_max_part_bytes(&self, limit: usize) -> Self {
        PyTqReadOptions {
            inner: self.inner.clone().with_max_part_bytes(limit),
        }
    }

    /// The options with the sheet-count limit set.
    fn with_max_sheets(&self, limit: usize) -> Self {
        PyTqReadOptions {
            inner: self.inner.clone().with_max_sheets(limit),
        }
    }

    /// The options with the worksheet-cell limit set.
    fn with_max_worksheet_cells(&self, limit: usize) -> Self {
        PyTqReadOptions {
            inner: self.inner.clone().with_max_worksheet_cells(limit),
        }
    }
}

impl PyTqReadOptions {
    /// The Rust options behind the wrapper.
    pub(crate) fn inner(&self) -> &ReadOptions {
        &self.inner
    }
}

/// One sheet of a TabularQual model, by name and kind.
///
/// The mirror of `biodivine_lib_io_tabular_qual::Sheet`, flattened: `name` is the sheet's name
/// (`Model`, `Species`, `Transitions`, `Interactions`, or the name of an ignored sheet) and
/// `kind` says which of the five it is (`"model"`, `"species"`, `"transitions"`,
/// `"interactions"` or `"other"`).
#[pyclass(
    module = "biodivine_sys.io_logical",
    frozen,
    from_py_object,
    name = "TqSheet"
)]
#[derive(Debug, Clone)]
pub struct PyTqSheet {
    name: String,
    kind: &'static str,
}

impl From<&Sheet> for PyTqSheet {
    fn from(value: &Sheet) -> Self {
        PyTqSheet {
            name: value.name().to_owned(),
            kind: match value {
                Sheet::Model(_) => "model",
                Sheet::Species(_) => "species",
                Sheet::Transitions(_) => "transitions",
                Sheet::Interactions(_) => "interactions",
                Sheet::Other(_) => "other",
                // `Sheet` is `#[non_exhaustive]`: a sheet kind the crate adds later reports as
                // other until this match grows with it.
                _ => "other",
            },
        }
    }
}

#[pymethods]
impl PyTqSheet {
    /// The name of the sheet.
    #[getter]
    fn name(&self) -> &str {
        &self.name
    }

    /// Which of the five kinds of sheet it is.
    #[getter]
    fn kind(&self) -> &'static str {
        self.kind
    }
}

/// The TabularQual model: the four sheets of the format plus the ignored content.
///
/// The mirror of `biodivine_lib_io_tabular_qual::TabularQualModel`. `str(model)` is the text
/// form (one `=== <Sheet>.csv` section per sheet); `write_parts` is the file-system form.
#[pyclass(
    module = "biodivine_sys.io_logical",
    from_py_object,
    name = "TabularQualModel"
)]
#[derive(Debug, Clone)]
pub struct PyTabularQualModel {
    inner: TabularQualModel,
}

impl PyTabularQualModel {
    /// Wraps a Rust model.
    pub(crate) fn from_inner(inner: TabularQualModel) -> Self {
        PyTabularQualModel { inner }
    }
}

#[pymethods]
impl PyTabularQualModel {
    /// An empty model.
    #[new]
    fn new() -> Self {
        PyTabularQualModel {
            inner: TabularQualModel::new(),
        }
    }

    /// Parses a model from its text form.
    ///
    /// Raises:
    ///     ParseError: if the text does not parse; the exception carries every diagnostic with
    ///         its `code`, `message`, `line` and `column`.
    #[staticmethod]
    fn parse(py: Python<'_>, input: String) -> PyResult<PyParsed> {
        let parsed = py
            .detach(move || TabularQualModel::parse(&input))
            .map_err(|error| parse_error_to_pyerr(py, &error))?;
        let warnings = parsed.warnings().to_vec();
        let value = PyTabularQualModel::from_inner(parsed.into_value())
            .into_pyobject(py)?
            .into_any()
            .into();
        Ok(PyParsed::new(py, value, &warnings))
    }

    /// Reads a model from `(file name, CSV text)` pairs, without touching the file system.
    #[staticmethod]
    fn read_parts(py: Python<'_>, parts: Vec<(String, String)>) -> PyResult<PyParsed> {
        read_parts_inner(py, parts, None)
    }

    /// Reads a model from `(file name, CSV text)` pairs, with the resource limits of `options`.
    #[staticmethod]
    fn read_parts_with(
        py: Python<'_>,
        parts: Vec<(String, String)>,
        options: &PyTqReadOptions,
    ) -> PyResult<PyParsed> {
        read_parts_inner(py, parts, Some(options.inner().clone()))
    }

    /// Reads the CSV files of a directory. Touches the file system, as its name says.
    #[staticmethod]
    fn read_path(py: Python<'_>, path: &Bound<'_, PyAny>) -> PyResult<PyParsed> {
        let path = path_string(path)?;
        read_path_inner(py, path, None)
    }

    /// Reads the CSV files of a directory, with the resource limits of `options`.
    #[staticmethod]
    fn read_path_with(
        py: Python<'_>,
        path: &Bound<'_, PyAny>,
        options: &PyTqReadOptions,
    ) -> PyResult<PyParsed> {
        let path = path_string(path)?;
        read_path_inner(py, path, Some(options.inner().clone()))
    }

    /// The sheets of the model as `(file name, CSV text)` pairs.
    fn write_parts(&self, py: Python<'_>) -> Vec<(String, String)> {
        let model = self.inner.clone();
        py.detach(move || model.write_parts())
    }

    /// Writes the CSV files of the file-system form into a directory. Touches the file system.
    fn write_path(&self, py: Python<'_>, path: &Bound<'_, PyAny>) -> Result<()> {
        let path = path_string(path)?;
        let model = self.inner.clone();
        py.detach(move || model.write_path(&path))
            .map_err(format_error)
    }

    /// The sheets, in the order they were read.
    #[getter]
    fn sheets(&self) -> Vec<PyTqSheet> {
        self.inner.sheets().iter().map(PyTqSheet::from).collect()
    }

    /// The sheet named `name`, or `None`.
    fn find_sheet(&self, name: &str) -> Option<PyTqSheet> {
        self.inner.find_sheet(name).map(PyTqSheet::from)
    }

    /// The CSV text of the sheet named `name`, or `None`. The rows of a sheet are reachable as
    /// text; see the module documentation.
    fn sheet_text(&self, name: &str) -> Option<String> {
        let file_name = format!("{name}.csv");
        self.inner
            .write_parts()
            .into_iter()
            .find(|(file, _)| *file == file_name)
            .map(|(_, text)| text)
    }

    /// The ids of the species the Model sheet marks as constants, in the order of the Species
    /// sheet.
    #[getter]
    fn constants(&self) -> Vec<String> {
        self.inner
            .constants()
            .filter_map(|species| species.id().map(str::to_owned))
            .collect()
    }

    /// The file format.
    fn __str__(&self, py: Python<'_>) -> String {
        let model = self.inner.clone();
        py.detach(move || model.to_string())
    }

    /// Two models are equal when the Rust models they hold are equal, which for these formats is
    /// equality of everything the file formats record.
    fn __eq__(&self, other: &Bound<'_, PyAny>) -> bool {
        other
            .extract::<Self>()
            .is_ok_and(|other| self.inner == other.inner)
    }

    /// Reads a model from an XLSX workbook held in memory (the `xlsx` feature).
    #[cfg(feature = "xlsx")]
    #[staticmethod]
    fn read_workbook_bytes(py: Python<'_>, bytes: Vec<u8>) -> PyResult<PyParsed> {
        read_workbook_inner(py, bytes, None)
    }

    /// Reads a model from an XLSX workbook held in memory, with the resource limits of
    /// `options` (the `xlsx` feature).
    #[cfg(feature = "xlsx")]
    #[staticmethod]
    fn read_workbook_bytes_with(
        py: Python<'_>,
        bytes: Vec<u8>,
        options: &PyTqReadOptions,
    ) -> PyResult<PyParsed> {
        read_workbook_inner(py, bytes, Some(options.inner().clone()))
    }

    /// Reads a model from the XLSX workbook at `path` (the `xlsx` feature). Touches the file
    /// system.
    #[cfg(feature = "xlsx")]
    #[staticmethod]
    fn read_workbook_path(py: Python<'_>, path: &Bound<'_, PyAny>) -> PyResult<PyParsed> {
        let path = path_string(path)?;
        let parsed = py
            .detach(move || TabularQualModel::read_workbook_path(&path))
            .map_err(|error| read_error_to_pyerr(py, error))?;
        let warnings = parsed.warnings().to_vec();
        let value = PyTabularQualModel::from_inner(parsed.into_value())
            .into_pyobject(py)?
            .into_any()
            .into();
        Ok(PyParsed::new(py, value, &warnings))
    }

    /// Writes the model as an XLSX workbook held in memory (the `xlsx` feature). The Rust API
    /// writes into a caller-provided writer; this returns the bytes.
    #[cfg(feature = "xlsx")]
    fn write_workbook_bytes(&self, py: Python<'_>) -> Result<Vec<u8>> {
        let model = self.inner.clone();
        py.detach(move || {
            let mut bytes: Vec<u8> = Vec::new();
            model
                .write_workbook(&mut bytes)
                .map_err(|error| error.to_string())?;
            Ok(bytes)
        })
        .map_err(|message: String| crate::errors::PyFormatError::new_err(message))
    }

    /// Writes the model as the XLSX workbook at `path` (the `xlsx` feature). Touches the file
    /// system.
    #[cfg(feature = "xlsx")]
    fn write_workbook_path(&self, py: Python<'_>, path: &Bound<'_, PyAny>) -> Result<()> {
        let path = path_string(path)?;
        let model = self.inner.clone();
        py.detach(move || model.write_workbook_path(&path))
            .map_err(format_error)
    }
}

/// Converts a TabularQual model to the common model.
///
/// The mirror of `biodivine_lib_io_logical::tabular_qual::to_logical`. The GIL is released around
/// the conversion.
#[pyfunction]
fn tabular_qual_to_logical(py: Python<'_>, model: &PyTabularQualModel) -> PyResult<PyConversion> {
    let source = model.inner.clone();
    let conversion = py
        .detach(move || biodivine_lib_io_logical::tabular_qual::to_logical(&source))
        .map_err(|error| crate::errors::conversion_error_to_pyerr(py, &error))?;
    let report = conversion.report().clone();
    let value = PyLogicalModel::from_inner(conversion.into_value())
        .into_pyobject(py)?
        .into_any()
        .into();
    Ok(PyConversion::new(value, &report))
}

/// Converts the common model to a TabularQual model.
///
/// The mirror of `biodivine_lib_io_logical::tabular_qual::from_logical`. The GIL is released
/// around the conversion.
#[pyfunction]
fn tabular_qual_from_logical(
    py: Python<'_>,
    model: &PyLogicalModel,
    options: &PyConversionOptions,
) -> PyResult<PyConversion> {
    let source = model.inner().clone();
    let options = options.inner().clone();
    let conversion = py
        .detach(move || biodivine_lib_io_logical::tabular_qual::from_logical(&source, &options))
        .map_err(|error| crate::errors::conversion_error_to_pyerr(py, &error))?;
    let report = conversion.report().clone();
    let value = PyTabularQualModel::from_inner(conversion.into_value())
        .into_pyobject(py)?
        .into_any()
        .into();
    Ok(PyConversion::new(value, &report))
}

fn read_parts_inner(
    py: Python<'_>,
    parts: Vec<(String, String)>,
    options: Option<ReadOptions>,
) -> PyResult<PyParsed> {
    let parsed = py
        .detach(move || match options {
            None => TabularQualModel::read_parts(parts),
            Some(options) => TabularQualModel::read_parts_with(parts, &options),
        })
        .map_err(|error| parse_error_to_pyerr(py, &error))?;
    let warnings = parsed.warnings().to_vec();
    let value = PyTabularQualModel::from_inner(parsed.into_value())
        .into_pyobject(py)?
        .into_any()
        .into();
    Ok(PyParsed::new(py, value, &warnings))
}
fn read_path_inner(
    py: Python<'_>,
    path: String,
    options: Option<ReadOptions>,
) -> PyResult<PyParsed> {
    let parsed = py
        .detach(move || match options {
            None => TabularQualModel::read_path(&path),
            Some(options) => TabularQualModel::read_path_with(&path, &options),
        })
        .map_err(|error| read_error_to_pyerr(py, error))?;
    let warnings = parsed.warnings().to_vec();
    let value = PyTabularQualModel::from_inner(parsed.into_value())
        .into_pyobject(py)?
        .into_any()
        .into();
    Ok(PyParsed::new(py, value, &warnings))
}
#[cfg(feature = "xlsx")]
fn read_workbook_inner(
    py: Python<'_>,
    bytes: Vec<u8>,
    options: Option<ReadOptions>,
) -> PyResult<PyParsed> {
    let parsed = py
        .detach(move || match options {
            None => TabularQualModel::read_workbook_bytes(&bytes),
            Some(options) => TabularQualModel::read_workbook_bytes_with(&bytes, &options),
        })
        .map_err(|error| parse_error_to_pyerr(py, &error))?;
    let warnings = parsed.warnings().to_vec();
    let value = PyTabularQualModel::from_inner(parsed.into_value())
        .into_pyobject(py)?
        .into_any()
        .into();
    Ok(PyParsed::new(py, value, &warnings))
}

/// Registers the TabularQual classes and functions on `module`.
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<PyTabularQualModel>()?;
    module.add_class::<PyTqReadOptions>()?;
    module.add_class::<PyTqSheet>()?;
    module.add_function(wrap_pyfunction!(tabular_qual_to_logical, module)?)?;
    module.add_function(wrap_pyfunction!(tabular_qual_from_logical, module)?)?;
    Ok(())
}
