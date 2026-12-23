use crate::VariableName;
use std::fmt::{self, Display};

/// How the source of a [`Regulation`] influences its target.
///
/// ```
/// use biodivine_lib_io_aeon::Sign;
///
/// assert_eq!(Sign::Negative.to_string(), "|");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Sign {
    /// The source can only increase the target (activation), written `>`.
    Positive,
    /// The source can only decrease the target (inhibition), written `|`.
    Negative,
    /// The influence is not known or not monotonic, written `?`.
    Unknown,
}

impl Display for Sign {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Sign::Positive => ">",
            Sign::Negative => "|",
            Sign::Unknown => "?",
        })
    }
}

/// A regulation: one variable (the source) can influence another one (the target).
///
/// A regulation is *observable* (other formats say *essential*) when the source must have an
/// influence on the target in at least one state. When it is not observable, the update function
/// may also ignore the source.
///
/// ```
/// use biodivine_lib_io_aeon::{Regulation, Sign, VariableName};
///
/// let a = VariableName::new("a").expect("valid");
/// let b = VariableName::new("b").expect("valid");
///
/// let regulation = Regulation::new(a.clone(), b.clone(), Sign::Positive);
/// assert_eq!(regulation.to_string(), "a -> b");
/// let regulation = Regulation::unobservable(a, b, Sign::Negative);
/// assert_eq!(regulation.to_string(), "a -|? b");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Regulation {
    source: VariableName,
    target: VariableName,
    sign: Sign,
    is_observable: bool,
}

impl Regulation {
    /// Creates an observable regulation.
    pub fn new(source: VariableName, target: VariableName, sign: Sign) -> Self {
        Self {
            source,
            target,
            sign,
            is_observable: true,
        }
    }

    /// Creates a regulation that does not have to be observable.
    pub fn unobservable(source: VariableName, target: VariableName, sign: Sign) -> Self {
        Self {
            is_observable: false,
            ..Self::new(source, target, sign)
        }
    }

    /// The variable that influences the target.
    pub fn source(&self) -> &VariableName {
        &self.source
    }

    /// The variable that is influenced.
    pub fn target(&self) -> &VariableName {
        &self.target
    }

    /// The kind of the influence.
    pub fn sign(&self) -> Sign {
        self.sign
    }

    /// Whether the source must have an influence on the target.
    pub fn is_observable(&self) -> bool {
        self.is_observable
    }
}

impl Display for Regulation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mark = if self.is_observable { "" } else { "?" };
        write!(f, "{} -{}{mark} {}", self.source, self.sign, self.target)
    }
}
