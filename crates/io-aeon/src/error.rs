/// Why an [`AeonModel`](crate::AeonModel) or a part of it cannot have the given content.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum ModelError {
    /// The text is not a valid name of a variable.
    #[error("expected a name of a variable (letters, digits, `_`, `{{` and `}}`), found `{name}`")]
    InvalidName {
        /// The invalid text.
        name: String,
    },
    /// The name of a variable is a constant in update functions.
    #[error("`{name}` is a constant, so it cannot be the name of a variable")]
    ConstantName {
        /// The invalid name.
        name: String,
    },
    /// The update function cannot be written to an `.aeon` file and read again.
    #[error("the update function is not valid in this format: {reason}")]
    InvalidFunction {
        /// What is wrong with the function.
        reason: String,
    },
    /// The model already has a regulation with the same source and target.
    #[error("there is already a regulation of `{target}` by `{source_name}`")]
    DuplicateRegulation {
        /// The source of the regulation.
        source_name: String,
        /// The target of the regulation.
        target: String,
    },
    /// The variable already has an update function.
    #[error("the variable `{target}` already has an update function")]
    DuplicateFunction {
        /// The variable.
        target: String,
    },
    /// A variable is called as if it was an uninterpreted function.
    #[error("`{name}` is a variable, but it is also called as a function")]
    VariableFunctionClash {
        /// The name of the variable.
        name: String,
    },
    /// An uninterpreted function is used with different numbers of arguments.
    #[error(
        "the number of arguments of the function `{name}` is {found} here, but {expected} elsewhere"
    )]
    InconsistentArity {
        /// The name of the function.
        name: String,
        /// The number of arguments in the uses that are already in the model.
        expected: usize,
        /// The number of arguments in the rejected use.
        found: usize,
    },
    /// The text of a comment has more than one line, or it starts with `!`, which would make it an
    /// annotation.
    #[error("a comment cannot have more than one line or start with `!`")]
    InvalidComment,
    /// A part of an annotation has more than one line, or its path contains a backtick.
    #[error("an annotation cannot have more than one line, or a backtick in its path")]
    InvalidAnnotation,
}
