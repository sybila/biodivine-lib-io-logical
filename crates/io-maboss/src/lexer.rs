//! The lexers of the two files of the format.
//!
//! Both lexers follow the reference grammars of MaBoSS (`BooleanGrammar.l` for a `.bnd` file,
//! `RunConfigGrammar.l` for a `.cfg` file) rule for rule, and both are linear scans that collect
//! every lexical problem and keep scanning, so one pass reports all of them:
//!
//! - whitespace separates tokens and is not part of any of them;
//! - a `.bnd` file writes three kinds of comment (`//`, `/* */` and `#` at the beginning of a
//!   line); a `.cfg` file writes the first two;
//! - an identifier is `[A-Za-z_][A-Za-z0-9_]*`; in a `.bnd` file the words `node`,
//!   `single_expression`, `not`, `and`, `or` and `xor` are keywords in any case, and in a `.cfg`
//!   file the words `true` and `false` (each letter of either case) are the numbers 1 and 0;
//! - a parameter is `$` followed by an identifier, and — in a `.bnd` file only — an attribute
//!   alias is `@` followed by an identifier;
//! - a string is written between double quotes with `\` escapes, in a `.bnd` file only;
//! - a number is a run of digits, optionally with a fraction (`1.5`, `1.`, `.5`) and an exponent
//!   (`1e-3`); a `.cfg` file additionally reads the hexadecimal float form `0x1.2p3`;
//! - a `.bnd` file reads the multi-character operators `==`, `!=`, `<=`, `>=`, `&&` and `||`
//!   besides the single-character ones; a `.cfg` file reads single characters only — its
//!   reference lexer has no rule for a multi-character operator, and the tokens the grammar file
//!   declares for them can never be produced;
//! - the population markers `#CELL(...)` (a `.bnd` file, the word in any case) and `#cell(...)`
//!   (a `.cfg` file, exactly this spelling) are one token each; the model rejects them as
//!   population models.
//!
//! A character that starts no token of its format becomes an operator token of one character,
//! exactly as the catch-all rule of both reference lexers does; the parser then reports it where
//! it stands. Comments are tokens too: the structural parsers keep them in the model.

use biodivine_lib_io_core::{Diagnostic, Severity, Span, TextInput};

use crate::dialect::FileKind;

/// What a token is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum TokKind {
    /// A bare name: a node, an attribute, a function or a configuration key.
    Ident,
    /// A parameter: `$` followed by a name.
    Var,
    /// An attribute alias: `@` followed by a name (a `.bnd` file only).
    Alias,
    /// A numeric literal, with the text it was written with. In a `.cfg` file the words `true`
    /// and `false` are numbers too.
    Number,
    /// A string of a `.bnd` file, quotes included.
    Str,
    /// An operator symbol, or any single character that starts no other token.
    Op,
    /// The `=` of an assignment.
    Equal,
    /// The `?` of a conditional.
    Question,
    /// The `:` of a conditional, and the `:` that introduces the logic of a shorthand node.
    Colon,
    /// The `;` that ends a declaration.
    Semicolon,
    /// The `,` that separates the arguments of a call.
    Comma,
    /// `{`.
    OpenBrace,
    /// `}`.
    CloseBrace,
    /// `(`.
    OpenParen,
    /// `)`.
    CloseParen,
    /// `[` (a `.cfg` file).
    OpenBracket,
    /// `]` (a `.cfg` file).
    CloseBracket,
    /// `.` (a `.cfg` file: the attribute of a node).
    Dot,
    /// The `node` keyword of a `.bnd` file.
    NodeKw,
    /// The `SINGLE_EXPRESSION` keyword of a `.bnd` file.
    SingleExprKw,
    /// A population marker: `#CELL(...)` or `#cell(...)`.
    Population,
    /// The ` -- ` that separates the nodes of a population state (a `.cfg` file only; it occurs
    /// inside a population marker, which the model rejects).
    NodeSep,
    /// A line comment `//…`; the span covers the text after the `//`.
    CommentLine,
    /// A block comment `/*…*/`; the span covers the text between the two markers.
    CommentBlock,
    /// A hash comment `#…` at the beginning of a line; the span covers the text after the `#`.
    CommentHash,
}

