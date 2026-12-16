//! Update functions and their terms: what a variable does in one step.

use crate::condition::Condition;
use crate::name::Level;

/// One term of an update function: a level and the condition under which it is selected.
///
/// ```
/// use biodivine_lib_io_logical::{Condition, Level, Term};
///
/// let term = Term::new(Level::new(2), Condition::True);
/// assert_eq!(term.level(), Level::new(2));
/// assert!(matches!(term.condition(), Condition::True));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Term {
    level: Level,
    condition: Condition,
}

impl Term {
    /// A term that selects `level` when `condition` holds.
    pub fn new(level: Level, condition: Condition) -> Self {
        Term { level, condition }
    }

    /// The level this term selects.
    pub fn level(&self) -> Level {
        self.level
    }

    /// The condition under which this term is selected.
    pub fn condition(&self) -> &Condition {
        &self.condition
    }

    /// Sets the condition. Crate-internal: the name rewriting uses it.
    pub(crate) fn set_condition(&mut self, condition: Condition) {
        self.condition = condition;
    }
}

/// What a variable does in one step: either the source does not say ( [`UpdateFunction::Unknown`]),
/// or an ordered list of terms and a default level, where **the first term whose condition holds
/// wins** and the default is selected when no condition holds.
///
/// The list keeps the order of the source file; nothing about it depends on a hash-map iteration
/// order. Terms need not be sorted by level — the first matching term wins, whatever its level.
///
/// # Deep update functions are safe
///
/// Conditions may nest deeply (see [`Condition`]); cloning, comparing and dropping an update
/// function is therefore iterative as well.
///
/// ```
/// use biodivine_lib_io_logical::{
///     ComparisonOperator, Condition, Level, Term, UpdateFunction, VariableName,
/// };
///
/// let y = VariableName::new("y").unwrap();
/// let function = UpdateFunction::Specified {
///     terms: vec![Term::new(
///         Level::new(2),
///         Condition::comparison(y, ComparisonOperator::GreaterOrEqual, Level::new(1)),
///     )],
///     default_level: Level::new(0),
/// };
/// assert!(!function.is_unknown());
/// assert_eq!(function.default_level(), Some(Level::new(0)));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum UpdateFunction {
    /// The source gives no update function for the variable. What this means depends on the
    /// model around it: a variable with no regulations is an *input* (its value never changes
    /// on its own), and a variable with regulations is only *partially specified* (some states
    /// have no selected level). [`LogicalModel::is_input`](crate::LogicalModel::is_input) and
    /// [`LogicalModel::is_partially_specified`](crate::LogicalModel::is_partially_specified)
    /// tell the two apart.
    Unknown,
    /// An ordered list of terms and a default level: the first term whose condition holds
    /// selects its level, and the default is selected when no condition holds.
    Specified {
        /// The terms, in the order of the source file.
        terms: Vec<Term>,
        /// The level selected when no term's condition holds.
        default_level: Level,
    },
}

impl UpdateFunction {
    /// Whether the source gives no update function.
    pub fn is_unknown(&self) -> bool {
        matches!(self, UpdateFunction::Unknown)
    }

    /// The terms in source order, or `None` when the update function is unknown.
    pub fn terms(&self) -> Option<&[Term]> {
        match self {
            UpdateFunction::Unknown => None,
            UpdateFunction::Specified { terms, .. } => Some(terms),
        }
    }

    /// The default level, or `None` when the update function is unknown.
    pub fn default_level(&self) -> Option<Level> {
        match self {
            UpdateFunction::Unknown => None,
            UpdateFunction::Specified { default_level, .. } => Some(*default_level),
        }
    }
}
