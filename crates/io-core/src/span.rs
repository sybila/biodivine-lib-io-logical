use std::fmt::{self, Display};

/// A position in a text: a 1-based line and a 1-based column.
///
/// The column counts Unicode scalars (characters), not bytes and not grapheme clusters: the
/// first character of a line has column 1, whatever its byte length. This is the column reported
/// by diagnostics and by the Python bindings.
///
/// This `Position` is the *location in a file* that a diagnostic reports. It is a different
/// concept from the `Position` of `biodivine-lib-io-logical`, which is a variable's place in a
/// linear order defined by its source; the two never meet in one signature.
///
/// ```
/// use biodivine_lib_io_core::Position;
///
/// let p = Position::new(3, 5);
/// assert_eq!(p.line(), 3);
/// assert_eq!(p.column(), 5);
/// assert_eq!(p.to_string(), "3:5");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Position {
    line: usize,
    column: usize,
}

impl Position {
    /// Creates a position from a 1-based line and a 1-based column.
    pub fn new(line: usize, column: usize) -> Self {
        Self { line, column }
    }

    /// The 1-based line number.
    pub fn line(&self) -> usize {
        self.line
    }

    /// The 1-based column, counted in characters (Unicode scalars), not bytes.
    pub fn column(&self) -> usize {
        self.column
    }
}

impl Display for Position {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.line, self.column)
    }
}

/// A range of bytes in a text, used to point diagnostics at the offending source.
///
/// The offsets are byte offsets into the text the spans were created for — for parsers of this
/// workspace, the text of a [`crate::TextInput`], which has had its byte-order mark removed.
/// A span may be empty (`start == end`); it then marks a single point, which is where a
/// diagnostic about a missing or misplaced token points.
///
/// ```
/// use biodivine_lib_io_core::{Position, Span};
///
/// let text = "a & (b | !c)";
/// let span = Span::new(5, 10);
/// assert_eq!(span.text(text), Some("b | !"));
/// assert_eq!(span.position(text), Position::new(1, 6));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Span {
    start: usize,
    end: usize,
}

impl Span {
    /// Creates a span covering the bytes `start..end`. If the two offsets are given in the
    /// wrong order they are swapped, so that a span always covers a well-defined range.
    pub fn new(start: usize, end: usize) -> Self {
        Self {
            start: start.min(end),
            end: start.max(end),
        }
    }

    /// The offset of the first byte of the span.
    pub fn start(&self) -> usize {
        self.start
    }

    /// The offset just past the last byte of the span; equal to [`Span::start`] for an empty
    /// span.
    pub fn end(&self) -> usize {
        self.end
    }

    /// The position of the start of the span in `text`, as a 1-based line and a 1-based
    /// character column.
    ///
    /// `text` must be the text the span refers to (the one its byte offsets were measured
    /// against). Offsets past the end of `text` are clamped to its end; an offset that does not
    /// fall on a character boundary is treated as the largest character boundary at or before
    /// it, so the function never panics.
    pub fn position(&self, text: &str) -> Position {
        let mut chars = text.char_indices().peekable();
        let mut line = 1;
        let mut line_start = 0;
        while let Some(&(i, ch)) = chars.peek() {
            if i >= self.start {
                break;
            }
            chars.next();
            if ch == '\r' {
                // A CR ends a line; a CR followed by LF is one line end, not two. An offset
                // inside a CRLF pair (the LF byte) still belongs to the line before it.
                let crlf = matches!(chars.peek(), Some(&(j, '\n')) if j == i + 1);
                if crlf {
                    chars.next();
                }
                let next = i + 1 + usize::from(crlf);
                if next <= self.start {
                    line += 1;
                    line_start = next;
                }
            } else if ch == '\n' {
                line += 1;
                line_start = i + 1;
            }
        }
        let column_start = floor_boundary(text, self.start);
        let column = 1 + text[line_start..column_start].chars().count();
        Position::new(line, column)
    }

    /// The span without the whitespace at its start and end.
    ///
    /// When all of the text is whitespace, the result is an empty span at its end. A span that does
    /// not fit `source` (see [`Span::text`]) is returned as it is.
    ///
    /// ```
    /// use biodivine_lib_io_core::Span;
    ///
    /// let text = "x,  a & b ";
    /// assert_eq!(Span::new(2, 10).trim(text), Span::new(4, 9));
    /// ```
    pub fn trim(&self, source: &str) -> Span {
        let Some(text) = self.text(source) else {
            return *self;
        };
        let start = self.end - text.trim_start().len();
        Span::new(start, start + text.trim().len())
    }

    /// The part of `source` that the span covers.
    ///
    /// Returns `None` if the span does not lie inside `source`, or if either offset falls on a
    /// byte that is not a character boundary; spans created by parsers from tokens of valid
    /// UTF-8 text always satisfy this.
    pub fn text<'a>(&self, source: &'a str) -> Option<&'a str> {
        source.get(self.start..self.end)
    }
}

/// The largest character boundary at or before `offset`.
pub(crate) fn floor_boundary(text: &str, offset: usize) -> usize {
    let mut offset = offset.min(text.len());
    while !text.is_char_boundary(offset) {
        offset -= 1;
    }
    offset
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_needs_a_span_on_character_boundaries_inside_the_source() {
        assert_eq!(Span::new(0, 2).text("ä"), Some("ä"));
        assert_eq!(Span::new(0, 1).text("ä"), None);
        assert_eq!(Span::new(1, 2).text("ä"), None);
        assert_eq!(Span::new(0, 3).text("ä"), None);
    }
}
