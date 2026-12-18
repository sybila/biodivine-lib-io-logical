//! The comments of the two files of the format, as part of the model.

use std::fmt::{self, Display};

/// The kind of a comment, by the way it is written.
///
/// A `.bnd` file writes three kinds of comment; a `.cfg` file writes the first two.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CommentKind {
    /// A line comment, written `//` followed by the text up to the end of the line.
    Line,
    /// A block comment, written `/*` followed by the text up to `*/`. The text may hold line
    /// breaks.
    Block,
    /// A hash comment, written `#` at the beginning of a line followed by the text up to the end
    /// of the line. Only a `.bnd` file has them.
    Hash,
}

/// A comment of a `.bnd` or `.cfg` file, kept in the model so that writing the model back gives
/// the file it came from.
///
/// The text is what follows the opening of the comment and precedes its end or the end of the
/// line, exactly as written — a trailing carriage return of a CRLF file included. A comment is
/// an element of the model like any declaration: the order of the comments and the declarations
/// is the order of the file, and [`crate::BndModel`] and [`crate::RunConfigModel`] keep them
/// apart from the content they surround only by that order.
///
/// ```
/// use biodivine_lib_io_maboss::{Comment, CommentKind};
///
/// let comment = Comment::line(" a note");
/// assert_eq!(comment.kind(), CommentKind::Line);
/// assert_eq!(comment.text(), " a note");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Comment {
    kind: CommentKind,
    text: String,
}

impl Comment {
    /// A line comment written `//` followed by `text`.
    pub fn line(text: impl Into<String>) -> Self {
        Self {
            kind: CommentKind::Line,
            text: text.into(),
        }
    }

    /// A block comment written `/*` followed by `text` and `*/`. The text is kept as written,
    /// line breaks included.
    pub fn block(text: impl Into<String>) -> Self {
        Self {
            kind: CommentKind::Block,
            text: text.into(),
        }
    }

    /// A hash comment written `#` at the beginning of a line followed by `text`. Only a `.bnd`
    /// file has hash comments; a `.cfg` file writes the `#` of its population marker instead,
    /// which the model rejects as a population model.
    pub fn hash(text: impl Into<String>) -> Self {
        Self {
            kind: CommentKind::Hash,
            text: text.into(),
        }
    }

    /// The kind of the comment: how it is written.
    pub fn kind(&self) -> CommentKind {
        self.kind
    }

    /// The text of the comment, exactly as written between the opening and the end of the
    /// comment.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The comment the lexer read: the kind says which syntax it was written with, and the text
    /// is the span the lexer marked.
    pub(crate) fn with_span(kind: CommentKind, text: &str) -> Self {
        Self {
            kind,
            text: text.to_owned(),
        }
    }
}

impl Display for Comment {
    /// Writes the comment in its own syntax, followed by a line break. The comment stands at the
    /// beginning of a line, which every kind of comment requires or allows.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.kind {
            CommentKind::Line => writeln!(f, "//{}", self.text),
            CommentKind::Block => writeln!(f, "/*{}*/", self.text),
            CommentKind::Hash => writeln!(f, "#{}", self.text),
        }
    }
}
