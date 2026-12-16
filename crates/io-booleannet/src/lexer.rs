//! The line lexer of the BooleanNet format.
//!
//! The token rules are the ones of the reference implementation,
//! `reference/booleannet/booleannet/tokenizer.py`, reproduced exactly:
//!
//! - an identifier is `[a-zA-Z_\+\-][a-zA-Z_0-9\+\-]*`, scanned greedily, and the words `and`,
//!   `or`, `not`, `True`, `False` and `Random` are then recognised as reserved words (the
//!   `reserved` map and `t_ID` of the reference);
//! - a rank label is `[0-9][0-9]*:` (`t_LABEL`);
//! - a number is `[\+-]*\d+\.?\d*` (`t_NUMBER`) — but because the reference lexer tries the
//!   identifier rule before the number rule, a leading `+` or `-` always makes an identifier
//!   (`-5` is one identifier, not a negative number);
//! - `(`, `)`, `*`, `=` and `,` are single-character tokens (`t_LPAREN`, `t_RPAREN`, `t_ASSIGN`,
//!   `t_EQUAL`, `t_COMMA`);
//! - spaces and tabs are ignored (`t_ignore`), and a `#` starts a comment that runs to the end
//!   of the line (`t_ignore_COMMENT`).
//!
//! A character that starts no token is a lexical error with a position; scanning continues
//! after it, so one line reports all of its lexical problems. The parser additionally recovers
//! at the next line after a bad statement.

use biodivine_lib_io_core::{Diagnostic, Severity, Span, TextInput};

/// The kind of a token, after the reserved-word recognition of the reference lexer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Kind {
    /// A rank label, `[0-9][0-9]*:`; the text covers the digits and the colon.
    Label,
    /// An identifier that is not a reserved word.
    Identifier,
    /// One of the reserved words `True`, `False` and `Random`.
    State,
    /// The reserved word `and`.
    And,
    /// The reserved word `or`.
    Or,
    /// The reserved word `not`.
    Not,
    /// A numeric literal, `[\+-]*\d+\.?\d*` when it is reached (a leading sign makes an
    /// identifier, so in practice only digits start one).
    Number,
    /// `(`.
    LeftParenthesis,
    /// `)`.
    RightParenthesis,
    /// The update marker `*` (`t_ASSIGN` of the reference).
    Assign,
    /// `=` (`t_EQUAL` of the reference).
    Equal,
    /// `,`.
    Comma,
}

impl Kind {
    /// The name of the kind as the reference lexer spells it; used by the comparison harness
    /// against the reference tokenizer (a test, not part of the library).
    #[cfg(test)]
    pub(crate) fn reference_name(&self) -> &'static str {
        match self {
            Kind::Label => "LABEL",
            Kind::Identifier => "ID",
            Kind::State => "STATE",
            Kind::And => "AND",
            Kind::Or => "OR",
            Kind::Not => "NOT",
            Kind::Number => "NUMBER",
            Kind::LeftParenthesis => "LPAREN",
            Kind::RightParenthesis => "RPAREN",
            Kind::Assign => "ASSIGN",
            Kind::Equal => "EQUAL",
            Kind::Comma => "COMMA",
        }
    }
}

/// One token: its kind and the range of bytes it covers in the whole file text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Tok {
    pub(crate) kind: Kind,
    /// Byte offset of the token start in the whole file text (after the line was located).
    pub(crate) start: usize,
    /// Byte offset just past the token end.
    pub(crate) end: usize,
}

/// What the lexing of one (already trimmed) statement line produced.
#[derive(Debug)]
pub(crate) struct LexedLine {
    /// The tokens before the comment, in order, with absolute spans.
    pub(crate) tokens: Vec<Tok>,
    /// The text after the `#` that ended the line, when the line had one.
    pub(crate) comment: Option<String>,
    /// The lexical problems of the line, with absolute positions.
    pub(crate) errors: Vec<Diagnostic>,
}