/// One token: its kind and the byte range it was read from. The text of a token is the range in
/// the prepared text of the input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Tok {
    pub(crate) kind: TokKind,
    pub(crate) start: usize,
    pub(crate) end: usize,
}

impl Tok {
    /// The text of the token in `text`.
    pub(crate) fn text<'a>(&self, text: &'a str) -> &'a str {
        &text[self.start..self.end]
    }

    /// The byte range of the token.
    pub(crate) fn span(&self) -> biodivine_lib_io_core::Span {
        biodivine_lib_io_core::Span::new(self.start, self.end)
    }
}

/// Lexes one of the two files of the format.
///
/// Returns the tokens — comments included, in file order — and every lexical problem found. When
/// the problems are not empty the caller must not parse the token stream: the problems are the
/// whole report.
pub(crate) fn lex(input: &TextInput, file: FileKind) -> (Vec<Tok>, Vec<Diagnostic>) {
    let text = input.text();
    let bytes = text.as_bytes();
    let mut toks: Vec<Tok> = Vec::new();
    let mut errors: Vec<Diagnostic> = Vec::new();
    let mut i = 0usize;

    while i < text.len() {
        let c = text[i..].chars().next().expect("a character boundary");

        // Whitespace.
        if matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{b}' | '\u{c}') {
            i += c.len_utf8();
            continue;
        }

        // A comment.
        if c == '/' && bytes.get(i + 1) == Some(&b'/') {
            let start = i + 2;
            let end = text[start..]
                .find('\n')
                .map_or(text.len(), |offset| start + offset);
            toks.push(Tok {
                kind: TokKind::CommentLine,
                start,
                end,
            });
            i = end;
            continue;
        }
        if c == '/' && bytes.get(i + 1) == Some(&b'*') {
            match text[i + 2..].find("*/") {
                Some(offset) => {
                    let start = i + 2;
                    let end = i + 2 + offset;
                    toks.push(Tok {
                        kind: TokKind::CommentBlock,
                        start,
                        end,
                    });
                    i = end + 2;
                }
                None => {
                    errors.push(error(
                        input,
                        "unterminated-comment",
                        Span::new(i, text.len()),
                        "a block comment `/*` without its closing `*/`; the comment runs to the \
                         end of the file",
                    ));
                    i = text.len();
                }
            }
            continue;
        }
        if c == '#' && file == FileKind::Network && (i == 0 || bytes[i - 1] == b'\n') {
            // A hash comment: only at the beginning of a line, and it runs to the end of it.
            let start = i + 1;
            let end = text[start..]
                .find('\n')
                .map_or(text.len(), |offset| start + offset);
            toks.push(Tok {
                kind: TokKind::CommentHash,
                start,
                end,
            });
            i = end;
            continue;
        }
        if c == '#' {
            // A population marker: `#CELL(...)` in a `.bnd` file (the word in any case), `#cell`
            // (exactly) in a `.cfg` file.
            if let Some(token) = population_marker(text, bytes, i, file) {
                match token {
                    Ok(tok) => toks.push(tok),
                    Err((tok, message)) => {
                        errors.push(error(
                            input,
                            "unexpected-end-of-input",
                            tok.span(),
                            &message,
                        ));
                        toks.push(tok);
                    }
                }
                i = toks.last().expect("just pushed").end;
                continue;
            }
        }

        // A node separator (a `.cfg` file only): the four characters ` -- ` with the spaces.
        if file == FileKind::Configuration && text[i..].starts_with(" -- ") {
            toks.push(Tok {
                kind: TokKind::NodeSep,
                start: i,
                end: i + 4,
            });
            i += 4;
            continue;
        }

        // A string (a `.bnd` file only).
        if c == '"' && file == FileKind::Network {
            let start = i;
            let mut j = i + 1;
            let mut closed = false;
            while j < text.len() {
                let ch = text[j..].chars().next().expect("a boundary");
                match ch {
                    // An escape: the character after the backslash, whatever it is.
                    '\\' => {
                        j += ch.len_utf8();
                        if let Some(next) = text[j..].chars().next() {
                            j += next.len_utf8();
                        }
                    }
                    '"' => {
                        j += 1;
                        closed = true;
                        break;
                    }
                    _ => j += ch.len_utf8(),
                }
            }
            if !closed {
                errors.push(error(
                    input,
                    "unterminated-string",
                    Span::new(start, text.len()),
                    "a string `\"` without its closing quote; the string runs to the end of the \
                     file",
                ));
                j = text.len();
            }
            toks.push(Tok {
                kind: TokKind::Str,
                start,
                end: j,
            });
            i = j;
            continue;
        }

        // An identifier, a keyword, a parameter or an alias.
        if is_ident_start(c) {
            let end = ident_end(text, i);
            let word = &text[i..end];
            let kind = match file {
                FileKind::Network => match word.to_ascii_lowercase().as_str() {
                    "node" => TokKind::NodeKw,
                    "single_expression" => TokKind::SingleExprKw,
                    "not" | "and" | "or" | "xor" => TokKind::Op,
                    _ => TokKind::Ident,
                },
                FileKind::Configuration => {
                    if word.eq_ignore_ascii_case("true") || word.eq_ignore_ascii_case("false") {
                        TokKind::Number
                    } else {
                        TokKind::Ident
                    }
                }
            };
            toks.push(Tok {
                kind,
                start: i,
                end,
            });
            i = end;
            continue;
        }
        if c == '$' && text[i + 1..].chars().next().is_some_and(is_ident_start) {
            let end = ident_end(text, i + 1);
            toks.push(Tok {
                kind: TokKind::Var,
                start: i,
                end,
            });
            i = end;
            continue;
        }
        if c == '@'
            && file == FileKind::Network
            && text[i + 1..].chars().next().is_some_and(is_ident_start)
        {
            let end = ident_end(text, i + 1);
            toks.push(Tok {
                kind: TokKind::Alias,
                start: i,
                end,
            });
            i = end;
            continue;
        }

        // A number.
        if c.is_ascii_digit()
            || (c == '.'
                && text[i + 1..]
                    .chars()
                    .next()
                    .is_some_and(|n| n.is_ascii_digit()))
        {
            let end = number_end(text, i, file);
            toks.push(Tok {
                kind: TokKind::Number,
                start: i,
                end,
            });
            i = end;
            continue;
        }

        // Punctuation.
        let kind = match c {
            '=' if bytes.get(i + 1) == Some(&b'=') => {
                toks.push(Tok {
                    kind: TokKind::Op,
                    start: i,
                    end: i + 2,
                });
                i += 2;
                continue;
            }
            '!' if bytes.get(i + 1) == Some(&b'=') => {
                toks.push(Tok {
                    kind: TokKind::Op,
                    start: i,
                    end: i + 2,
                });
                i += 2;
                continue;
            }
            '<' if bytes.get(i + 1) == Some(&b'=') => {
                toks.push(Tok {
                    kind: TokKind::Op,
                    start: i,
                    end: i + 2,
                });
                i += 2;
                continue;
            }
            '>' if bytes.get(i + 1) == Some(&b'=') => {
                toks.push(Tok {
                    kind: TokKind::Op,
                    start: i,
                    end: i + 2,
                });
                i += 2;
                continue;
            }
            '&' if file == FileKind::Network && bytes.get(i + 1) == Some(&b'&') => {
                toks.push(Tok {
                    kind: TokKind::Op,
                    start: i,
                    end: i + 2,
                });
                i += 2;
                continue;
            }
            '|' if file == FileKind::Network && bytes.get(i + 1) == Some(&b'|') => {
                toks.push(Tok {
                    kind: TokKind::Op,
                    start: i,
                    end: i + 2,
                });
                i += 2;
                continue;
            }
            '=' => TokKind::Equal,
            '?' => TokKind::Question,
            ':' => TokKind::Colon,
            ';' => TokKind::Semicolon,
            ',' => TokKind::Comma,
            '{' => TokKind::OpenBrace,
            '}' => TokKind::CloseBrace,
            '(' => TokKind::OpenParen,
            ')' => TokKind::CloseParen,
            '[' => TokKind::OpenBracket,
            ']' => TokKind::CloseBracket,
            '.' => TokKind::Dot,
            '!' | '&' | '|' | '<' | '>' | '+' | '-' | '*' | '/' | '^' => TokKind::Op,
            // The catch-all of both reference lexers: any other character is a one-character
            // token, and the parser reports it where it stands.
            _ => TokKind::Op,
        };
        toks.push(Tok {
            kind,
            start: i,
            end: i + c.len_utf8(),
        });
        i += c.len_utf8();
    }

    (toks, errors)
}

