//! The influences between variables: [`PyRegulation`], [`PySign`] and [`PyEssentiality`].

use crate::convert::name;
use crate::macros::{class, enumeration};
use biodivine_lib_io_logical::{Essentiality, Level, Regulation, Sign};
use pyo3::prelude::*;

enumeration! {
    /// The effect of a regulation: how the target may change when the level of the source increases.
    ///
    /// When the source has no influence, every sign is correct, also `Dual`.
    "Sign", PySign(Sign) {
        /// The target never decreases (activation).
        Positive,
        /// The target never increases (inhibition).
        Negative,
        /// The target increases in some states and decreases in others.
        Dual,
        /// The model has no requirement for the effect.
        Unrestricted,
    }
}

enumeration! {
    /// Whether the update function of the target depends on the source of a regulation.
    "Essentiality", PyEssentiality(Essentiality) {
        /// The function depends on the source.
        Essential,
        /// The function does not depend on the source.
        Inessential,
        /// The model has no requirement: the function can depend on the source, but it does not
        /// have to.
        Unrestricted,
    }
}

class! {
    /// An influence of one variable on another one.
    ///
    /// The methods `with_*` return changed copies.
    frozen "Regulation", PyRegulation(Regulation);
    repr |it| format!("{:?}", it);
    properties {
        source: &str = |it| it.source().as_str();
        target: &str = |it| it.target().as_str();
        /// The level of the source from which the regulation is active, or `None`.
        threshold: Option<u32> = |it| it.threshold().map(Level::value);
        sign: PySign;
        essentiality: PyEssentiality;
    }

    /// Creates a regulation without a threshold, and with an unrestricted sign and essentiality.
    #[new]
    fn new(source: &str, target: &str) -> PyResult<Self> {
        Ok(Regulation::new(name(source)?, name(target)?).into())
    }

    fn with_threshold(&self, threshold: u32) -> Self {
        let threshold = Level::new(threshold);
        self.inner.clone().with_threshold(threshold).into()
    }

    fn with_sign(&self, sign: PySign) -> Self {
        self.inner.clone().with_sign(sign.into()).into()
    }

    fn with_essentiality(&self, essentiality: PyEssentiality) -> Self {
        let essentiality = essentiality.into();
        self.inner.clone().with_essentiality(essentiality).into()
    }
}