/// Lexes one statement line.
///
/// `base` is the byte offset of `line` in the text of `input`, and `line` is the trimmed text
/// of the line (its tokens never cover leading or trailing whitespace). This mirrors the
/// reference, which strips every line and tokenizes it on its own (`util.split` and
/// `Lexer.tokenize_line`).
pub(crate) fn lex_line(input: &TextInput, base: usize, line: &str) -> LexedLine {
    let mut tokens: Vec<Tok> = Vec::new();
    let mut errors: Vec<Diagnostic> = Vec::new();
    let mut comment = None;
    let mut i = 0;

    while i < line.len() {
        let c = line[i..].chars().next().expect("i is a character boundary");

        // `t_ignore = ' \t'`.
        if c == ' ' || c == '\t' {
            i += 1;
            continue;
        }

        // `t_ignore_COMMENT = r'\#.*'`: the rest of the line is a comment.
        if c == '#' {
            comment = Some(line[i + 1..].to_owned());
            break;
        }

        // `t_ID`, tried first (as in the reference): identifiers may start and continue with
        // `+` and `-`, so `-5` and `+-2` are identifiers, not numbers.
        if is_id_first(c) {
            let mut end = i + c.len_utf8();
            while let Some(next) = line[end..].chars().next() {
                if is_id_follow(next) {
                    end += next.len_utf8();
                } else {
                    break;
                }
            }
            let word = &line[i..end];
            let kind = match word {
                "and" => Kind::And,
                "or" => Kind::Or,
                "not" => Kind::Not,
                "True" | "False" | "Random" => Kind::State,
                _ => Kind::Identifier,
            };
            tokens.push(Tok {
                kind,
                start: base + i,
                end: base + end,
            });
            i = end;
            continue;
        }

        // Digits: `t_LABEL` is tried before `t_NUMBER` (the reference doctest confirms that
        // `1:` is one LABEL), then the number.
        if c.is_ascii_digit() {
            let mut end = i;
            while end < line.len() && line.as_bytes()[end].is_ascii_digit() {
                end += 1;
            }
            if line.as_bytes().get(end) == Some(&b':') {
                tokens.push(Tok {
                    kind: Kind::Label,
                    start: base + i,
                    end: base + end + 1,
                });
                i = end + 1;
                continue;
            }
            // `t_NUMBER = r"[\+-]*\d+\.?\d*"`: the optional fraction of a number that starts
            // with a digit.
            if line.as_bytes().get(end) == Some(&b'.') {
                end += 1;
                while end < line.len() && line.as_bytes()[end].is_ascii_digit() {
                    end += 1;
                }
            }
            tokens.push(Tok {
                kind: Kind::Number,
                start: base + i,
                end: base + end,
            });
            i = end;
            continue;
        }

        // The single-character tokens.
        let kind = match c {
            '(' => Kind::LeftParenthesis,
            ')' => Kind::RightParenthesis,
            '*' => Kind::Assign,
            '=' => Kind::Equal,
            ',' => Kind::Comma,
            _ => {
                // Nothing matched: the reference lexer calls `t_error` and stops; this lexer
                // reports the character and scans on, so that one line yields all of its
                // lexical problems.
                errors.push(Diagnostic::new(
                    "unexpected-character",
                    Severity::Error,
                    Span::new(base + i, base + i + c.len_utf8()),
                    input.position(base + i),
                    format!(
                        "expected a name, a number, a rank label, `and`, `or`, `not`, `True`, \
                         `False`, `Random`, `*`, `=`, `(`, `)` or `,`, found `{c}`"
                    ),
                ));
                i += c.len_utf8();
                continue;
            }
        };
        tokens.push(Tok {
            kind,
            start: base + i,
            end: base + i + c.len_utf8(),
        });
        i += c.len_utf8();
        continue;
    }

    LexedLine {
        tokens,
        comment,
        errors,
    }
}

/// The first character of an identifier: `[a-zA-Z_\+\-]`.
fn is_id_first(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_' || c == '+' || c == '-'
}

