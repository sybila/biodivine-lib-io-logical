//! Conversions between the intermediate model and the file formats: the result, the report and
//! the options.

use crate::name::VariableName;

/// One entry of a conversion report: something the conversion dropped, rewrote or could not
/// express, with a stable code that says which kind of thing it is.
///
/// Codes are written in kebab-case, are stable across versions, and are listed in the
/// documentation of this crate. An entry names the variable it is about when it is about one,
/// and its message says what happened.
///
/// ```
/// use biodivine_lib_io_logical::{ReportEntry, VariableName};
///
/// let entry = ReportEntry::new(
///     "renamed",
///     Some(VariableName::new("a b").unwrap()),
///     "the name `a b` was rewritten to `a_b`",
/// );
/// assert_eq!(entry.code(), "renamed");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ReportEntry {
    code: String,
    variable: Option<VariableName>,
    message: String,
}

impl ReportEntry {
    /// An entry with the kebab-case `code`, the affected `variable` (if any) and a `message`
    /// saying what happened.
    pub fn new(
        code: impl Into<String>,
        variable: Option<VariableName>,
        message: impl Into<String>,
    ) -> Self {
        let code = code.into();
        debug_assert!(
            is_kebab_case(&code),
            "the report code {code:?} is not kebab-case: codes are stable, lowercase, \
             hyphen-separated words (for example `renamed`)"
        );
        ReportEntry {
            code,
            variable,
            message: message.into(),
        }
    }

    /// The stable kebab-case code of the entry.
    pub fn code(&self) -> &str {
        &self.code
    }

    /// The variable the entry is about, if it is about one.
    pub fn variable(&self) -> Option<&VariableName> {
        self.variable.as_ref()
    }

    /// What happened, in one sentence.
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl std::fmt::Display for ReportEntry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.variable {
            Some(variable) => write!(f, "[{}] {variable:?}: {}", self.code, self.message),
            None => write!(f, "[{}] {}", self.code, self.message),
        }
    }
}

/// Everything a conversion dropped, rewrote or could not express, in the order it was found.
///
/// A conversion that *would change the dynamics* of the model is not a success with a report:
/// it is a [`ConversionError`](crate::ConversionError), unless the options ask for it. Everything
/// else — a rewritten name, a dropped layout, an annotation without a target — is an entry here.
///
/// ```
/// use biodivine_lib_io_logical::{ConversionReport, ReportEntry, VariableName};
///
/// let report = ConversionReport::new(vec![ReportEntry::new(
///     "dropped-layout",
///     Some(VariableName::new("a").unwrap()),
///     "the layout of the source is not written",
/// )]);
/// assert!(!report.is_empty());
/// assert_eq!(report.entries().len(), 1);
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct ConversionReport {
    entries: Vec<ReportEntry>,
}

impl ConversionReport {
    /// A report holding `entries`, in the order given.
    pub fn new(entries: Vec<ReportEntry>) -> Self {
        ConversionReport { entries }
    }

    /// An empty report.
    pub fn empty() -> Self {
        ConversionReport::default()
    }

    /// The entries, in the order they were found.
    pub fn entries(&self) -> &[ReportEntry] {
        &self.entries
    }

    /// Whether nothing was dropped or rewritten.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// The result of a conversion: the converted value and the report of everything that was
/// dropped or rewritten on the way.
///
/// ```
/// use biodivine_lib_io_logical::{Conversion, ConversionReport, LogicalModel};
///
/// let conversion = Conversion::new(LogicalModel::new(), ConversionReport::empty());
/// assert!(conversion.value().variables().is_empty());
/// assert!(conversion.report().is_empty());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Conversion<T> {
    value: T,
    report: ConversionReport,
}

impl<T> Conversion<T> {
    /// A converted `value` with its `report`.
    pub fn new(value: T, report: ConversionReport) -> Self {
        Conversion { value, report }
    }

    /// The converted value.
    pub fn value(&self) -> &T {
        &self.value
    }

    /// The converted value, consuming the result.
    pub fn into_value(self) -> T {
        self.value
    }

    /// The report of everything the conversion dropped or rewrote.
    pub fn report(&self) -> &ConversionReport {
        &self.report
    }

    /// The report, consuming the result.
    pub fn into_report(self) -> ConversionReport {
        self.report
    }
}

/// What a conversion does with names the target format cannot express. The set is closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Renaming {
    /// Refuse: a conversion that meets a name the target cannot express is a
    /// [`ConversionError`](crate::ConversionError). This is the default, because rewriting a
    /// name changes what the output says.
    #[default]
    Refuse,
    /// Rewrite every such name injectively, and record the whole old-to-new mapping in the
    /// report.
    Allow,
}

/// What a conversion does when expressing the model in the target would change its *dynamics* —
/// which state selects which level, or which variables exist. The set is closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Dynamics {
    /// Refuse: a conversion that would change the dynamics is a
    /// [`ConversionError`](crate::ConversionError), never a success with a report. This is the
    /// default, because a conversion that changes what the model does is a different model.
    #[default]
    Forbid,
    /// Perform the conversion anyway; the report records every change the dynamics incurred.
    Allow,
}

/// The options of a conversion. Options structs grow through `with_*` methods and can never be
/// constructed with missing fields; the default is the strictest behaviour.
///
/// ```
/// use biodivine_lib_io_logical::{ConversionOptions, Dynamics, Renaming};
///
/// let options = ConversionOptions::new()
///     .with_renaming(Renaming::Allow)
///     .with_dynamics(Dynamics::Allow);
/// assert_eq!(options.renaming(), Renaming::Allow);
/// assert_eq!(options.dynamics(), Dynamics::Allow);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct ConversionOptions {
    renaming: Renaming,
    dynamics: Dynamics,
}

impl Default for ConversionOptions {
    fn default() -> Self {
        ConversionOptions {
            renaming: Renaming::Refuse,
            dynamics: Dynamics::Forbid,
        }
    }
}

impl ConversionOptions {
    /// The default options: names the target cannot express are refused, and a conversion that
    /// would change the dynamics is refused.
    pub fn new() -> Self {
        ConversionOptions::default()
    }

    /// What to do with names the target cannot express.
    pub fn renaming(&self) -> Renaming {
        self.renaming
    }

    /// What to do when the conversion would change the dynamics of the model.
    pub fn dynamics(&self) -> Dynamics {
        self.dynamics
    }

    /// Sets what to do with names the target cannot express.
    pub fn with_renaming(mut self, renaming: Renaming) -> Self {
        self.renaming = renaming;
        self
    }

    /// Sets what to do when the conversion would change the dynamics of the model.
    pub fn with_dynamics(mut self, dynamics: Dynamics) -> Self {
        self.dynamics = dynamics;
        self
    }
}

/// Whether `code` follows the kebab-case convention (see `biodivine_lib_io_core`); duplicated
/// from io-core, where it is private, for the debug-build check in [`ReportEntry::new`].
fn is_kebab_case(code: &str) -> bool {
    !code.is_empty()
        && code.split('-').all(|word| {
            !word.is_empty()
                && word
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        })
}
