use crate::{Annotations, Level, VariableName};

/// The effect of a regulation: how the target may change when the level of the source increases.
///
/// The sign describes the influence that the source has. When the source has no influence, every
/// sign is correct, also [`Sign::Dual`]. [`Essentiality`] says if there has to be an influence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub enum Sign {
    /// The target never decreases (activation).
    Positive,
    /// The target never increases (inhibition).
    Negative,
    /// The target increases in some states and decreases in others.
    Dual,
    /// The model has no requirement for the effect.
    #[default]
    Unrestricted,
}

/// Whether the update function of the target depends on the source of a regulation.
///
/// A function depends on a variable when the level of the variable changes the result in at least
/// one state. It is not enough that the variable occurs in the function: `a & (b | !b)` does not
/// depend on `b`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub enum Essentiality {
    /// The function depends on the source.
    Essential,
    /// The function does not depend on the source. For example, the regulation is described in the
    /// literature, but it has no influence in this model.
    Inessential,
    /// The model has no requirement: the function can depend on the source, but it does not have to.
    #[default]
    Unrestricted,
}

/// A regulation: the statement that one variable influences another one.
///
/// Regulations describe the structure of a model. They do not change its behavior, which is given
/// by the update functions. The [`Sign`] and the [`Essentiality`] are requirements for the update
/// function of the target. When the function is known, it either meets them or not. When the
/// function is missing or has uninterpreted functions, they restrict which functions are possible.
/// [`LogicalModel::validate`](crate::LogicalModel::validate) reports the known functions that do not
/// meet them.
///
/// With a threshold, the requirements are about the difference between the threshold and the level
/// before it. Without a threshold, they are about all levels of the source together. A model can have
/// several regulations with the same source and target, but each needs a different threshold.
///
/// ```
/// use biodivine_lib_io_logical::{Essentiality, Level, Regulation, Sign, variable_name};
///
/// let regulation = Regulation::new(variable_name!("cI"), variable_name!("cro"))
///     .with_sign(Sign::Negative)
///     .with_threshold(2);
/// assert_eq!(regulation.threshold(), Some(Level::new(2)));
/// assert_eq!(regulation.essentiality(), Essentiality::Unrestricted);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Regulation {
    source: VariableName,
    target: VariableName,
    threshold: Option<Level>,
    sign: Sign,
    essentiality: Essentiality,
    annotations: Annotations,
}

impl Regulation {
    /// Creates a regulation without a threshold, and with an unrestricted sign and essentiality.
    pub fn new(source: VariableName, target: VariableName) -> Self {
        Self {
            source,
            target,
            threshold: None,
            sign: Sign::Unrestricted,
            essentiality: Essentiality::Unrestricted,
            annotations: Annotations::new(),
        }
    }

    /// Sets the threshold.
    pub fn with_threshold(mut self, threshold: impl Into<Level>) -> Self {
        self.threshold = Some(threshold.into());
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

    /// The threshold, unless it is zero. This is the lowest level, so it would not say anything.
    pub(crate) fn effective_threshold(&self) -> Option<Level> {
        self.threshold.filter(|it| *it > Level::ZERO)
    }

    /// The effect of the regulation.
    pub fn sign(&self) -> Sign {
        self.sign
    }

    /// Whether the target depends on the source.
    pub fn essentiality(&self) -> Essentiality {
        self.essentiality
    }

    /// The annotations of the regulation.
    pub fn annotations(&self) -> &Annotations {
        &self.annotations
    }

    /// The annotations of the regulation, for changing them.
    pub fn annotations_mut(&mut self) -> &mut Annotations {
        &mut self.annotations
    }

    pub(crate) fn rename(&mut self, rename: impl Fn(&VariableName) -> VariableName) {
        self.source = rename(&self.source);
        self.target = rename(&self.target);
    }
}
