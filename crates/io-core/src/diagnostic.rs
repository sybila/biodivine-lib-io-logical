use crate::input::TextInput;
use crate::span::{Position, Span};
use std::fmt::{self, Display};

/// How serious a diagnostic is.
///
/// The values are ordered from the most serious one to the least serious one. Only an error stops a
/// parse.
///
/// ```
/// use biodivine_lib_io_core::Severity;
///
/// assert!(Severity::Error < Severity::Warning && Severity::Warning < Severity::Info);
/// assert_eq!(Severity::Error.to_string(), "error");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Severity {
    /// The input cannot be parsed as stated; the whole parse fails.
    Error,
    /// The input parses, but something in it is unusual; the result carries the diagnostic as
    /// a warning.
    Warning,
    /// Nothing is wrong as far as it is known, but the reader should know about it. For example, a
    /// check could not find out if there is a problem.
    Info,
}

impl Severity {
    /// `true` for [`Severity::Error`].
    pub fn is_error(&self) -> bool {
        matches!(self, Severity::Error)
    }
}

impl Display for Severity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Severity::Error => f.write_str("error"),
            Severity::Warning => f.write_str("warning"),
            Severity::Info => f.write_str("info"),
        }
    }
}

/// One problem found in an input: what is wrong, where it is, and what was expected.
///
/// Every parser of this workspace reports its problems as diagnostics. A diagnostic carries:
///
/// - a **code**, a stable identifier in kebab-case (for example `unexpected-character`) that
///   programs can match on instead of the message text. Each crate lists its codes
///   in its documentation; the codes for expressions are in the [documentation of this crate](crate).
/// - a [`Severity`]: only an error fails the parse.
/// - a [`Span`] pointing at the offending source, and the [`Position`] of the start of that
///   span (1-based line and 1-based character column), resolved when the diagnostic is created.
/// - a **message** that says what is wrong and what was expected.
///
/// ```
/// use biodivine_lib_io_core::{Diagnostic, Position, Severity, Span, TextInput};
///
/// let input = TextInput::new("x = a $ b\n");
/// let offset = input.text().find('$').unwrap();
/// let span = Span::new(offset, offset + 1);
/// let diagnostic = Diagnostic::new(
///     "unexpected-character",
///     Severity::Error,
///     span,
///     input.position(span.start()),
///     "expected an operator or an operand, found `$`",
/// );
/// assert_eq!(diagnostic.position().to_string(), "1:7");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Diagnostic {
    code: String,
    severity: Severity,
    span: Span,
    position: Position,
    message: String,
}

impl Diagnostic {
    /// Creates a diagnostic.
    ///
    /// `position` should be the position of the start of `span` in the parsed text — typically
    /// what [`crate::TextInput::position`] returns for `span.start()`. Both are stored, because a
    /// diagnostic must be able to report its location on its own, without the parsed text.
    pub fn new(
        code: impl Into<String>,
        severity: Severity,
        span: Span,
        position: Position,
        message: impl Into<String>,
    ) -> Self {
        let code = code.into();
        debug_assert!(
            is_kebab_case(&code),
            "the diagnostic code {code:?} is not kebab-case: codes are stable, lowercase, \
             hyphen-separated words (for example `expression-too-deep`)"
        );
        Self {
            code,
            severity,
            span,
            position,
            message: message.into(),
        }
    }

    /// Creates a diagnostic about the part of `input` that `span` covers. The position is computed
    /// from the span.
    ///
    /// ```
    /// use biodivine_lib_io_core::{Diagnostic, Severity, Span, TextInput};
    ///
    /// let input = TextInput::new("a = 1\nb = ?\n");
    /// let span = Span::new(10, 11);
    /// let error = Diagnostic::at(&input, "invalid-value", Severity::Error, span, "not a number");
    /// assert_eq!(error.position().to_string(), "2:5");
    /// ```
    pub fn at(
        input: &TextInput,
        code: impl Into<String>,
        severity: Severity,
        span: Span,
        message: impl Into<String>,
    ) -> Self {
        Self::new(code, severity, span, input.position(span.start()), message)
    }

    /// The stable kebab-case code of the problem, for example `unexpected-character`.
    pub fn code(&self) -> &str {
        &self.code
    }

    /// How serious the problem is.
    pub fn severity(&self) -> Severity {
        self.severity
    }

    /// The span of the source the diagnostic points at.
    pub fn span(&self) -> Span {
        self.span
    }

    /// The 1-based line and 1-based character column of the start of [`Diagnostic::span`].
    pub fn position(&self) -> Position {
        self.position
    }

    /// What is wrong and what was expected.
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "[{severity}] {code}: {message} (line {line}, column {column})",
            severity = self.severity,
            code = self.code,
            message = self.message,
            line = self.position.line(),
            column = self.position.column(),
        )
    }
}

/// Whether `code` follows the kebab-case convention of diagnostic and report codes: one or more
/// lowercase words of ASCII letters and digits, separated by single hyphens. Used by the
/// debug-build check in [`Diagnostic::new`]; see the crate documentation for the convention.
fn is_kebab_case(code: &str) -> bool {
    !code.is_empty()
        && code.split('-').all(|word| {
            !word.is_empty()
                && word
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        })
}

#[cfg(test)]
mod kebab_tests {
    use super::is_kebab_case;

    #[test]
    fn kebab_case_words() {
        for code in ["a", "nesting-too-deep", "invalid-name", "b2a"] {
            assert!(is_kebab_case(code), "{code:?}");
        }
        for code in [
            "",
            "A",
            "a-b c",
            "-a",
            "a-",
            "a--b",
            "a_b",
            "derivationFailed",
        ] {
            assert!(!is_kebab_case(code), "{code:?}");
        }
    }
}
