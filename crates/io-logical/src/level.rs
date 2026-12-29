use std::fmt::{self, Display};

/// A level of a variable. The levels of a Boolean variable are [`Level::ZERO`] and [`Level::ONE`].
///
/// ```
/// use biodivine_lib_io_logical::Level;
///
/// assert!(Level::new(2) > Level::ONE);
/// assert_eq!(Level::new(2).value(), 2);
/// ```
///
/// A number is also a level, so methods with a level as an argument accept both. A Boolean value is
/// the level 0 or 1. The opposite conversion does not exist, because it is not clear what it means
/// for higher levels.
///
/// ```
/// # use biodivine_lib_io_logical::Level;
/// assert_eq!(Level::from(2), Level::new(2));
/// assert_eq!(Level::from(true), Level::ONE);
/// assert_eq!(u32::from(Level::ONE), 1);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Level(u32);

impl Level {
    /// The lowest level of every variable.
    pub const ZERO: Level = Level(0);
    /// The highest level of a Boolean variable.
    pub const ONE: Level = Level(1);

    /// Creates a level from its number.
    pub const fn new(value: u32) -> Self {
        Self(value)
    }

    /// The level as a number.
    pub const fn value(self) -> u32 {
        self.0
    }

    /// All levels from [`Level::ONE`] to this one, in increasing order.
    pub(crate) fn up_from_one(self) -> impl DoubleEndedIterator<Item = Level> {
        (1..=self.0).map(Level)
    }
}

impl From<u32> for Level {
    fn from(value: u32) -> Self {
        Self(value)
    }
}

impl From<bool> for Level {
    fn from(value: bool) -> Self {
        Self(value.into())
    }
}

impl From<Level> for u32 {
    fn from(level: Level) -> Self {
        level.0
    }
}

impl Display for Level {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        Display::fmt(&self.0, f)
    }
}
