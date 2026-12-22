use std::fmt::{self, Display};

/// A level of a variable. The levels of a Boolean variable are [`Level::ZERO`] and [`Level::ONE`].
///
/// ```
/// use biodivine_lib_io_logical::Level;
///
/// assert!(Level::new(2) > Level::ONE);
/// assert_eq!(Level::new(2).value(), 2);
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

impl Display for Level {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        Display::fmt(&self.0, f)
    }
}