/// A character after the first of an identifier: `[a-zA-Z_0-9\+\-]`.
fn is_id_follow(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '+' || c == '-'
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lexes `line` and returns the `(reference name, text)` pairs, as the comparison harness
    /// and the tests phrase them.
    fn toks(line: &str) -> Vec<(&'static str, String)> {
        let input = TextInput::new(line);
        let lexed = lex_line(&input, 0, line);
        assert!(lexed.errors.is_empty(), "unexpected lexer errors");
        lexed
            .tokens
            .iter()
            .map(|t| (t.kind.reference_name(), line[t.start..t.end].to_owned()))
            .collect()
    }

    #[test]
    fn identifiers_and_reserved_words() {
        // The reserved map is applied after the greedy identifier scan, so `andy` is one
        // identifier and not `and` followed by `y`.
        assert_eq!(
            toks("andy nor notx Truely FalsePositive Randomly"),
            [
                ("ID", "andy".into()),
                ("ID", "nor".into()),
                ("ID", "notx".into()),
                ("ID", "Truely".into()),
                ("ID", "FalsePositive".into()),
                ("ID", "Randomly".into()),
            ]
        );
        assert_eq!(
            toks("and or not True False Random"),
            [
                ("AND", "and".into()),
                ("OR", "or".into()),
                ("NOT", "not".into()),
                ("STATE", "True".into()),
                ("STATE", "False".into()),
                ("STATE", "Random".into()),
            ]
        );
    }

    #[test]
    fn names_with_plus_and_minus() {
        // The reference identifier class includes `+` and `-`, also as the first character.
        assert_eq!(
            toks("Ca2+c IL-2 -x +y _z A_B"),
            [
                ("ID", "Ca2+c".into()),
                ("ID", "IL-2".into()),
                ("ID", "-x".into()),
                ("ID", "+y".into()),
                ("ID", "_z".into()),
                ("ID", "A_B".into()),
            ]
        );
        // A leading sign makes an identifier, never a number: the identifier rule is tried
        // before the number rule.
        assert_eq!(toks("-5"), [("ID", "-5".into())]);
        assert_eq!(toks("+-2"), [("ID", "+-2".into())]);
    }

    #[test]
    fn labels_numbers_and_punctuation() {
        assert_eq!(
            toks("1: A* = B"),
            [
                ("LABEL", "1:".into()),
                ("ID", "A".into()),
                ("ASSIGN", "*".into()),
                ("EQUAL", "=".into()),
                ("ID", "B".into()),
            ]
        );
        assert_eq!(toks("007:"), [("LABEL", "007:".into())]);
        assert_eq!(toks("12."), [("NUMBER", "12.".into())]);
        assert_eq!(toks("12.5"), [("NUMBER", "12.5".into())]);
        assert_eq!(
            toks("(1, 2, 3)"),
            [
                ("LPAREN", "(".into()),
                ("NUMBER", "1".into()),
                ("COMMA", ",".into()),
                ("NUMBER", "2".into()),
                ("COMMA", ",".into()),
                ("NUMBER", "3".into()),
                ("RPAREN", ")".into()),
            ]
        );
    }

    #[test]
    fn comments_run_to_the_end_of_the_line() {
        let input = TextInput::new("A = B # note");
        let lexed = lex_line(&input, 0, "A = B # note");
        assert!(lexed.errors.is_empty());
        assert_eq!(lexed.tokens.len(), 3);
        assert_eq!(lexed.comment.as_deref(), Some(" note"));
    }

    #[test]
    fn unknown_characters_are_reported_and_scanning_continues() {
        let input = TextInput::new("A ! B ? C");
        let lexed = lex_line(&input, 0, "A ! B ? C");
        assert_eq!(lexed.errors.len(), 2);
        assert_eq!(lexed.errors[0].code(), "unexpected-character");
        assert_eq!(lexed.errors[0].position().line(), 1);
        assert_eq!(lexed.errors[0].position().column(), 3);
        assert_eq!(
            lexed.tokens.iter().map(|t| t.kind).collect::<Vec<_>>(),
            [Kind::Identifier, Kind::Identifier, Kind::Identifier,]
        );
    }

    #[test]
    fn positions_are_absolute() {
        // The line starts at offset 10 of the whole text; token spans cover the whole text.
        let input = TextInput::new("0123456789A = B");
        let lexed = lex_line(&input, 10, "A = B");
        assert_eq!(lexed.tokens[0].start, 10);
        assert_eq!(lexed.tokens[0].end, 11);
        assert_eq!(lexed.tokens[2].start, 14);
        assert_eq!(lexed.tokens[2].end, 15);
    }
}
#[cfg(test)]
mod reference_comparison {
    //! Compares this lexer with the reference implementation of the BooleanNet format.
    //!
    //! `test-inputs/tokenizer_reference.py` reproduces the token rules of
    //! `reference/booleannet/booleannet/tokenizer.py` without importing it; these tests run it
    //! on every edge-case fixture (always) and on every corpus file (when `BIODIVINE_CORPUS` is
    //! set) and compare the token streams line by line. See `test-inputs/README.md`.

