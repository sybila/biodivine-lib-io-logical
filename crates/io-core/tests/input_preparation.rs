//! Input preparation: byte-order marks (defect D2), line ends and multi-byte columns.

use biodivine_lib_io_core::{Position, Span, TextInput};

/// A toy parser used to show that preparation does not corrupt what the parser sees: it
/// collects the whitespace-separated tokens of the first line.
fn first_line_tokens(input: &TextInput) -> Vec<&str> {
    input
        .text()
        .lines()
        .next()
        .unwrap_or("")
        .split_whitespace()
        .collect()
}

/// D2: a byte-order mark before the header of a file used to become part of the first token,
/// so a `.bnet` header line was misread as data. Preparation removes the mark, and the parser
/// sees the header exactly as intended.
#[test]
fn test_d2_leading_bom_is_removed_and_parsing_is_not_corrupted() {
    let content = "targets factors\nx y\n";
    let prepared = TextInput::new(content);
    assert!(!prepared.had_bom());
    assert_eq!(prepared.text(), content);

    let with_bom = TextInput::new(&format!("\u{FEFF}{content}"));
    assert!(with_bom.had_bom());
    // The BOM is gone; the text is exactly the content.
    assert_eq!(with_bom.text(), content);
    // A parser over the prepared input sees the header, not a phantom `\u{FEFF}targets` token.
    assert_eq!(first_line_tokens(&with_bom), first_line_tokens(&prepared));
    assert_eq!(first_line_tokens(&with_bom), vec!["targets", "factors"]);
    // Without preparation the first token would carry the mark — the defect this test guards.
    assert_ne!(
        content
            .lines()
            .next()
            .unwrap()
            .split_whitespace()
            .next()
            .unwrap(),
        "\u{FEFF}targets"
    );
}

/// D2 together with the other preparation duties: positions stay right on the line the BOM
/// was on and on the lines after it, for every line-end style.
#[test]
fn test_d2_bom_line_and_following_lines_have_correct_positions() {
    for (style, join) in [("lf", "\n"), ("crlf", "\r\n"), ("cr", "\r")] {
        let text = format!("\u{FEFF}first{join}second{join}third{join}");
        let input = TextInput::new(&text);
        assert!(input.had_bom(), "style {style}");
        assert_eq!(input.text(), format!("first{join}second{join}third{join}"));
        // "second" starts on line 2, column 1 in every style.
        let offset = input.text().find("second").unwrap();
        assert_eq!(input.position(offset), Position::new(2, 1), "style {style}");
        let offset = input.text().find("third").unwrap();
        assert_eq!(input.position(offset), Position::new(3, 1), "style {style}");
        // A span on the BOM line points at column 1 of line 1.
        let offset = input.text().find("first").unwrap();
        assert_eq!(
            Span::new(offset, offset + 5).position(input.text()),
            Position::new(1, 1)
        );
    }
}

/// Content after line k gets the same 1-based line and column whether the file uses LF, CRLF
/// or CR line ends.
#[test]
fn test_line_column_is_the_same_for_lf_crlf_and_cr() {
    let prefix = "alpha beta\n.gamma δ";
    let expected_line = 3;
    let expected_column = 3; // after the two-character prefix `ω=`
    for join in ["\n", "\r\n", "\r"] {
        let text = format!("{prefix}{join}ω=42{join}");
        let input = TextInput::new(&text);
        let offset = input.text().rfind("42").unwrap();
        assert_eq!(
            input.position(offset),
            Position::new(expected_line, expected_column),
            "line ends {join:?}"
        );
        // The whole third line, as a span, starts at column 1.
        let start = input.text().rfind("ω").unwrap();
        assert_eq!(
            Span::new(start, start + 5).position(input.text()),
            Position::new(expected_line, 1),
            "line ends {join:?}"
        );
    }
}

/// Columns count characters, not bytes: a line of multi-byte characters still reports the
/// column a human sees.
#[test]
fn test_column_counts_characters_not_bytes() {
    let text = "β är 😃 x = 1\n";
    let input = TextInput::new(text);
    // Characters before `x`: β, space, ä, r, space, emoji, space -> column 8.
    let offset = input.text().find('x').unwrap();
    assert_eq!(input.position(offset), Position::new(1, 8));
    // Bytes before `x`: 2 + 1 + 2 + 1 + 1 + 4 + 1 = 12, so byte offsets and columns differ.
    assert_eq!(offset, 12);
    assert_eq!(
        Span::new(offset, offset + 1).position(input.text()),
        Position::new(1, 8)
    );
    assert_eq!(Span::new(offset, offset + 1).text(input.text()), Some("x"));
}

/// The line-end styles a text uses are reported for writers that preserve the original look.
#[test]
fn test_line_endings_styles_are_recorded() {
    let endings = TextInput::new("a\r\nb\rc\nd").line_endings();
    assert!(endings.uses_crlf());
    assert!(endings.uses_cr());
    assert!(endings.uses_lf());
    assert_eq!(endings.to_string(), "CRLF, LF, CR");

    let endings = TextInput::new("a\nb\n").line_endings();
    assert!(endings.uses_lf());
    assert!(!endings.uses_cr());
    assert!(!endings.uses_crlf());

    assert_eq!(TextInput::new("").line_endings().to_string(), "");
}

/// A mark in the middle of the text is content, not a mark; only a leading one is removed.
#[test]
fn test_bom_in_the_middle_is_kept() {
    let input = TextInput::new("a\u{FEFF}b");
    assert!(!input.had_bom());
    assert_eq!(input.text(), "a\u{FEFF}b");
    // The mark counts as one character for the column of what follows.
    assert_eq!(input.position(4), Position::new(1, 3));
}