/// Scans a population marker at `i` (`#` not at the beginning of a line). Returns the token, or
/// an error when the marker has no closing `)` — the token then covers what was read.
fn population_marker(
    text: &str,
    bytes: &[u8],
    i: usize,
    file: FileKind,
) -> Option<Result<Tok, (Tok, String)>> {
    // The word after the `#`: `CELL` in any case in a `.bnd` file, `cell` exactly in a `.cfg`
    // file.
    let word_len = match file {
        FileKind::Network
            if text[i + 1..].len() >= 4 && text[i + 1..i + 5].eq_ignore_ascii_case("CELL") =>
        {
            4
        }
        FileKind::Configuration if text[i + 1..].starts_with("cell") => 4,
        _ => return None,
    };
    let mut j = i + 1 + word_len;
    // Whitespace, then the opening parenthesis (the reference lexers skip whitespace between
    // tokens).
    while j < text.len() && matches!(bytes[j], b' ' | b'\t' | b'\n' | b'\r') {
        j += 1;
    }
    if bytes.get(j) != Some(&b'(') {
        return None;
    }
    // The balanced parentheses of the state.
    let mut depth = 0usize;
    let mut end = text.len();
    let mut closed = false;
    let mut k = j;
    while k < text.len() {
        match text[k..].chars().next().expect("a boundary") {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    end = k + 1;
                    closed = true;
                    break;
                }
            }
            _ => {}
        }
        k += text[k..].chars().next().expect("a boundary").len_utf8();
    }
    let tok = Tok {
        kind: TokKind::Population,
        start: i,
        end,
    };
    if closed {
        Some(Ok(tok))
    } else {
        Some(Err((
            tok,
            format!(
                "the population marker `{}` has no closing `)`",
                tok.text(text)
            ),
        )))
    }
}

