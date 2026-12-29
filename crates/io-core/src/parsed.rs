use crate::diagnostic::Diagnostic;
use crate::parse_error::ParseError;

/// The success of a parse that can succeed with complaints: the parsed value, and the warnings
/// the parser accepted the input with.
///
/// A parse either fails with a [`crate::ParseError`], which holds every diagnostic of the
/// failed input, or succeeds with a [`Parsed`] value whose `warnings` list may be empty.
///
/// ```
/// use biodivine_lib_io_core::{Diagnostic, Parsed, Position, Severity, Span};
///
/// let warning = Diagnostic::new(
///     "unknown-option",
///     Severity::Warning,
///     Span::new(0, 3),
///     Position::new(1, 1),
///     "the option `xyz` is not known and was ignored",
/// );
/// let parsed = Parsed::new(42, vec![warning]);
/// assert_eq!(*parsed.value(), 42);
/// assert_eq!(parsed.warnings().len(), 1);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parsed<T> {
    value: T,
    warnings: Vec<Diagnostic>,
}

impl<T> Parsed<T> {
    /// Creates a parsed value with the warnings the parse accepted it with.
    pub fn new(value: T, warnings: Vec<Diagnostic>) -> Self {
        Self { value, warnings }
    }

    /// The result of a parse that found `diagnostics`: a failure with all of them if at least one
    /// is an error, and otherwise the value with the non-error diagnostics.
    ///
    /// ```
    /// use biodivine_lib_io_core::{Diagnostic, Parsed, Severity, Span, TextInput};
    ///
    /// let input = TextInput::new("x");
    /// let at = |severity| Diagnostic::at(&input, "some-code", severity, Span::new(0, 1), "text");
    ///
    /// assert!(Parsed::from_diagnostics(42, vec![at(Severity::Warning)]).is_ok());
    /// let error = Parsed::from_diagnostics(42, vec![at(Severity::Warning), at(Severity::Error)]);
    /// assert_eq!(error.unwrap_err().diagnostics().len(), 2);
    /// ```
    ///
    /// # Errors
    ///
    /// Returns a [`ParseError`] when `diagnostics` contain an error.
    pub fn from_diagnostics(value: T, diagnostics: Vec<Diagnostic>) -> Result<Self, ParseError> {
        if diagnostics.iter().all(|item| !item.severity().is_error()) {
            return Ok(Self::new(value, diagnostics));
        }
        Err(ParseError::new(diagnostics).expect("there is at least one error"))
    }

    /// The parsed value.
    pub fn value(&self) -> &T {
        &self.value
    }

    /// The parsed value, by value.
    pub fn into_value(self) -> T {
        self.value
    }

    /// The non-error diagnostics of the parse, in the order they were found. Empty for a clean
    /// parse.
    pub fn warnings(&self) -> &[Diagnostic] {
        &self.warnings
    }
}
