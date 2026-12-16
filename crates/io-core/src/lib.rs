//! Shared building blocks for the Biodivine model I/O libraries: source spans, positions and
//! the input preparation that every text parser starts from.
//!
//! This crate is format-agnostic: it knows nothing about any particular model file format.
//!
//! - [`TextInput`] prepares an input for parsing: it removes a leading byte-order mark and
//!   resolves byte offsets to 1-based line and character columns exactly, for all three
//!   line-ending styles (LF, CRLF, CR) and for multi-byte characters.
//! - [`Span`] marks a range of bytes in the prepared text; [`Position`] is a 1-based line and
//!   a 1-based column, where the column counts characters, not bytes.

mod input;
mod span;

pub use crate::input::{LineEndings, TextInput};
pub use crate::span::{Position, Span};
