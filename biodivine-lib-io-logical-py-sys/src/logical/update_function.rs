//! The update functions of the common model: [`PyUpdateFunction`] and [`PyTerm`].

use super::PyCondition;
use super::condition::limit_depth;
use crate::convert::{unwrap_all, wrap_all};
use crate::macros::class;
use biodivine_lib_io_logical::{Level, Term, UpdateFunction};
use pyo3::PyResult;

class! {
    /// A part of an update function: a level, and the condition that selects it.
    frozen "Term", PyTerm(Term);
    repr |it| format!("{:?}", it);
    properties {
        level: u32 = |it| it.level().value();
        condition: PyCondition = |it| it.condition().clone().into();
    }

    #[new]
    fn new(level: u32, condition: PyCondition) -> Self {
        Term::new(Level::new(level), condition.into()).into()
    }
}

class! {
    /// An update function: a list of terms, of which the first one that holds is used, and the
    /// level that is selected when no term holds.
    frozen "UpdateFunction", PyUpdateFunction(UpdateFunction);
    repr |it| format!("{:?}", it);
    properties {
        terms: Vec<PyTerm> = |it| wrap_all(it.terms());
        /// The level that is selected when no term holds.
        default_level: u32 = |it| it.default_level().value();
    }

    #[new]
    fn new(terms: Vec<PyTerm>, default_level: u32) -> Self {
        UpdateFunction::new(unwrap_all(terms), Level::new(default_level)).into()
    }

    /// Creates the function of a Boolean variable that is 1 exactly when the condition holds.
    #[staticmethod]
    fn boolean(condition: PyCondition) -> Self {
        UpdateFunction::boolean(condition.into()).into()
    }

    /// The condition under which the function selects the given level or a higher one.
    fn selects_at_least(&self, level: u32) -> PyResult<PyCondition> {
        limit_depth(self.inner.selects_at_least(Level::new(level)))
    }
}
