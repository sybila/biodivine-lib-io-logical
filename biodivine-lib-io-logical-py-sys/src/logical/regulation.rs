//! The influences between variables: [`PyRegulation`], [`PySign`] and [`PyEssentiality`].

use crate::convert::name;
use crate::macros::{class, enumeration};
use biodivine_lib_io_logical::{Essentiality, Level, Regulation, Sign};
use pyo3::prelude::*;

enumeration! {
    /// The effect of a regulation.
    "Sign", PySign(Sign) {
        /// A higher level of the source can only increase the level of the target.
        Positive,
        /// A higher level of the source can only decrease the level of the target.
        Negative,
        /// The source has both effects, depending on the state.
        Dual,
        /// The effect is not known.
        Unknown,
    }
}

enumeration! {
    /// Whether the target of a regulation really depends on the source.
    "Essentiality", PyEssentiality(Essentiality) {
        /// The target depends on the source.
        Essential,
        /// The target does not have to depend on the source.
        NotEssential,
        /// The model does not say it.
        Unknown,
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

    /// Creates a regulation without a threshold, and with an unknown sign and essentiality.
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
