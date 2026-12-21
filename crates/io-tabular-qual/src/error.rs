//! The error types of the crate.

use biodivine_lib_io_core::ParseError;

/// The errors of editing a model through its API.
///
/// Parsing reports its problems as diagnostics (see [`biodivine_lib_io_core::ParseError`]); this
/// type is for the operations that can break an invariant of a model the caller already holds.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ModelError {
    /// A sheet with this name is already in the model.
    #[error("a sheet named `{name}` is already in the model")]
    DuplicateSheet {
        /// The name of the sheet that is already there.
        name: String,
    },
    /// A species with this id is already in the Species sheet.
    #[error("a species with the id `{id}` is already in the Species sheet")]
    DuplicateSpeciesId {
        /// The id that is already taken.
        id: String,
    },
    /// A species needs an id or a name (specification §2.2.2).
    #[error("a species needs an id or a name")]
    MissingSpeciesIdentifier,
    /// A rule names something that is not a species of the Species sheet.
    #[error("the rule names `{name}`, which is not the id nor the name of a species")]
    UnknownSpecies {
        /// The name that is not a species.
        name: String,
    },
    /// A sheet name that the text form of the format cannot hold.
    #[error("the sheet name `{name}` holds a character the format cannot write")]
    InvalidSheetName {
        /// The name that the format cannot write.
        name: String,
    },
    /// The model does not hold the sheet.
    #[error("the model holds no sheet named `{name}`")]
    MissingSheet {
        /// The name of the sheet the model does not hold.
        name: String,
    },
    /// A rule the model cannot hold.
    #[error("the rule is not valid: {message} ({code})")]
    RuleProblem {
        /// The diagnostic code of the problem.
        code: String,
        /// What is wrong with the rule.
        message: String,
    },
    /// An index outside the range of the collection it addresses.
    #[error("the index {index} is outside the collection")]
    IndexOutOfRange {
        /// The index that is out of range.
        index: usize,
    },
    /// A value that is not a level.
    #[error("`{text}` is not a level; a level is a run of digits")]
    InvalidLevel {
        /// The text that is not a level.
        text: String,
    },
}

/// The errors of reading a model from the file system.
///
/// [`crate::TabularQualModel::read_path`] touches the file system; everything else works on
/// text the caller holds.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ReadError {
    /// The file system could not be read.
    #[error("cannot read the directory: {source}")]
    Io {
        /// The underlying I/O error.
        #[from]
        source: std::io::Error,
    },
    /// The files were read but do not hold a model.
    #[error(transparent)]
    Parse(#[from] ParseError),
}

/// The errors of writing a model: the CSV files of the file-system form and the XLSX workbook.
///
/// One vocabulary for both writers: the workbook writer adds the two variants that only an XLSX
/// workbook can hit (the `xlsx` feature gives them their reasons; without the feature only the
/// file-system form exists and only [`WriteError::Io`] can occur).
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum WriteError {
    /// The file system, or the output, could not be written.
    #[error("cannot write: {source}")]
    Io {
        /// The underlying I/O error.
        #[from]
        source: std::io::Error,
    },
    /// A sheet name that an XLSX workbook cannot hold: a spreadsheet application limits the name
    /// to 31 characters and forbids the characters `: \ / ? * [ ]`, and a name may neither begin
    /// nor end with an apostrophe.
    #[error("the sheet name `{name}` is not a name an XLSX workbook can hold")]
    InvalidSheetName {
        /// The name that a workbook cannot hold.
        name: String,
    },
    /// A sheet holds a row that a workbook cannot address.
    #[error("the sheet `{name}` has a row that is too wide for a workbook")]
    SheetTooWide {
        /// The sheet that is too wide.
        name: String,
    },
    /// The workbook writer refused the model: the message is what the writer reported.
    #[error("the workbook could not be written: {message}")]
    Workbook {
        /// What the writer reported.
        message: String,
    },
}

/// The writing errors of the crate under their old name.
#[deprecated(
    since = "0.1.0",
    note = "WriteError covers the CSV and the XLSX writers with one vocabulary"
)]
pub type WorkbookError = WriteError;
