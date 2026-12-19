//! The error types of the crate.

use biodivine_lib_io_core::ParseError;

/// The errors of the editing operations of the model.
///
/// Editing happens in place on a [`GinsimModel`](crate::GinsimModel); an operation fails when it
/// would break an invariant of the model — most often by naming a variable the graph does not
/// hold, or by adding one the graph already holds. The error carries the id at the centre of the
/// problem.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum EditError {
    /// The graph already holds a variable with this id.
    #[error("the graph already holds a variable with the id `{id}`")]
    DuplicateVariable {
        /// The id of the variable that is already there.
        id: String,
    },
    /// No variable of the graph carries this id.
    #[error("the graph holds no variable with the id `{id}`")]
    UnknownVariable {
        /// The id the operation named.
        id: String,
    },
    /// An index passed to a `remove_*` method is not a position of the collection.
    #[error("there is no element at index {index}; the collection holds {len}")]
    IndexOutOfRange {
        /// The index that was passed.
        index: usize,
        /// How many elements the collection holds.
        len: usize,
    },
}

/// The errors of reading a model from the file system.
///
/// [`crate::GinsimModel::read_path`] touches the file system; everything else works on bytes the
/// caller holds. A reading that reaches the archive produces either a model or this error; the
/// parse failures it carries are [`ParseError`]s, which hold every diagnostic of the failed input.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ReadError {
    /// The file system could not be read.
    #[error("cannot read the archive: {source}")]
    Io {
        /// The underlying I/O error.
        #[from]
        source: std::io::Error,
    },
    /// The bytes were read but do not hold a model.
    #[error(transparent)]
    Parse(#[from] ParseError),
}
