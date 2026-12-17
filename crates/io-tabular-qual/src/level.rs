//! The level of a species: a non-negative integer, as its own type so that a level cannot be
//! mistaken for an identifier or a count.

use std::fmt;
use std::str::FromStr;

use crate::error::ModelError;

/// A species level: `0`, `1`, `2`, …
///
/// The specification writes levels as non-negative integers (Tables 2 and 4); the format has no
/// upper bound of its own, and the type is `u32` as the workspace fixes levels to be.
///
/// ```
/// use biodivine_lib_io_tabular_qual::Level;
///
/// let level: Level = "2".parse().expect("a valid level");
/// assert_eq!(level.value(), 2);
/// assert_eq!(level.to_string(), "2");
/// assert!("x".parse::<Level>().is_err());
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Level(u32);

impl Level {
    /// The level as a number.
    pub fn value(self) -> u32 {
        self.0
    }

    /// Builds a level from a number.
    pub fn new(value: u32) -> Self {
        Self(value)
    }
}

impl fmt::Display for Level {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl FromStr for Level {
    type Err = ModelError;

    /// Parses a level: a run of ASCII digits, nothing else.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
            return Err(ModelError::InvalidLevel {
                text: s.to_owned(),
            });
        }
        s.parse::<u32>()
            .map(Self)
            .map_err(|_| ModelError::InvalidLevel {
                text: s.to_owned(),
            })
    }
}