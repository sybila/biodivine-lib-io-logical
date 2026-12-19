//! The error types of the crate.

use std::fmt;

use crate::conversion::ReportEntry;
use crate::name::{Level, VariableName};

/// Which value of an edit turned out to be too high for the variable's maximum level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LevelContext {
    /// The initial level of a variable.
    InitialLevel,
    /// The level of one term of an update function.
    TermLevel,
    /// The default level of an update function.
    DefaultLevel,
    /// The threshold of a regulation.
    Threshold,
}

impl LevelContext {
    fn description(self) -> &'static str {
        match self {
            LevelContext::InitialLevel => "the initial level",
            LevelContext::TermLevel => "a term level",
            LevelContext::DefaultLevel => "the default level",
            LevelContext::Threshold => "the threshold",
        }
    }
}

/// What went wrong when a model was built or edited. Every variant says what is wrong and which
/// value or name it is about.
///
/// ```
/// use biodivine_lib_io_logical::{Level, ModelError, Variable, VariableName};
///
/// let x = VariableName::new("x").unwrap();
/// let mut variable = Variable::new(x);
/// variable.set_max_level(Level::new(2)).unwrap();
/// variable.set_initial_level(Level::new(2)).unwrap();
/// // The initial level 2 no longer fits under 1, so this fails:
/// let error = variable.set_max_level(Level::new(1)).unwrap_err();
/// assert!(matches!(error, ModelError::InvalidLevel { .. }));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ModelError {
    /// A variable name was empty.
    EmptyName,
    /// A variable with this name is already in the model.
    DuplicateVariable {
        /// The name that is taken.
        name: VariableName,
    },
    /// A regulation refers to a variable the model does not have.
    UnknownVariable {
        /// The name that no variable defines.
        name: VariableName,
    },
    /// A level does not fit under a maximum level.
    InvalidLevel {
        /// Which value is too high.
        context: LevelContext,
        /// The value that is too high.
        level: Level,
        /// The maximum it must not exceed.
        maximum: Level,
    },
}

impl fmt::Display for ModelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ModelError::EmptyName => f.write_str("a variable name cannot be empty"),
            ModelError::DuplicateVariable { name } => {
                write!(f, "a variable named {name:?} is already in the model")
            }
            ModelError::UnknownVariable { name } => {
                write!(f, "the model has no variable named {name:?}")
            }
            ModelError::InvalidLevel {
                context,
                level,
                maximum,
            } => write!(
                f,
                "{} {level} exceeds the maximum level {maximum}",
                context.description()
            ),
        }
    }
}

impl std::error::Error for ModelError {}

/// What went wrong while rewriting invalid names. Both variants name the variable and the
/// proposed name.
///
/// ```
/// use biodivine_lib_io_logical::{LogicalModel, RenamingError, Variable, VariableName};
///
/// let mut model = LogicalModel::new();
/// model
///     .add_variable(Variable::new(VariableName::new("a b").unwrap()))
///     .unwrap();
/// // A rule that no name can satisfy:
/// let error = model
///     .rename_invalid_names(|_| false, |name| name.to_owned())
///     .unwrap_err();
/// assert!(matches!(error, RenamingError::ProposedNameInvalid { .. }));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum RenamingError {
    /// The first proposed replacement for a name is itself invalid under the rules.
    ProposedNameInvalid {
        /// The name that needed a replacement.
        name: String,
        /// The proposed replacement that the rules reject.
        proposed: String,
    },
    /// No valid, unused name could be produced for a variable, within the limit of attempts.
    NoValidName {
        /// The name that needed a replacement.
        name: String,
        /// How many candidates were tried.
        attempts: usize,
    },
}

impl fmt::Display for RenamingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RenamingError::ProposedNameInvalid { name, proposed } => write!(
                f,
                "the proposed replacement {proposed:?} for the name {name:?} is itself invalid"
            ),
            RenamingError::NoValidName { name, attempts } => write!(
                f,
                "no valid replacement for the name {name:?} was found in {attempts} attempts"
            ),
        }
    }
}

impl std::error::Error for RenamingError {}

/// The failure of a conversion. A conversion fails — rather than succeeding with a report — when
/// it would change the *dynamics* of the model, or when the target cannot hold the model at all;
/// the entries then say what is wrong and where. An error is never empty and carries all problems
/// found, not just the first.
///
/// The format converters of this crate produce these errors with the codes listed in the crate
/// documentation — `multi-level-variable` for a level a Boolean format cannot hold,
/// `probabilistic-model` and `repeated-target` for a probabilistic `.bnet`, and so on. A
/// multi-level model is refused with `multi-level-variable` under the default
/// [`ConversionOptions::dynamics`](crate::ConversionOptions::dynamics); with
/// [`Dynamics::Allow`](crate::Dynamics::Allow) the conversion instead applies the
/// multi-valued-to-Boolean encoding and reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConversionError {
    entries: Vec<ReportEntry>,
}

impl ConversionError {
    /// An error holding `entries`. Returns `None` for an empty list: an error is never empty.
    /// (Crate-internal: users receive errors, they do not build them.)
    #[cfg(any(
        feature = "aeon",
        feature = "bma",
        feature = "bnet",
        feature = "booleannet",
        feature = "sbml",
        feature = "tabular-qual",
        feature = "ginsim",
        feature = "maboss"
    ))]
    pub(crate) fn new(entries: Vec<ReportEntry>) -> Option<Self> {
        if entries.is_empty() {
            None
        } else {
            Some(ConversionError { entries })
        }
    }

    /// All problems that made the conversion fail, in the order they were found.
    pub fn entries(&self) -> &[ReportEntry] {
        &self.entries
    }
}

impl fmt::Display for ConversionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "the conversion failed:")?;
        for entry in &self.entries {
            writeln!(f, "  {entry}")?;
        }
        Ok(())
    }
}

impl std::error::Error for ConversionError {}
