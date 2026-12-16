//! Shared building blocks for the Biodivine model I/O libraries: diagnostics, source spans,
//! the input preparation that every text parser starts from, and the parsed-value wrapper.
//!
//! This crate is format-agnostic: it knows nothing about any particular model file format, and
//! defines no diagnostic codes of its own. The format crates (`biodivine-lib-io-aeon`,
//! `biodivine-lib-io-bnet` and their siblings) build their parsers on the types here and
//! define the kebab-case codes of their diagnostics, listing them in their own documentation.
//!
//! # The pieces
//!
//! - [`TextInput`] prepares an input for parsing: it removes a leading byte-order mark and
//!   resolves byte offsets to 1-based line and character columns exactly, for all three
//!   line-ending styles (LF, CRLF, CR) and for multi-byte characters.
//! - [`Span`] marks a range of bytes in the prepared text; [`Position`] is a 1-based line and
//!   a 1-based column, where the column counts characters, not bytes.
//! - [`Diagnostic`] is one problem: a stable kebab-case code, a [`Severity`], the span and
//!   position of the problem, and a message saying what is wrong and what was expected.
//! - [`ParseError`] is the failure of a parse and holds **all** diagnostics found, never just
//!   the first; it can never be empty. [`Parsed`] is the success type and carries the
//!   warnings of a parse that succeeded with complaints.
//!
//! # How a parser uses these
//!
//! A parser recovers at the next line or element instead of stopping at the first problem, and
//! returns all diagnostics together:
//!
//! ```
//! use biodivine_lib_io_core::{Diagnostic, Parsed, ParseError, Severity, Span, TextInput};
//!
//! // A toy parser: every non-empty line must be of the form `name = value`.
//! fn parse_rules(input_text: &str) -> Result<Parsed<Vec<String>>, ParseError> {
//!     let input = TextInput::new(input_text);
//!     let mut names = Vec::new();
//!     let mut errors = Vec::new();
//!     let mut offset = 0;
//!     for line in input.text().split('\n') {
//!         let trimmed = line.trim_end_matches(['\n', '\r', ' ']);
//!         if !trimmed.is_empty() {
//!             match trimmed.split_once('=') {
//!                 Some((name, _)) => names.push(name.to_owned()),
//!                 None => {
//!                     let span = Span::new(offset, offset + trimmed.len());
//!                     errors.push(Diagnostic::new(
//!                         "missing-equals",
//!                         Severity::Error,
//!                         span,
//!                         input.position(span.start()),
//!                         "expected `=` between the name and the value",
//!                     ));
//!                 }
//!             }
//!         }
//!         offset += line.len() + 1; // plus the `\n` that `split` removed
//!     }
//!     match ParseError::new(errors) {
//!         Some(error) => Err(error),
//!         None => Ok(Parsed::new(names, Vec::new())),
//!     }
//! }
//!
//! # parse_rules("a = 1\nb = 2\n").unwrap();
//! let error = parse_rules("a = 1\nbroken\nalso broken\n").unwrap_err();
//! assert_eq!(error.diagnostics().len(), 2);
//! assert_eq!(error.diagnostics()[1].position().to_string(), "3:1");
//! ```
//!
//! # Diagnostic codes
//!
//! This crate defines no diagnostic codes. Each format crate defines its own and lists them in
//! its crate documentation, as the workspace guidelines require.

mod diagnostic;
mod input;
mod parse_error;
mod parsed;
mod span;

pub use crate::diagnostic::{Diagnostic, Severity};
pub use crate::input::{LineEndings, TextInput};
pub use crate::parse_error::ParseError;
pub use crate::parsed::Parsed;
pub use crate::span::{Position, Span};
