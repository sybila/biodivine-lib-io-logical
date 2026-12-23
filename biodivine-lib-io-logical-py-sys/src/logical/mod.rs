//! The common model: [`PyLogicalModel`] and its parts.

mod annotations;
mod condition;
mod function_symbol;
mod model;
mod regulation;
mod update_function;
mod variable;

pub use annotations::{PyAnnotation, PyAnnotations, PyPerson};
pub use condition::{PyComparisonOperator, PyCondition, PyLevelExpression};
pub use function_symbol::PyFunctionSymbol;
pub use model::{PyLogicalModel, PyValidationIssue};
pub use regulation::{PyEssentiality, PyRegulation, PySign};
pub use update_function::{PyTerm, PyUpdateFunction};
pub use variable::PyVariable;

use pyo3::prelude::*;

/// Adds the content of this module to the Python module.
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<PyLogicalModel>()?;
    module.add_class::<PyVariable>()?;
    module.add_class::<PyUpdateFunction>()?;
    module.add_class::<PyTerm>()?;
    module.add_class::<PyCondition>()?;
    module.add_class::<PyComparisonOperator>()?;
    module.add_class::<PyLevelExpression>()?;
    module.add_class::<PyFunctionSymbol>()?;
    module.add_class::<PyRegulation>()?;
    module.add_class::<PySign>()?;
    module.add_class::<PyEssentiality>()?;
    module.add_class::<PyAnnotations>()?;
    module.add_class::<PyAnnotation>()?;
    module.add_class::<PyPerson>()?;
    module.add_class::<PyValidationIssue>()
}
