use crate::span::{Position, Span, floor_boundary};
use std::fmt::{self, Display};

/// Which line-ending styles appear in a text.
///
/// A text may use more than one style; the flags then all report `true`. An empty text uses
/// none. Parsers usually do not need this — position tracking already handles every style — but
/// writers that preserve the look of the original file can ask for it.
///
/// ```
/// use biodivine_lib_io_core::TextInput;
///
/// let input = TextInput::new("one\ntwo\r\nthree\r");
/// let endings = input.line_endings();
/// assert!(endings.uses_lf());
/// assert!(endings.uses_crlf());
/// assert!(endings.uses_cr());
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct LineEndings {
    lf: bool,
    cr: bool,
    crlf: bool,
}

impl LineEndings {
    /// Whether a lone line feed (`\n`) appears in the text.
    pub fn uses_lf(&self) -> bool {
        self.lf
    }

    /// Whether a lone carriage return (`\r`) appears in the text.
    pub fn uses_cr(&self) -> bool {
        self.cr
    }

    /// Whether a carriage return followed by a line feed (`\r\n`) appears in the text.
    pub fn uses_crlf(&self) -> bool {
        self.crlf
    }
}

impl Display for LineEndings {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut styles = Vec::new();
        if self.crlf {
            styles.push("CRLF");
        }
        if self.lf {
            styles.push("LF");
        }
        if self.cr {
            styles.push("CR");
        }
        write!(f, "{}", styles.join(", "))
    }
}

/// Text prepared for parsing: a leading byte-order mark removed, and line and character
/// positions resolved exactly.
///
/// Every text-format parser in this workspace starts from a [`TextInput`], so that all formats
/// report positions the same way and none is tripped up by a byte-order mark. The preparation
/// only removes the mark; nothing else is normalised, and the text spans refer to is the one
/// returned by [`TextInput::text`]:
///
/// - A leading UTF-8 byte-order mark (U+FEFF) is removed. A mark before the first character
///   would otherwise become part of the first token of the file, which is how a BOM used to
///   turn the header line of a text format into data. Byte-order marks of UTF-16 encodings cannot appear
///   in a Rust `str`; code that reads bytes should decode first and strip such a mark on the
///   byte level before calling [`TextInput::new`].
/// - Line ends of all three styles (LF, CRLF and CR) are understood, and a `\r\n` pair counts
///   as one line end, not two. The original text is kept as it is, so spans stay exact for
///   every style; only the position bookkeeping normalises.
/// - Columns count characters (Unicode scalars), so a line that starts with multi-byte
///   characters still reports the column a human sees.
///
/// # Example
///
/// A small parser that checks that every line is of the form `name: value`, reporting every
/// malformed line together:
///
/// ```
/// use biodivine_lib_io_core::TextInput;
///
/// # fn main() {
/// let input = TextInput::new("alpha: 1\nbeta: 2\n");
/// // Positions of the values on the second line, for a diagnostic about them.
/// let offset = input.text().find('2').unwrap();
/// assert_eq!(input.position(offset).to_string(), "2:7");
/// # }
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextInput {
    text: String,
    /// Byte offset of the first character of every line, in `text`. Always starts with 0.
    line_starts: Vec<usize>,
    /// The number of characters that start before every [`BLOCK`]-th byte of `text`. With it, the
    /// time to resolve a position does not depend on the length of the line.
    chars_before_block: Vec<usize>,
    had_bom: bool,
    line_endings: LineEndings,
}

impl TextInput {
    /// Prepares `input` for parsing: removes a leading byte-order mark and indexes the lines.
    pub fn new(input: &str) -> Self {
        let (had_bom, body) = match input.strip_prefix('\u{FEFF}') {
            Some(rest) => (true, rest),
            None => (false, input),
        };

        let mut line_starts = vec![0];
        let mut line_endings = LineEndings::default();
        let bytes = body.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            match bytes[i] {
                b'\n' => {
                    line_starts.push(i + 1);
                    line_endings.lf = true;
                    i += 1;
                }
                b'\r' => {
                    if bytes.get(i + 1) == Some(&b'\n') {
                        line_starts.push(i + 2);
                        line_endings.crlf = true;
                        i += 2;
                    } else {
                        line_starts.push(i + 1);
                        line_endings.cr = true;
                        i += 1;
                    }
                }
                _ => i += 1,
            }
        }