    use super::*;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    /// Runs the reference script and returns its output, one string per line.
    fn reference_stream(path: &Path) -> Vec<String> {
        let script =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("test-inputs/tokenizer_reference.py");
        let output = Command::new("python3").arg(script).arg(path).output();
        let Ok(output) = output else {
            eprintln!(
                "skipping the lexer comparison: python3 is not available ({})",
                path.display()
            );
            return Vec::new();
        };
        assert!(
            output.status.success(),
            "the reference script failed on {}: {}",
            path.display(),
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout)
            .lines()
            .map(str::to_owned)
            .collect()
    }

    /// Computes the token stream of `path` in the same shape as the reference script.
    fn our_stream(path: &Path) -> Vec<String> {
        let text = std::fs::read_to_string(path)
            .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()));
        // The script removes a leading byte-order mark, as the parser of this crate does.
        let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
        let mut out = Vec::new();
        for (number, raw) in text.split('\n').enumerate() {
            let raw = raw.strip_suffix('\r').unwrap_or(raw);
            // The reference reader strips every line and drops the empty ones and the comments.
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let lexed = lex_line(&TextInput::new(line), 0, line);
            // The reference lexer stops at the first unknown character; truncate at it, so the
            // two streams stay comparable.
            let first_error = lexed
                .errors
                .iter()
                .find(|error| error.code() == "unexpected-character")
                .map(|error| error.span().start())
                .unwrap_or(usize::MAX);
            let errored = first_error != usize::MAX;
            let tokens: Vec<String> = lexed
                .tokens
                .iter()
                .filter(|token| token.start < first_error)
                .map(|token| {
                    format!(
                        "{}={}",
                        token.kind.reference_name(),
                        &line[token.start..token.end]
                    )
                })
                .collect();
            out.push(format!(
                "{}\t{}\t{}",
                number + 1,
                tokens.join(" "),
                usize::from(errored)
            ));
        }
        out
    }

    /// Compares the two streams of one file, with a diagnosable failure message.
    fn compare(path: &Path) {
        let reference = reference_stream(path);
        if reference.is_empty() {
            // python3 was missing; the test reported itself as skipped.
            return;
        }
        let ours = our_stream(path);
        assert_eq!(
            ours.len(),
            reference.len(),
            "{}: a different number of lines",
            path.display()
        );
        for (index, (ours, reference)) in ours.iter().zip(&reference).enumerate() {
            assert_eq!(
                ours,
                reference,
                "{}: line {} differs\n  ours:      {ours}\n  reference: {reference}",
                path.display(),
                index + 1
            );
        }
    }

    fn sorted_files(directory: &Path) -> Vec<PathBuf> {
        let mut files: Vec<PathBuf> = std::fs::read_dir(directory)
            .unwrap_or_else(|error| panic!("cannot read {}: {error}", directory.display()))
            .map(|entry| entry.expect("a directory entry").path())
            .filter(|path| path.is_file())
            .collect();
        // A deterministic order, independently of the file system.
        files.sort();
        assert!(!files.is_empty(), "no files in {}", directory.display());
        files
    }

    #[test]
    fn the_lexer_agrees_with_the_reference_tokenizer_on_the_edge_cases() {
        let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("test-inputs/edge_cases");
        for path in sorted_files(&directory) {
            compare(&path);
        }
    }

    #[test]
    fn the_lexer_agrees_with_the_reference_tokenizer_on_the_corpus() {
        let Ok(corpus) = std::env::var("BIODIVINE_CORPUS") else {
            eprintln!(
                "skipping the corpus lexer comparison: set BIODIVINE_CORPUS to the corpus \
                 directory (e.g. /sandbox/reference/corpus)"
            );
            return;
        };
        let root = Path::new(&corpus);
        assert!(
            root.is_dir(),
            "BIODIVINE_CORPUS={corpus} is not a directory"
        );
        let mut checked = 0;
        let mut entries: Vec<_> = std::fs::read_dir(root)
            .expect("the corpus directory is readable")
            .map(|entry| entry.expect("a directory entry").path())
            .collect();
        entries.sort(); // deterministic order, independently of the file system
        for dir in entries {
            let path = dir.join("model.booleannet.txt");
            if !path.is_file() {
                continue;
            }
            compare(&path);
            checked += 1;
        }
        assert!(checked > 0, "no model.booleannet.txt found under {corpus}");
        eprintln!("compared the lexer with the reference on {checked} corpus files");
    }
}
