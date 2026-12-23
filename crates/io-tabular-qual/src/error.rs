use biodivine_lib_io_core::ParseError;

/// Why a change of a model was rejected.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum ModelError {
    /// A species has neither an id nor a name.
    #[error("a species needs an id or a name")]
    MissingIdentifier,
    /// Two species have the same id.
    #[error("the id `{id}` is already used")]
    DuplicateIdentifier {
        /// The id.
        id: String,
    },
    /// A rule, a target or a source is not the id or the name of a species in the model.
    #[error("expected the id or the name of a species, found `{name}`")]
    UnknownSpecies {
        /// The name that was not found.
        name: String,
    },
    /// The change of a species is not possible, because a transition or an interaction uses a name
    /// that would not mean the same species anymore.
    #[error("the name `{name}` is used in the model, and it would not mean the same species")]
    SpeciesInUse {
        /// The name that is used in the model.
        name: String,
    },
    /// There is no row with this position.
    #[error("expected the position of a row, found {index}, but the number of rows is {count}")]
    InvalidIndex {
        /// The invalid position.
        index: usize,
        /// The number of rows.
        count: usize,
    },
    /// The rule cannot be written to a file and read again.
    #[error("the rule is not valid in this format: {reason}")]
    InvalidRule {
        /// What is wrong with the rule.
        reason: String,
    },
    /// The name of a column or of a field is empty, or it has a meaning in the format.
    #[error("expected the name of a column that is not a part of the format, found `{name}`")]
    InvalidColumnName {
        /// The invalid name.
        name: String,
    },
    /// The name of a sheet cannot be used in a file name, or it has a meaning in the format.
    #[error("expected the name of a sheet that is not a part of the format, found `{name}`")]
    InvalidSheetName {
        /// The invalid name.
        name: String,
    },
    /// The model already has a sheet with this name. The letter case is ignored.
    #[error("the model already has a sheet `{name}`")]
    DuplicateSheet {
        /// The name.
        name: String,
    },
}

/// Why a model could not be read from the file system.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ReadError {
    /// A file or a directory could not be read.
    #[error(transparent)]
    Io(#[from] std::io::Error),
    /// The content of the files is not valid.
    #[error(transparent)]
    Parse(#[from] ParseError),
}

/// Why a model could not be written.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum WriteError {
    /// A file or a directory could not be written.
    #[error(transparent)]
    Io(#[from] std::io::Error),
    /// An Excel workbook cannot contain the model. For example, a cell has more than 32767
    /// characters, or the name of a sheet is too long.
    #[error("the model cannot be written to an Excel workbook: {reason}")]
    InvalidWorkbook {
        /// What is wrong with the model.
        reason: String,
    },
}
