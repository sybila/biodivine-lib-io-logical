use crate::{FunctionName, Level, VariableName};
use std::fmt::{self, Display};

/// The kind of a level in [`ModelError::LevelTooHigh`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum LevelKind {
    /// The maximum level of a variable.
    Maximum,
    /// The initial level of a variable.
    Initial,
    /// A level that an update function selects.
    Function,
    /// The threshold of a regulation.
    Threshold,
}

impl LevelKind {
    /// Checks that a level of this kind is not higher than `maximum`.
    pub(crate) fn check(self, level: Level, maximum: Level) -> Result<(), ModelError> {
        if level <= maximum {
            return Ok(());
        }
        Err(ModelError::LevelTooHigh {
            kind: self,
            level,
            maximum,
        })
    }
}

impl Display for LevelKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            LevelKind::Maximum => "maximum level",
            LevelKind::Initial => "initial level",
            LevelKind::Function => "level in the update function",
            LevelKind::Threshold => "threshold of the regulation",
        })
    }
}

fn describe_threshold(threshold: Option<Level>) -> String {
    match threshold {
        Some(threshold) => format!("with the threshold {threshold}"),
        None => "without a threshold".to_owned(),
    }
}

/// Why a [`LogicalModel`](crate::LogicalModel) or one of its parts cannot have the given content.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum ModelError {
    /// The name of a variable or function is empty.
    #[error("the name of a variable or function cannot be empty")]
    EmptyName,
    /// The model already has a variable with this name.
    #[error("the model already has a variable `{name}`")]
    DuplicateVariable {
        /// The name of the variable.
        name: VariableName,
    },
    /// The model already has an uninterpreted function with this name.
    #[error("the model already has a function `{name}`")]
    DuplicateFunction {
        /// The name of the function.
        name: FunctionName,
    },
    /// The model already has a regulation with this source and target. It has the same threshold, or
    /// one of the two regulations has no threshold.
    #[error(
        "the model already has a regulation of `{target}` by `{source_name}` {}",
        describe_threshold(*threshold)
    )]
    DuplicateRegulation {
        /// The source of the regulation.
        source_name: VariableName,
        /// The target of the regulation.
        target: VariableName,
        /// The threshold of the regulation that is already in the model, if it has one.
        threshold: Option<Level>,
    },
    /// The threshold of a regulation is 0.
    #[error(
        "the regulation of `{target}` by `{source_name}` has the threshold 0, but every level reaches it"
    )]
    ZeroThreshold {
        /// The source of the regulation.
        source_name: VariableName,
        /// The target of the regulation.
        target: VariableName,
    },
    /// The model has no variable with this name.
    #[error("the model has no variable `{name}`")]
    UnknownVariable {
        /// The name of the missing variable.
        name: VariableName,
    },
    /// A level is higher than it can be.
    #[error("the {kind} is {level}, but it can be at most {maximum}")]
    LevelTooHigh {
        /// What the level describes.
        kind: LevelKind,
        /// The level.
        level: Level,
        /// The highest valid level.
        maximum: Level,
    },
}
