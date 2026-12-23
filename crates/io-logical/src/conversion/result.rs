use crate::VariableName;
use std::error::Error;
use std::fmt::{self, Display};

/// Something that a conversion changed or left out, or the reason why it failed.
///
/// Each format lists the codes of its entries in the documentation of its module.
///
/// ```
/// use biodivine_lib_io_logical::bnet;
/// use biodivine_lib_io_bnet::BnetModel;
///
/// let file = "targets, factors\n# The first gene.\na, !a\n";
/// let model: BnetModel = file.parse().expect("valid");
/// let conversion = bnet::to_logical(&model).expect("not probabilistic");
///
/// let entry = &conversion.report()[0];
/// assert_eq!(entry.code(), "comments-dropped");
/// assert_eq!(entry.variable(), None);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ReportEntry {
    code: &'static str,
    variable: Option<VariableName>,
    message: String,
}

impl ReportEntry {
    pub(crate) fn new(
        code: &'static str,
        variable: Option<&VariableName>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            code,
            variable: variable.cloned(),
            message: message.into(),
        }
    }

    /// A stable identifier of the kind of this entry. Programs can use it instead of the message.
    pub fn code(&self) -> &'static str {
        self.code
    }

    /// The variable that this entry is about, if there is a single one. When the conversion changes
    /// the names of variables, this can be the new name.
    pub fn variable(&self) -> Option<&VariableName> {
        self.variable.as_ref()
    }

    /// What happened.
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl Display for ReportEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(variable) = &self.variable {
            write!(f, "`{variable}`: ")?;
        }
        write!(f, "{} [{}]", self.message, self.code)
    }
}

/// The result of a successful conversion: the converted model, and a report of everything that was
/// changed or left out.
///
/// ```
/// use biodivine_lib_io_logical::bnet;
/// use biodivine_lib_io_bnet::BnetModel;
///
/// let model: BnetModel = "targets, factors\na, !a\n".parse().expect("valid");
/// let conversion = bnet::to_logical(&model).expect("not probabilistic");
/// assert!(conversion.report().is_empty());
/// assert_eq!(conversion.into_value().variables().len(), 1);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Conversion<T> {
    value: T,
    report: Vec<ReportEntry>,
}

impl<T> Conversion<T> {
    pub(crate) fn new(value: T, report: Vec<ReportEntry>) -> Self {
        Self { value, report }
    }

    /// The converted model.
    pub fn value(&self) -> &T {
        &self.value
    }

    /// The converted model, without the report.
    pub fn into_value(self) -> T {
        self.value
    }

    /// Everything that was changed or left out. The list is empty when the converted model has the
    /// same content as the original one.
    pub fn report(&self) -> &[ReportEntry] {
        &self.report
    }
}

/// The reasons why a model cannot be converted. There is always at least one.
///
/// ```
/// use biodivine_lib_io_logical::bnet;
/// use biodivine_lib_io_bnet::BnetModel;
///
/// let file = "targets, factors, probabilities\na, !a, 0.5\na, 1, 0.5\n";
/// let model: BnetModel = file.parse().expect("valid");
/// let error = bnet::to_logical(&model).expect_err("the model is probabilistic");
/// assert_eq!(error.reasons()[0].code(), "probabilistic-model");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConversionError {
    reasons: Vec<ReportEntry>,
}

impl ConversionError {
    /// Returns `None` when there are no reasons.
    pub(crate) fn new(reasons: Vec<ReportEntry>) -> Option<Self> {
        (!reasons.is_empty()).then_some(Self { reasons })
    }

    /// All reasons that were found.
    pub fn reasons(&self) -> &[ReportEntry] {
        &self.reasons
    }
}

impl Display for ConversionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the model cannot be converted: ")?;
        for (index, reason) in self.reasons.iter().enumerate() {
            let separator = if index == 0 { "" } else { "; " };
            write!(f, "{separator}{reason}")?;
        }
        Ok(())
    }
}

impl Error for ConversionError {}
