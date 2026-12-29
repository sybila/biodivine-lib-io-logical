/// Why a part of a model cannot be created: it could not be written to a file and read again.
///
/// ```
/// use biodivine_lib_io_maboss::{ModelError, NodeDecl};
///
/// let error = NodeDecl::new("not").unwrap_err();
/// assert!(matches!(error, ModelError::InvalidName { .. }));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum ModelError {
    /// The name of a node, an attribute, a parameter or a setting is not valid.
    #[error(
        "`{name}` is not a valid name; a name has ASCII letters, digits and underscores, does not \
         start with a digit, and is not a reserved word of the file"
    )]
    InvalidName {
        /// The rejected name.
        name: String,
    },
    /// An expression has a part that the format does not have, or it is too deep.
    #[error("the expression is not valid in this file: {reason}")]
    InvalidExpression {
        /// What is wrong.
        reason: String,
    },
    /// A comment has several lines and also the text `*/`, so there is no way to write it.
    #[error("a comment with several lines cannot contain `*/`")]
    InvalidComment,
    /// A time in a schedule is not a number.
    #[error("the time of a schedule must be a number that is not negative, found `{time}`")]
    InvalidTime {
        /// The rejected text.
        time: String,
    },
    /// A list that needs at least one element is empty.
    #[error("the list of {what} is empty")]
    EmptyList {
        /// What the list should contain.
        what: &'static str,
    },
    /// The name of a file has a wrong extension, or another file of the model has the same name.
    #[error("the file name `{name}` does not end with `{extension}`, or it is not unique")]
    InvalidFileName {
        /// The rejected name.
        name: String,
        /// The extension that the file must have.
        extension: &'static str,
    },
}
