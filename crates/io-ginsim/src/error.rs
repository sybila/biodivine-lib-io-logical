use biodivine_lib_io_core::ParseError;

/// Why a [`GinsimModel`](crate::GinsimModel) or a part of it cannot have the given content.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum ModelError {
    /// The text cannot be the identifier of a variable.
    #[error(
        "expected an identifier of a variable (letters, digits, `_` and `-`, starting with a \
         letter or `_`), found `{id}`"
    )]
    InvalidId {
        /// The invalid text.
        id: String,
    },
    /// The text is not allowed at this place of a file.
    #[error("the text {text:?} is not valid here: {reason}")]
    InvalidText {
        /// The invalid text.
        text: String,
        /// What is wrong with it.
        reason: &'static str,
    },
    /// The text is not an expression of the format.
    #[error("the expression `{expression}` is not valid: {reason}")]
    InvalidExpression {
        /// The invalid expression.
        expression: String,
        /// What is wrong with it.
        reason: String,
    },
    /// An expression term has no expressions, an initial state has a variable without levels, or a
    /// link has no text.
    #[error("{0} must not be empty")]
    Empty(&'static str),
    /// There already is a variable with this identifier.
    #[error("the model already has a variable `{id}`")]
    DuplicateVariable {
        /// The identifier.
        id: String,
    },
    /// There is no variable with this identifier.
    #[error("the model has no variable `{id}`")]
    UnknownVariable {
        /// The identifier.
        id: String,
    },
    /// The content uses a prefix of an XML namespace that the model does not declare. This is only
    /// possible for variables and edges from another file.
    #[error("the model does not declare the XML namespace of the prefix `{prefix}`")]
    UndeclaredPrefix {
        /// The prefix.
        prefix: String,
    },
}

/// Why a file could not be read.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ReadError {
    /// The file system reported an error.
    #[error("cannot read the file: {0}")]
    Io(#[from] std::io::Error),
    /// The content of the file is not a valid model.
    #[error(transparent)]
    Parse(#[from] ParseError),
}