        let mut chars_before_block = Vec::with_capacity(bytes.len() / BLOCK + 1);
        let mut chars = 0;
        for block in bytes.chunks(BLOCK) {
            chars_before_block.push(chars);
            chars += count_chars(block);
        }
        chars_before_block.push(chars);

        Self {
            text: body.to_owned(),
            line_starts,
            chars_before_block,
            had_bom,
            line_endings,
        }
    }

    /// The text to parse: the input with a leading byte-order mark removed, otherwise exactly
    /// as given. Spans and positions refer to this text.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Whether a byte-order mark was removed from the start of the input.
    pub fn had_bom(&self) -> bool {
        self.had_bom
    }

    /// Which line-ending styles the text uses.
    pub fn line_endings(&self) -> LineEndings {
        self.line_endings
    }

    /// The number of lines in the text. The text ends with a line end or not; in both cases the
    /// (possibly empty) remainder counts as one line, so `"a\n"` has 2 lines and `"a"` has 1.
    pub fn line_count(&self) -> usize {
        self.line_starts.len()
    }

    /// The lines of the text, each without its line end. The number of lines is
    /// [`TextInput::line_count`], so the last line of a text that ends with a line end is empty.
    ///
    /// ```
    /// use biodivine_lib_io_core::TextInput;
    ///
    /// let input = TextInput::new("one\r\ntwo\nthree");
    /// let lines: Vec<_> = input.lines().map(|line| line.text(input.text())).collect();
    /// assert_eq!(lines, [Some("one"), Some("two"), Some("three")]);
    /// ```
    pub fn lines(&self) -> impl Iterator<Item = Span> {
        let next_starts = self.line_starts.iter().skip(1).copied().map(Some);
        let next_starts = next_starts.chain([None]);
        self.line_starts
            .iter()
            .zip(next_starts)
            .map(|(&start, next)| {
                let Some(next) = next else {
                    return Span::new(start, self.text.len());
                };
                let line = &self.text[start..next];
                let line = line.strip_suffix('\n').unwrap_or(line);
                let line = line.strip_suffix('\r').unwrap_or(line);
                Span::new(start, start + line.len())
            })
    }

    /// The position of a byte offset in the prepared text, as a 1-based line and a 1-based
    /// character column.
    ///
    /// Offsets past the end of the text are clamped to its end; an offset that does not fall on
    /// a character boundary is treated as the largest character boundary at or before it, so
    /// the function never panics. Parsers obtain offsets from the tokens they scan, which are
    /// always on character boundaries.
    pub fn position(&self, byte_offset: usize) -> Position {
        // The last line start at or before the offset; `line_starts[0] == 0` guarantees there
        // is one.
        let index = self
            .line_starts
            .partition_point(|&start| start <= byte_offset)
            .saturating_sub(1);
        let line_start = self.line_starts[index];
        let offset = floor_boundary(&self.text, byte_offset);
        let column = 1 + self.chars_before(offset) - self.chars_before(line_start);
        Position::new(index + 1, column)
    }

    /// The number of characters that start before the given byte of the text.
    fn chars_before(&self, offset: usize) -> usize {
        let block = offset / BLOCK;
        let rest = &self.text.as_bytes()[block * BLOCK..offset];
        self.chars_before_block[block] + count_chars(rest)
    }
}

/// The distance of the bytes for which [`TextInput`] stores the number of characters before them.
const BLOCK: usize = 256;

