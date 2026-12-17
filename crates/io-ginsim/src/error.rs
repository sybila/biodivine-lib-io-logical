//! The error types of the crate.

use biodivine_lib_io_core::ParseError;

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
