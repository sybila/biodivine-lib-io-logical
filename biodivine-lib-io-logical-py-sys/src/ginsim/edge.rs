//! The edges of a GINsim model: [`PyGinsimEdge`] and [`PyGinsimSign`].

use super::{PyGinsimAnnotation, PyGinsimXmlElement};
use crate::convert::wrap_all;
use crate::errors::model_error;
use crate::macros::{class, enumeration};
use biodivine_lib_io_ginsim::{Edge, Sign};
use pyo3::prelude::*;

enumeration! {
    /// The effect of an edge.
    "GinsimSign", PyGinsimSign(Sign) {
        /// The source activates the target.
        Positive,
        /// The source inhibits the target.
        Negative,
        /// The source has both effects.
        Dual,
        /// The effect is not known.
        Unknown,
    }
}

class! {
    /// An influence of one variable on another one.
    mutable "GinsimEdge", PyGinsimEdge(Edge);
    repr |it| format!("GinsimEdge({:?}, {:?})", it.source(), it.target());
    properties {
        /// The identifier, which parameters use, or `None`.
        id: Option<&str>;
        source: &str;
        target: &str;
        /// The lowest level of the source for which the edge is active, or `None`.
        min_level: Option<u32>;
        /// The highest level of the source for which the edge is active, or `None`.
        max_level: Option<u32>;
        /// The sign, or `None`. Some edges have `effects` instead.
        sign: Option<PyGinsimSign> = |it| it.sign().map(Into::into);
        annotation: PyGinsimAnnotation;
        /// The whole content of the edge in the file.
        element: PyGinsimXmlElement = |it| it.element().clone().into();
        /// The elements in this edge that the format does not define.
        unknown_elements: Vec<PyGinsimXmlElement> = |it| wrap_all(it.unknown_elements());
    }

    /// Creates an edge with the identifier `source:target`, without levels and without a sign.
    #[new]
    fn new(source: &str, target: &str) -> PyResult<Self> {
        Ok(Edge::new(source, target).map_err(model_error)?.into())
    }

    fn set_id(&mut self, id: &str) -> PyResult<()> {
        self.inner.set_id(id).map_err(model_error)
    }

    fn set_min_level(&mut self, level: Option<u32>) {
        self.inner.set_min_level(level);
    }

    fn set_max_level(&mut self, level: Option<u32>) {
        self.inner.set_max_level(level);
    }

    /// Sets or removes the sign. This also removes the effects.
    fn set_sign(&mut self, sign: Option<PyGinsimSign>) {
        self.inner.set_sign(sign.map(Into::into));
    }

    /// The signs for different levels of the source, as pairs of a level and a sign.
    #[getter]
    fn effects(&self) -> Vec<(u32, PyGinsimSign)> {
        let effects = self.inner.effects();
        effects.map(|(level, sign)| (level, sign.into())).collect()
    }

    fn set_annotation(&mut self, annotation: PyGinsimAnnotation) {
        self.inner.set_annotation(annotation.into());
    }
}
