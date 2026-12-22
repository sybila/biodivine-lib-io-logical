use crate::diagnostic::Diagnostic;

/// The failure of a parse: every diagnostic the parser found, together.
///
/// The parser of a file format recovers at the next line or element and keeps going, so that one
/// call tells the user about the problems in the whole file. Within one expression,
/// [`parse_expression`](crate::parse_expression) stops at the first syntax problem, because the
/// later ones are often only its consequences. If at least one [`crate::Severity::Error`] diagnostic was found, the
/// parse fails with a [`ParseError`] holding **all** diagnostics — errors and warnings alike,
/// in the order they were found. Warnings without any error are not a failure: they come back
/// in the [`crate::Parsed`] value instead.
///
/// A [`ParseError`] can therefore never be empty: the only way to construct one needs at least
/// one diagnostic.
///
/// ```
/// use biodivine_lib_io_core::{ParseError, Severity, Span, Diagnostic};
///
/// let first = Diagnostic::new(
///     "unexpected-character",
///     Severity::Error,
///     Span::new(3, 4),
///     biodivine_lib_io_core::Position::new(1, 4),
///     "expected an identifier, found `$`",
/// );
/// let second = Diagnostic::new(
///     "unexpected-end-of-input",
///     Severity::Error,
///     Span::new(8, 8),
///     biodivine_lib_io_core::Position::new(1, 9),
///     "expected a rule, found the end of the input",
/// );
/// let error = ParseError::single(first).joined_with(vec![second]);
/// assert_eq!(error.diagnostics().len(), 2);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{}", self.rendered())]
pub struct ParseError {
    /// Never empty; see the constructors.
    diagnostics: Vec<Diagnostic>,
}

impl ParseError {
    /// Creates an error holding `diagnostics`, in the order they were found.
    ///
    /// Returns `None` if `diagnostics` is empty: a failed parse always has at least one
    /// diagnostic, so an empty list means the input actually parsed and the caller has a bug.
    /// For the common case of a single diagnostic, [`ParseError::single`] is shorter.
    pub fn new(diagnostics: Vec<Diagnostic>) -> Option<Self> {
        (!diagnostics.is_empty()).then_some(Self { diagnostics })
    }

    /// Creates an error holding exactly one diagnostic.
    pub fn single(diagnostic: Diagnostic) -> Self {
        Self {
            diagnostics: vec![diagnostic],
        }
    }

    /// Appends `more` diagnostics to a copy of `self`, returning the joined error. This is how
    /// a parser that collects diagnostics in several passes merges them; the result keeps the
    /// never-empty invariant.
    pub fn joined_with(&self, more: Vec<Diagnostic>) -> Self {
        let mut diagnostics = self.diagnostics.clone();
        diagnostics.extend(more);
        Self { diagnostics }
    }

    /// All diagnostics of the failed parse, errors and warnings, in the order they were found.
    /// The list is never empty.
    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }

    /// The first diagnostic, which exists because the list never is empty.
    pub fn first(&self) -> &Diagnostic {
        &self.diagnostics[0]
    }

    fn rendered(&self) -> String {
        self.diagnostics
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n")
    }
}

impl From<Diagnostic> for ParseError {
    fn from(diagnostic: Diagnostic) -> Self {
        Self::single(diagnostic)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Position, Severity, Span};

    fn diagnostic(code: &str, line: usize, column: usize) -> Diagnostic {
        Diagnostic::new(
            code,
            Severity::Error,
            Span::new(0, 1),
            Position::new(line, column),
            "test diagnostic",
        )
    }

    #[test]
    fn empty_construction_is_rejected() {
        assert!(ParseError::new(Vec::new()).is_none());
        let error = ParseError::new(vec![diagnostic("a-code", 1, 1)]).unwrap();
        assert_eq!(error.diagnostics().len(), 1);
    }

    #[test]
    fn display_lists_every_diagnostic_on_its_own_line() {
        let error = ParseError::new(vec![
            diagnostic("first-code", 1, 2),
            diagnostic("second-code", 3, 4),
        ])
        .unwrap();
        let text = error.to_string();
        assert_eq!(text.lines().count(), 2);
        assert!(text.contains("first-code"));
        assert!(text.contains("(line 1, column 2)"));
        assert!(text.contains("second-code"));
        assert!(text.contains("(line 3, column 4)"));
    }

    #[test]
    fn joined_with_keeps_everything() {
        let error = ParseError::single(diagnostic("only", 1, 1));
        let error = error.joined_with(vec![diagnostic("two", 2, 1), diagnostic("three", 3, 1)]);
        assert_eq!(error.diagnostics().len(), 3);
        assert_eq!(error.first().code(), "only");
    }

    #[test]
    fn error_is_a_std_error() {
        let error: Box<dyn std::error::Error + Send + Sync> =
            Box::new(ParseError::single(diagnostic("code", 1, 1)));
        assert!(error.to_string().contains("code"));
    }
}
