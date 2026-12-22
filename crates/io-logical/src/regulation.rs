use crate::{Level, VariableName};

/// The effect of a regulation: how the target changes when the level of the source increases.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub enum Sign {
    /// The target increases (activation).
    Positive,
    /// The target decreases (inhibition).
    Negative,
    /// The target increases in some states and decreases in others.
    Dual,
    /// The model does not say.
    #[default]
    Unknown,
}

/// Whether the target of a regulation really depends on the source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub enum Essentiality {
    /// The update function of the target depends on the source.
    Essential,
    /// The update function of the target does not have to depend on the source.
    NotEssential,
    /// The model does not say.
    #[default]
    Unknown,
}

/// A regulation: the statement that one variable influences another one.
///
/// Regulations describe the structure of a model. They do not change its behavior, which is given
/// by the update functions.
///
/// ```
/// use biodivine_lib_io_logical::{Essentiality, Level, Regulation, Sign, VariableName};
///
/// let source = VariableName::new("cI").expect("not empty");
/// let target = VariableName::new("cro").expect("not empty");
/// let regulation = Regulation::new(source, target)
///     .with_sign(Sign::Negative)
///     .with_threshold(Level::new(2));
/// assert_eq!(regulation.threshold(), Some(Level::new(2)));
/// assert_eq!(regulation.essentiality(), Essentiality::Unknown);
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
    /// Creates a regulation without a threshold, and with an unknown sign and essentiality.
    pub fn new(source: VariableName, target: VariableName) -> Self {
        Self {
            source,
            target,
            threshold: None,
            sign: Sign::Unknown,
            essentiality: Essentiality::Unknown,
        }
    }

    /// Sets the threshold.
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

    /// The variable that influences the target.
    pub fn source(&self) -> &VariableName {
        &self.source
    }

    /// The variable that is influenced.
    pub fn target(&self) -> &VariableName {
        &self.target
    }

    /// The level of the source from which the regulation is active, if the model gives one.
    pub fn threshold(&self) -> Option<Level> {
        self.threshold
    }

    /// The effect of the regulation.
    pub fn sign(&self) -> Sign {
        self.sign
    }

    /// Whether the target really depends on the source.
    pub fn essentiality(&self) -> Essentiality {
        self.essentiality
    }

    pub(crate) fn rename(&mut self, rename: impl Fn(&VariableName) -> VariableName) {
        self.source = rename(&self.source);
        self.target = rename(&self.target);
    }
}
