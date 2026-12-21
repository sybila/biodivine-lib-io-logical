//! A randomized check that the span-to-position mapping of `TextInput` and `Span` agrees with
//! an independent computation, on multi-byte text with mixed line ends.
//!
//! The generator is a fixed-seed xorshift, so the test is deterministic and needs no external
//! property-testing crate.

use biodivine_lib_io_core::{Position, Span, TextInput};

/// xorshift64 with a fixed seed: deterministic, so a failure is always reproducible.
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed | 1) // never zero: xorshift would stay at zero
    }

    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn below(&mut self, n: usize) -> usize {
        let v = self.next() % u64::try_from(n).expect("n fits in u64");
        usize::try_from(v).expect("v < n, so v fits in usize")
    }
}

/// An independent computation of the position of an offset: a plain walk over the characters,
/// structured differently from the library (which binary-searches a line index). The offset
/// must already be floored to a character boundary.
fn reference_position(text: &str, offset: usize) -> Position {
    let mut line = 1;
    let mut column = 1;
    let mut chars = text.char_indices().peekable();
    while let Some(&(i, ch)) = chars.peek() {
        if i >= offset {
            break;
        }
        chars.next();
        match ch {
            '\r' => {
                // A CR ends a line; a CR immediately followed by LF is one line end. The pair
                // only ends the line when the whole pair is at or before the offset.
                let pair_ends_before = match chars.peek() {
                    Some(&(next_i, '\n')) => next_i < offset,
                    _ => true, // a lone CR: its end (i + 1) is <= offset because i < offset
                };
                if pair_ends_before {
                    if matches!(chars.peek(), Some(&(_, '\n'))) {
                        chars.next();
                    }
                    line += 1;
                    column = 1;
                } else {
                    // The offset is the LF byte of a CRLF pair: it belongs to this line, and
                    // the CR counts as one of its characters.
                    column += 1;
                }
            }
            '\n' => {
                line += 1;
                column = 1;
            }
            _ => column += 1,
        }
    }
    Position::new(line, column)
}

/// The largest character boundary at or before `offset`, computed here independently of the
/// library's own helper.
fn floor_boundary(text: &str, offset: usize) -> usize {
    let mut offset = offset.min(text.len());
    while !text.is_char_boundary(offset) {
        offset -= 1;
    }
    offset
}

#[test]
fn test_span_position_agrees_with_an_independent_computation() {
    let pieces = [
        "a", "b", " ", "=", "β", "ä", "€", "😀", "ω", "\n", "\r\n", "\r", "x y",
    ];
    let mut rng = Rng::new(0x5EED_1234_ABCD_0001);
    for round in 0..300 {
        let text: String = (0..8 + rng.below(40))
            .map(|_| pieces[rng.below(pieces.len())])
            .collect();
        // The generated text may start with a BOM; prepare it the way a parser would.
        let input = TextInput::new(&text);
        let prepared = input.text();
        for _ in 0..16 {
            // Offsets both on and off character boundaries; the library floors, and so does
            // the reference (via the explicit floor below).
            let raw = rng.below(prepared.len() + 1);
            let offset = floor_boundary(prepared, raw);
            let expected = reference_position(prepared, offset);
            assert_eq!(
                input.position(raw),
                expected,
                "TextInput::position mismatch, round {round}, text {prepared:?}, offset {raw}"
            );
            assert_eq!(
                Span::new(offset, offset + rng.below(5)).position(prepared),
                expected,
                "Span::position mismatch, round {round}, text {prepared:?}, offset {raw}"
            );
        }
    }
}

#[test]
fn test_line_count_matches_the_reference_walk() {
    let mut rng = Rng::new(0x0BAD_F00D_1234_5678);
    for round in 0..100 {
        let text: String = (0..rng.below(30))
            .map(|_| ["a", "β", "\n", "\r\n", "\r"][rng.below(5)])
            .collect();
        let input = TextInput::new(&text);
        // The independent reference walk, run to the very end of the text, gives the number
        // of lines.
        let lines = reference_position(&text, text.len()).line();
        assert_eq!(input.line_count(), lines, "round {round}, text {text:?}");
        // And the position of the very end is the last line.
        assert_eq!(
            input.position(text.len()).line(),
            input.line_count(),
            "round {round}, text {text:?}"
        );
    }
}