/// The number of characters that start in a part of a UTF-8 text.
fn count_chars(bytes: &[u8]) -> usize {
    // The bytes `10xxxxxx` continue a character.
    bytes
        .iter()
        .filter(|&&b| b & 0b1100_0000 != 0b1000_0000)
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_input_has_one_empty_line() {
        let input = TextInput::new("");
        assert_eq!(input.text(), "");
        assert!(!input.had_bom());
        assert_eq!(input.line_count(), 1);
        assert_eq!(input.position(0), Position::new(1, 1));
    }

    #[test]
    fn lines_have_no_line_ends() {
        let lines = |text: &str| -> Vec<String> {
            let input = TextInput::new(text);
            let lines: Vec<_> = input.lines().collect();
            assert_eq!(lines.len(), input.line_count());
            let text = |line: &Span| line.text(input.text()).expect("a line").to_owned();
            lines.iter().map(text).collect()
        };
        assert_eq!(lines(""), [""]);
        assert_eq!(lines("a\n"), ["a", ""]);
        assert_eq!(lines("\u{FEFF}a\nβ\r\nc\rd"), ["a", "β", "c", "d"]);
        assert_eq!(lines("\n\r\n\r\r"), ["", "", "", "", ""]);
    }

    #[test]
    fn positions_are_exact_on_long_lines() {
        // Characters of one to four bytes, so that they cross the ends of the blocks.
        let text = "aβ→𝄞\n".to_owned() + &"aβ→𝄞".repeat(BLOCK);
        let input = TextInput::new(&text);
        for (index, (offset, _)) in text.char_indices().skip(5).enumerate() {
            assert_eq!(input.position(offset), Position::new(2, index + 1));
        }
        assert_eq!(input.position(text.len()), Position::new(2, 4 * BLOCK + 1));
        // An offset inside of a character belongs to that character.
        assert_eq!(input.position(text.len() - 1), Position::new(2, 4 * BLOCK));
        // The text ends exactly at the end of a block.
        let input = TextInput::new(&"a".repeat(BLOCK));
        assert_eq!(input.position(BLOCK), Position::new(1, BLOCK + 1));
    }

    #[test]
    fn bom_is_removed_and_remembered() {
        let input = TextInput::new("\u{FEFF}x: 1\n");
        assert!(input.had_bom());
        assert_eq!(input.text(), "x: 1\n");
        assert!(!TextInput::new("x: 1\n").had_bom());
        // A mark in the middle of the text is content, not a mark.
        let input = TextInput::new("a\u{FEFF}b");
        assert!(!input.had_bom());
        assert_eq!(input.text(), "a\u{FEFF}b");
    }

    #[test]
    fn positions_agree_for_all_line_styles() {
        let first = "one\ntwo\n";
        let crlf = "one\r\ntwo\r\n";
        let cr = "one\rtwo\r";
        for text in [first, crlf, cr] {
            let input = TextInput::new(text);
            // "two" starts on line 2, column 1 in every style.
            let offset = text.rfind("two").unwrap();
            assert_eq!(input.position(offset), Position::new(2, 1), "for {text:?}");
        }
    }

    #[test]
    fn crlf_counts_as_one_line_end() {
        let input = TextInput::new("a\r\nb\r\n");
        assert_eq!(input.line_count(), 3);
        assert_eq!(input.position(3), Position::new(2, 1));
        let endings = input.line_endings();
        assert!(endings.uses_crlf());
        assert!(!endings.uses_lf());
        assert!(!endings.uses_cr());
    }

    #[test]
    fn position_past_the_end_is_clamped() {
        let input = TextInput::new("ab\n");
        assert_eq!(input.position(99), Position::new(2, 1));
    }

    #[test]
    fn position_inside_a_multi_byte_character_is_floored() {
        // `ä` takes 2 bytes (0..2), `€` 3 bytes (2..5), the emoji 4 bytes (5..9), `x` 1 byte.
        let input = TextInput::new("ä€😀x");
        assert_eq!(input.position(2), Position::new(1, 2)); // the boundary where `€` starts
        assert_eq!(input.position(3), Position::new(1, 2)); // inside `€`: floored to its start
        assert_eq!(input.position(6), Position::new(1, 3)); // inside the emoji: floored
        assert_eq!(input.position(9), Position::new(1, 4)); // `x`
    }
}