/// The end of the identifier that starts at `i`.
fn ident_end(text: &str, start: usize) -> usize {
    let mut end = start;
    while let Some(c) = text[end..].chars().next() {
        if is_ident_continue(c) {
            end += c.len_utf8();
        } else {
            break;
        }
    }
    end
}

/// Whether `c` can start an identifier: `[A-Za-z_]`.
fn is_ident_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_'
}

/// Whether `c` can continue an identifier: `[A-Za-z0-9_]`.
fn is_ident_continue(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// The end of the number that starts at `i`.
///
/// A number is a run of digits with an optional fraction and an optional exponent, as the
/// reference grammars define it: the fraction is `.` followed by digits, or a trailing `.` after
/// digits (`1.`), or a leading `.` before digits (`.5`); the exponent is `e` or `E`, an optional
/// sign and digits — and only a complete exponent is part of the number, so `1e` is the number
/// `1` followed by the identifier `e`. A `.cfg` file also reads the hexadecimal float form
/// `0x...p...`.
fn number_end(text: &str, start: usize, file: FileKind) -> usize {
    let bytes = text.as_bytes();
    let mut i = start;

    // The hexadecimal float form of a `.cfg` file: `0x` hex digits and at most one `.`, then `p`,
    // an optional sign and digits.
    if let Some(end) = hex_float_end(text, i, file) {
        return end;
    }

    // The digits before the fraction and the dot.
    while i < text.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i < text.len() && bytes[i] == b'.' {
        // A dot is part of the number when a digit follows it, or when digits preceded it (the
        // form `1.`).
        if bytes.get(i + 1).is_some_and(u8::is_ascii_digit) || i > start {
            i += 1;
            while i < text.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
        }
    }
    // The exponent, when it is complete.
    if i < text.len() && (bytes[i] == b'e' || bytes[i] == b'E') {
        let mut j = i + 1;
        if bytes.get(j) == Some(&b'+') || bytes.get(j) == Some(&b'-') {
            j += 1;
        }
        if bytes.get(j).is_some_and(u8::is_ascii_digit) {
            while j < text.len() && bytes[j].is_ascii_digit() {
                j += 1;
            }
            i = j;
        }
    }
    i
}

/// The end of a hexadecimal float at `start`, or [`None`] when the text is not one. Only a
/// `.cfg` file reads them; in a `.bnd` file `0x1` is the number 0 followed by an identifier.
fn hex_float_end(text: &str, start: usize, file: FileKind) -> Option<usize> {
    if file != FileKind::Configuration {
        return None;
    }
    let bytes = text.as_bytes();
    if bytes.get(start) != Some(&b'0') || bytes.get(start + 1) != Some(&b'x') {
        return None;
    }
    let mut i = start + 2;
    let mut hex_digits = 0usize;
    while i < text.len() && bytes[i].is_ascii_hexdigit() {
        i += 1;
        hex_digits += 1;
    }
    let mut fraction_digits = 0usize;
    if i < text.len() && bytes[i] == b'.' {
        i += 1;
        while i < text.len() && bytes[i].is_ascii_hexdigit() {
            i += 1;
            fraction_digits += 1;
        }
    }
    // At least one hex digit in total (the grammar allows an empty part before the dot only when
    // digits follow it).
    if hex_digits == 0 && fraction_digits == 0 {
        return None;
    }
    if i >= text.len() || bytes[i] != b'p' {
        return None;
    }
    i += 1;
    if bytes.get(i) == Some(&b'+') || bytes.get(i) == Some(&b'-') {
        i += 1;
    }
    let mut exponent_digits = 0;
    while i < text.len() && bytes[i].is_ascii_digit() {
        i += 1;
        exponent_digits += 1;
    }
    if exponent_digits == 0 {
        return None;
    }
    Some(i)
}

/// One diagnostic of the lexer, with the position of its span.
fn error(input: &TextInput, code: &str, span: Span, message: &str) -> Diagnostic {
    Diagnostic::new(
        code,
        Severity::Error,
        span,
        input.position(span.start()),
        message,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(text: &str, file: FileKind) -> Vec<(TokKind, String)> {
        let input = TextInput::new(text);
        let (toks, errors) = lex(&input, file);
        assert!(errors.is_empty(), "unexpected lexical errors: {errors:?}");
        toks.iter()
            .map(|t| (t.kind, t.text(input.text()).to_owned()))
            .collect()
    }

    #[test]
    fn a_bnd_node_reads_as_its_tokens() {
        let text = "node A { logic = !B; rate_up = @logic ? 1.0 : 0.0; }";
        assert_eq!(
            kinds(text, FileKind::Network),
            vec![
                (TokKind::NodeKw, "node".into()),
                (TokKind::Ident, "A".into()),
                (TokKind::OpenBrace, "{".into()),
                (TokKind::Ident, "logic".into()),
                (TokKind::Equal, "=".into()),
                (TokKind::Op, "!".into()),
                (TokKind::Ident, "B".into()),
                (TokKind::Semicolon, ";".into()),
                (TokKind::Ident, "rate_up".into()),
                (TokKind::Equal, "=".into()),
                (TokKind::Alias, "@logic".into()),
                (TokKind::Question, "?".into()),
                (TokKind::Number, "1.0".into()),
                (TokKind::Colon, ":".into()),
                (TokKind::Number, "0.0".into()),
                (TokKind::Semicolon, ";".into()),
                (TokKind::CloseBrace, "}".into()),
            ]
        );
    }

    #[test]
    fn the_three_comment_kinds_are_tokens_and_a_hash_needs_the_beginning_of_a_line() {
        let text = "// a line\n/* a block */ x # not a comment\n# a hash\n";
        let got = kinds(text, FileKind::Network);
        assert_eq!(
            got,
            vec![
                (TokKind::CommentLine, " a line".into()),
                (TokKind::CommentBlock, " a block ".into()),
                (TokKind::Ident, "x".into()),
                // A `#` that is not at the beginning of a line opens no comment: it is the
                // catch-all one-character token, and the words after it are lexed as they are.
                (TokKind::Op, "#".into()),
                (TokKind::Op, "not".into()),
                (TokKind::Ident, "a".into()),
                (TokKind::Ident, "comment".into()),
                (TokKind::CommentHash, " a hash".into()),
            ]
        );
        // A `.cfg` file has no hash comments: the `#` of `#cell` is the population marker.
        let got = kinds("#cell(A) ;", FileKind::Configuration);
        assert_eq!(got[0].0, TokKind::Population);
    }

    #[test]
    fn the_keywords_are_matched_in_any_case_and_only_where_the_grammar_says() {
        // In a `.bnd` file: the logical words and `node` are keywords in any case.
        assert_eq!(kinds("not AND Or XoR", FileKind::Network)[0].0, TokKind::Op);
        assert_eq!(kinds("NoDe X", FileKind::Network)[0].0, TokKind::NodeKw);
        // The population words are ordinary identifiers outside a population model.
        assert_eq!(
            kinds("RATE CELL DIVISION DEATH", FileKind::Network)
                .iter()
                .map(|(kind, _)| *kind)
                .collect::<Vec<_>>(),
            vec![TokKind::Ident; 4]
        );
        // In a `.cfg` file: `true` and `false` are numbers in any case of the four letters, and
        // no word is a logical operator.
        assert_eq!(
            kinds("true False TrUe", FileKind::Configuration)[1].1,
            "False"
        );
        assert!(
            kinds("true", FileKind::Configuration)
                .iter()
                .all(|(kind, _)| *kind == TokKind::Number)
        );
        assert_eq!(kinds("and", FileKind::Configuration)[0].0, TokKind::Ident);
    }

    #[test]
    fn the_number_forms_of_the_grammars_are_read_completely_or_not_at_all() {
        // `1.`, `.5`, `1.` with an exponent, and the hexadecimal float of a `.cfg` file.
        assert_eq!(
            kinds("1. .5 1.e5 2.23e+33 1e", FileKind::Network)
                .iter()
                .map(|(_, text)| text.as_str())
                .collect::<Vec<_>>(),
            vec!["1.", ".5", "1.e5", "2.23e+33", "1", "e"]
        );
        assert_eq!(
            kinds("0x1p3 0x1.8p-2", FileKind::Configuration)
                .iter()
                .map(|(_, text)| text.as_str())
                .collect::<Vec<_>>(),
            vec!["0x1p3", "0x1.8p-2"]
        );
        // A `0x` that is not a float is the number 0 followed by an identifier.
        assert_eq!(
            kinds("0x1", FileKind::Configuration)
                .iter()
                .map(|(kind, text)| (*kind, text.as_str()))
                .collect::<Vec<_>>(),
            vec![(TokKind::Number, "0"), (TokKind::Ident, "x1")]
        );
    }

    #[test]
    fn the_multi_character_operators_belong_to_a_bnd_file_only() {
        assert_eq!(
            kinds("a && b || c == d != e <= f >= g", FileKind::Network)
                .iter()
                .filter(|(kind, _)| *kind == TokKind::Op)
                .map(|(_, text)| text.as_str())
                .collect::<Vec<_>>(),
            vec!["&&", "||", "==", "!=", "<=", ">="]
        );
        // In a `.cfg` file every operator is one character: `&&` is two ands.
        assert_eq!(
            kinds("a && b", FileKind::Configuration)
                .iter()
                .filter(|(kind, _)| *kind == TokKind::Op)
                .map(|(_, text)| text.as_str())
                .collect::<Vec<_>>(),
            vec!["&", "&"]
        );
    }

    #[test]
    fn a_string_keeps_its_quotes_and_an_unterminated_one_is_reported() {
        let text = "description = \"a \\\"quoted\\\" word\";";
        let got = kinds(text, FileKind::Network);
        assert_eq!(got[2].0, TokKind::Str);
        assert_eq!(got[2].1, "\"a \\\"quoted\\\" word\"");

        let input = TextInput::new("description = \"unterminated;");
        let (_, errors) = lex(&input, FileKind::Network);
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].code(), "unterminated-string");
        assert_eq!(errors[0].position().to_string(), "1:15");
    }

    #[test]
    fn the_population_markers_of_both_files_are_one_token() {
        let got = kinds("rate_up = #CELL(A, B) * 2;", FileKind::Network);
        assert!(
            got.iter()
                .any(|(kind, text)| { *kind == TokKind::Population && text == "#CELL(A, B)" })
        );
        // The word is matched in any case in a `.bnd` file, mid-line; at the beginning of a line
        // the `#` opens a hash comment, as the reference lexer's longest match gives.
        let got = kinds("x = #cell(A);", FileKind::Network);
        assert!(got.iter().any(|(kind, _)| *kind == TokKind::Population));
        let got = kinds("#cell(A);", FileKind::Network);
        assert_eq!(got[0].0, TokKind::CommentHash);
        // In a `.cfg` file the marker is exactly `#cell`, and a line-initial `#` is no comment.
        let got = kinds("#cell(A -- B);", FileKind::Configuration);
        assert!(
            got.iter()
                .any(|(kind, text)| { *kind == TokKind::Population && text == "#cell(A -- B)" })
        );
        let input = TextInput::new("#CELL(A);");
        let (toks, errors) = lex(&input, FileKind::Configuration);
        assert!(errors.is_empty());
        assert_eq!(toks[0].kind, TokKind::Op);
    }

    #[test]
    fn a_parameters_and_aliases_carry_their_prefix() {
        assert_eq!(
            kinds("$time_max = 100; @alias", FileKind::Network)
                .iter()
                .map(|(kind, text)| (*kind, text.as_str()))
                .collect::<Vec<_>>(),
            vec![
                (TokKind::Var, "$time_max"),
                (TokKind::Equal, "="),
                (TokKind::Number, "100"),
                (TokKind::Semicolon, ";"),
                (TokKind::Alias, "@alias"),
            ]
        );
        // A `$` or `@` that no name follows is an ordinary one-character token.
        assert_eq!(kinds("$ 1", FileKind::Network)[0].0, TokKind::Op);
    }

    #[test]
    fn an_unknown_character_is_a_one_character_operator_token() {
        // The catch-all rule of both reference lexers.
        let got = kinds("a % b", FileKind::Network);
        assert!(
            got.iter()
                .any(|(kind, text)| { *kind == TokKind::Op && text == "%" })
        );
    }
}
