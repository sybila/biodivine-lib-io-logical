//! The small value types a semantic model is built from: variable names, levels and positions.

use std::fmt;

/// The identifier of a variable: the name the source file uses to refer to it.
///
/// A name may contain any non-empty text. Whether it can be written in some particular file
/// format is a question for that format, not for the model: a name that a target format cannot
/// express is rewritten by [`LogicalModel::rename_invalid_names`](crate::LogicalModel::rename_invalid_names).
///
/// ```
/// use biodivine_lib_io_logical::VariableName;
///
/// let name = VariableName::new("Separase").expect("not empty");
/// assert_eq!(name.as_str(), "Separase");
/// ```
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct VariableName(String);

impl VariableName {
    /// The identifier spelled exactly `name`. The name must not be empty; an empty name is the
    /// error [`ModelError::EmptyName`](crate::ModelError::EmptyName).
    ///
    /// ```
    /// use biodivine_lib_io_logical::{ModelError, VariableName};
    ///
    /// assert!(VariableName::new("").is_err_and(|e| matches!(e, ModelError::EmptyName)));
    /// ```
    pub fn new(name: impl Into<String>) -> Result<Self, crate::ModelError> {
        let name = name.into();
        if name.is_empty() {
            return Err(crate::ModelError::EmptyName);
        }
        Ok(VariableName(name))
    }

    /// The identifier as text.
    ///
    /// ```
    /// use biodivine_lib_io_logical::VariableName;
    ///
    /// assert_eq!(VariableName::new("a").unwrap().as_str(), "a");
    /// ```
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for VariableName {
    /// The name as a string literal, so that it reads the same in `Debug` output everywhere.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.0, f)
    }
}

impl fmt::Display for VariableName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<VariableName> for String {
    fn from(name: VariableName) -> String {
        name.0
    }
}

/// A level of a multi-valued variable: one of `0..=maximum level`. Levels start at `0` and are
/// countable numbers, never negative.
///
/// ```
/// use biodivine_lib_io_logical::Level;
///
/// let level = Level::new(2);
/// assert_eq!(level.value(), 2);
/// assert!(Level::new(1) < level);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Level(u32);

impl Level {
    /// The level with the value `value`. Every `u32` is a valid level; whether it fits a
    /// particular variable is checked when it is used.
    pub const fn new(value: u32) -> Self {
        Level(value)
    }

    /// The value of the level.
    pub const fn value(self) -> u32 {
        self.0
    }

    /// The level one above; `None` if this is `u32::MAX`.
    pub const fn checked_next(self) -> Option<Self> {
        match self.0.checked_add(1) {
            Some(value) => Some(Level(value)),
            None => None,
        }
    }
}

impl fmt::Display for Level {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// The position of a variable in a linear order defined by its source, if the source has one —
/// for example the row of a table that lists the variables. It is a distinct type from
/// [`Level`], so the two can never be mixed up.
///
/// This `Position` is a variable's *place in an order*. It is a different concept from the
/// `Position` of `biodivine-lib-io-core`, which is a line-and-column location in a file that a
/// diagnostic reports; the two never meet in one signature.
///
/// ```
/// use biodivine_lib_io_logical::Position;
///
/// assert_eq!(Position::new(3).value(), 3);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Position(u32);

impl Position {
    /// The position with the value `value`.
    pub const fn new(value: u32) -> Self {
        Position(value)
    }

    /// The value of the position.
    pub const fn value(self) -> u32 {
        self.0
    }
}

impl fmt::Display for Position {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}
