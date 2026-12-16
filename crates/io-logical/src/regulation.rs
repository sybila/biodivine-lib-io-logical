//! Regulations: who regulates whom, with which sign and threshold.

use crate::name::{Level, VariableName};

/// The sign of a regulation: how the source describes the effect of the source variable on the
/// target. The set is closed — it is exactly the set the supported formats can express.
///
/// ```
/// use biodivine_lib_io_logical::Sign;
///
/// assert_ne!(Sign::Positive, Sign::Negative);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub enum Sign {
    /// The source increases the target's level.
    Positive,
    /// The source decreases the target's level.
    Negative,
    /// The source both increases and decreases the target's level.
    Dual,
    /// The sign is not known from the source.
    #[default]
    Unknown,
}

/// Whether a regulation is essential: whether removing it changes the model's dynamics. The set
/// is closed, exactly as for [`Sign`].
///
/// ```
/// use biodivine_lib_io_logical::Essentiality;
///
/// assert_eq!(Essentiality::default(), Essentiality::Unknown);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub enum Essentiality {
    /// The regulation is essential.
    Yes,
    /// The regulation is not essential.
    No,
    /// Whether the regulation is essential is not known from the source.
    #[default]
    Unknown,
}

/// One regulation: `source` regulates `target`, optionally above a threshold, with a sign and an
/// essentiality.
///
/// ```
/// use biodivine_lib_io_logical::{Essentiality, Level, Regulation, Sign, VariableName};
///
/// let a = VariableName::new("a").unwrap();
/// let b = VariableName::new("b").unwrap();
/// let regulation = Regulation::new(a, b)
///     .with_threshold(Level::new(1))
///     .with_sign(Sign::Positive)
///     .with_essentiality(Essentiality::Yes);
/// assert_eq!(regulation.threshold(), Some(Level::new(1)));
/// assert_eq!(regulation.sign(), Sign::Positive);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Regulation {
    source: VariableName,
    target: VariableName,
    threshold: Option<Level>,
    sign: Sign,
    essentiality: Essentiality,
}

impl Regulation {
    /// A regulation from `source` to `target` without threshold, sign or essentiality; those
    /// start as [`Option::None`], [`Sign::Unknown`] and [`Essentiality::Unknown`].
    pub fn new(source: VariableName, target: VariableName) -> Self {
        Regulation {
            source,
            target,
            threshold: None,
            sign: Sign::Unknown,
            essentiality: Essentiality::Unknown,
        }
    }

    /// The regulated variable's name.
    pub fn source(&self) -> &VariableName {
        &self.source
    }

    /// Sets the source's name. Crate-internal: the name rewriting uses it.
    pub(crate) fn set_source(&mut self, source: VariableName) {
        self.source = source;
    }

    /// Sets the target's name. Crate-internal, as for [`Regulation::set_source`].
    pub(crate) fn set_target(&mut self, target: VariableName) {
        self.target = target;
    }

    /// The regulating variable's name.
    pub fn target(&self) -> &VariableName {
        &self.target
    }

    /// The threshold of the regulation, if the source gives one.
    pub fn threshold(&self) -> Option<Level> {
        self.threshold
    }

    /// The sign of the regulation.
    pub fn sign(&self) -> Sign {
        self.sign
    }

    /// Whether the regulation is essential.
    pub fn essentiality(&self) -> Essentiality {
        self.essentiality
    }

    /// Sets the threshold. Whether the threshold fits the source variable is checked when the
    /// regulation enters a model ([`LogicalModel::add_regulation`](crate::LogicalModel::add_regulation)).
    pub fn with_threshold(mut self, threshold: Level) -> Self {
        self.threshold = Some(threshold);
        self
    }

    /// Sets the sign.
    pub fn with_sign(mut self, sign: Sign) -> Self {
        self.sign = sign;
        self
    }

    /// Sets the essentiality.
    pub fn with_essentiality(mut self, essentiality: Essentiality) -> Self {
        self.essentiality = essentiality;
        self
    }
}
