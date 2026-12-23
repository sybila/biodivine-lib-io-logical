//! The options and results of conversions: [`PyConversionOptions`], [`PyConversion`] and
//! [`PyReportEntry`].

use crate::convert::{repr, wrap_all};
use crate::errors::conversion_error;
use crate::logical::PyLogicalModel;
use crate::macros::{class, enumeration};
use biodivine_lib_io_logical::{
    Conversion, ConversionError, ConversionOptions, Dynamics, LogicalModel, Renaming, ReportEntry,
};
use pyo3::IntoPyObjectExt;
use pyo3::prelude::*;

enumeration! {
    /// What a conversion does with names that the format cannot express.
    "Renaming", PyRenaming(Renaming) {
        /// The conversion fails.
        Forbid,
        /// The names are changed, and each change is a part of the report. The new names are
        /// unique.
        Allow,
    }
}

enumeration! {
    /// What a conversion does when the format cannot express the behavior of the model.
    "Dynamics", PyDynamics(Dynamics) {
        /// The conversion fails.
        Preserve,
        /// The behavior can change, and each change is a part of the report.
        Change,
    }
}

class! {
    /// The options of a conversion from the common model to a file format.
    ///
    /// By default, a conversion fails when the format cannot express the names or the behavior of
    /// the model. The methods `with_*` return changed copies.
    frozen "ConversionOptions", PyConversionOptions(ConversionOptions);
    repr |it| format!("{:?}", it);
    properties {
        renaming: PyRenaming;
        dynamics: PyDynamics;
    }

    #[new]
    fn new() -> Self {
        ConversionOptions::default().into()
    }

    fn with_renaming(&self, renaming: PyRenaming) -> Self {
        self.inner.clone().with_renaming(renaming.into()).into()
    }

    fn with_dynamics(&self, dynamics: PyDynamics) -> Self {
        self.inner.clone().with_dynamics(dynamics.into()).into()
    }
}

class! {
    /// Something that a conversion changed or left out, or the reason why it failed.
    frozen "ReportEntry", PyReportEntry(ReportEntry);
    repr |it| repr("ReportEntry", it);
    properties {
        /// A stable identifier of the kind of the entry, such as `comments-dropped`.
        code: &str;
        /// The name of the variable that the entry is about, or `None` when there is no single one.
        variable: Option<&str> = |it| it.variable().map(|name| name.as_str());
        /// What happened.
        message: &str;
    }

    fn __str__(&self) -> String {
        self.inner.to_string()
    }
}

/// The result of a conversion: the new model, and a report of everything that was changed or left
/// out.
#[pyclass(module = "biodivine_sys.io_logical", name = "Conversion", frozen)]
#[derive(Debug)]
pub struct PyConversion {
    /// The new model. For MaBoSS, it is a pair of a `BndModel` and a `RunConfigModel`.
    /// This is always the same object, and not a copy.
    #[pyo3(get)]
    value: Py<PyAny>,
    /// A list of `ReportEntry` objects. It is empty when both models have the same content.
    #[pyo3(get)]
    report: Vec<PyReportEntry>,
}

/// Runs a conversion to the common model while other Python threads can run.
pub(crate) fn convert_from(
    py: Python<'_>,
    conversion: impl FnOnce() -> Result<Conversion<LogicalModel>, ConversionError> + Send,
) -> PyResult<PyConversion> {
    result(py, py.detach(conversion), PyLogicalModel::from)
}

/// Runs a conversion of the common model to a file format while other Python threads can run. The
/// function `wrap` puts the new model into its Python class.
pub(crate) fn convert_to<T: Send, P: for<'py> IntoPyObject<'py>>(
    py: Python<'_>,
    model: &PyLogicalModel,
    options: Option<&PyConversionOptions>,
    conversion: fn(&LogicalModel, &ConversionOptions) -> Result<Conversion<T>, ConversionError>,
    wrap: impl FnOnce(T) -> P,
) -> PyResult<PyConversion> {
    let options = options.map(|options| options.inner.clone());
    let options = options.unwrap_or_default();
    let converted = py.detach(|| conversion(&model.inner, &options));
    result(py, converted, wrap)
}

fn result<T, P: for<'py> IntoPyObject<'py>>(
    py: Python<'_>,
    conversion: Result<Conversion<T>, ConversionError>,
    wrap: impl FnOnce(T) -> P,
) -> PyResult<PyConversion> {
    let conversion = conversion.map_err(conversion_error)?;
    let report = wrap_all(conversion.report());
    let value = wrap(conversion.into_value()).into_py_any(py)?;
    Ok(PyConversion { value, report })
}
