use crate::diagnostic::Diagnostic;
use crate::dialect::{Dialect, NumberSpec};
use crate::input::TextInput;
use crate::parse_error::ParseError;
use crate::span::Span;

/// What kind of token a [`Token`] is.
///
/// The set is closed: an expression is a sequence of tokens of these kinds. Which operators,
/// identifiers and numbers are *valid* depends on the [`Dialect`]; the kinds do not.
///
/// ```
/// use biodivine_lib_io_core::TokenKind;
///
/// assert_eq!(TokenKind::Identifier.to_string(), "identifier");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TokenKind {
    /// An identifier: a name written according to the dialect's identifier rules.
    Identifier,
    /// A numeric literal, when the dialect allows numbers.
    Number,
    /// One of the dialect's operator symbols.
    Operator,
    /// The opening parenthesis `(`.
    LeftParenthesis,
    /// The closing parenthesis `)`.
    RightParenthesis,
    /// The comma `,`, which separates the arguments of a call.
    Comma,
}

impl TokenKind {
    /// The name of the kind, as it appears in diagnostic messages.
    pub fn name(&self) -> &'static str {
        match self {
            TokenKind::Identifier => "identifier",
            TokenKind::Number => "number",
            TokenKind::Operator => "operator",
            TokenKind::LeftParenthesis => "`(`",
            TokenKind::RightParenthesis => "`)`",
            TokenKind::Comma => "`,`",
        }
    }
}

impl std::fmt::Display for TokenKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TokenKind::Identifier => f.write_str("identifier"),
            TokenKind::Number => f.write_str("number"),
            TokenKind::Operator => f.write_str("operator"),
            TokenKind::LeftParenthesis => f.write_str("left parenthesis"),
            TokenKind::RightParenthesis => f.write_str("right parenthesis"),
            TokenKind::Comma => f.write_str("comma"),
        }
    }
}

/// One token of an expression: its kind and the range of bytes it was read from.
///
/// The text of a token is what [`Token::span`] covers in the text that was tokenized (the text
/// of the [`TextInput`](crate::TextInput) the token was produced from, with a leading
/// byte-order mark removed).
///
/// ```
/// use biodivine_lib_io_core::{TokenKind, tokenize};
/// use biodivine_lib_io_core::{Associativity, Dialect, Operator};
///
/// let dialect = Dialect::builder()
///     .with_operator(Operator::binary("&", 1, Associativity::Right))
///     .build()
///     .expect("valid");
/// let tokens = tokenize(&dialect, "a & b").expect("no lexical errors");
/// assert_eq!(tokens.len(), 3);
/// assert_eq!(tokens[0].kind(), TokenKind::Identifier);
/// assert_eq!(tokens[0].text("a & b"), Some("a"));
/// assert_eq!(tokens[1].kind(), TokenKind::Operator);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Token {
    kind: TokenKind,
    span: Span,
}

impl Token {
    /// The kind of the token.
    pub fn kind(&self) -> TokenKind {
        self.kind
    }

    /// The range of bytes the token was read from.
    pub fn span(&self) -> Span {
        self.span
    }

    /// The text of the token, if `text` is the text it was tokenized from.
    pub fn text<'a>(&self, text: &'a str) -> Option<&'a str> {
        self.span.text(text)
    }
}

/// Splits `input` into the tokens of an expression, following the lexical rules of `dialect`.
///
/// Whitespace separates tokens and is not part of any of them; an expression may span several
/// lines. A leading byte-order mark is removed (as by [`TextInput`](crate::TextInput)).
///
/// The scanner is greedy and deterministic:
///
/// - At every position it first tries the operator symbols of the dialect, longest symbol
///   first, so that `>=` is one operator and not `>` followed by `=`. An operator symbol wins
///   over an identifier or number start even if it begins with such a character.
/// - Then `(`, `)` and `,`, which are always punctuation.
/// - Then an identifier, when its first character is allowed by the dialect.
/// - Then a number, when the dialect allows numbers and the character is an ASCII digit.
///
/// # Errors
///
/// Returns a [`ParseError`] holding every lexical problem found — in particular every character
/// that starts no token, and digits when the dialect allows no numbers — with the position of
/// each. Scanning continues after a problem (the offending character is skipped), so one call
/// reports all of them.
pub fn tokenize(dialect: &Dialect, input: &str) -> Result<Vec<Token>, ParseError> {
    tokenize_prepared(dialect, &TextInput::new(input))
}

/// Tokenizes text that is already prepared by a [`TextInput`]. Shared by the public entry point
/// and the expression parser, so both see the same tokens and positions.
pub(crate) fn tokenize_prepared(
    dialect: &Dialect,
    input: &TextInput,
) -> Result<Vec<Token>, ParseError> {
    let text = input.text();
    let mut tokens: Vec<Token> = Vec::new();
    let mut errors: Vec<Diagnostic> = Vec::new();
    let mut i = 0;

    while i < text.len() {
        let c = text[i..].chars().next().expect("i is a character boundary");
        let char_len = c.len_utf8();

        if c.is_whitespace() {
            i += char_len;
            continue;
        }

        // Punctuation of the expression syntax.
        let punctuation = match c {
            '(' => Some(TokenKind::LeftParenthesis),
            ')' => Some(TokenKind::RightParenthesis),
            ',' => Some(TokenKind::Comma),
            _ => None,
        };
        if let Some(kind) = punctuation {
            tokens.push(Token {
                kind,
                span: Span::new(i, i + char_len),
            });
            i += char_len;
            continue;
        }

        // Operator symbols, longest first.
        let mut matched_operator = false;
        for &index in dialect.match_order() {
            let symbol = dialect.operators()[index].symbol();
            if text[i..].starts_with(symbol) {
                tokens.push(Token {
                    kind: TokenKind::Operator,
                    span: Span::new(i, i + symbol.len()),
                });
                i += symbol.len();
                matched_operator = true;
                break;
            }
        }
        if matched_operator {
            continue;
        }

        // Identifiers.
        let identifier = dialect.identifier();
        if identifier.first().contains(c) {
            let mut end = i + char_len;
            while let Some(next) = text[end..].chars().next() {
                if identifier.follow().contains(next) {
                    end += next.len_utf8();
                } else {
                    break;
                }
            }
            tokens.push(Token {
                kind: TokenKind::Identifier,
                span: Span::new(i, end),
            });
            i = end;
            continue;
        }

        // Numbers.
        if c.is_ascii_digit() {
            if dialect.numbers() == NumberSpec::None {
                errors.push(Diagnostic::new(
                    "unexpected-character",
                    crate::Severity::Error,
                    Span::new(i, i + char_len),
                    input.position(i),
                    "a numeric literal is not valid in this dialect, found the digit `{c}`",
                ));
                i += char_len;
                continue;
            }
            let end = scan_number(text, i, dialect.numbers());
            tokens.push(Token {
                kind: TokenKind::Number,
                span: Span::new(i, end),
            });
            i = end;
            continue;
        }

        // Nothing matched.
        errors.push(Diagnostic::new(
            "unexpected-character",
            crate::Severity::Error,
            Span::new(i, i + char_len),
            input.position(i),
            format!("expected an identifier, a number, an operator, `(`, `)` or `,`, found `{c}`",),
        ));
        i += char_len;
    }

    ParseError::new(errors).map_or_else(|| Ok(tokens), Err)
}

/// Scans a numeric literal starting at `start` (an ASCII digit) and returns the offset just
/// past it. Digits, an optional fraction and an optional exponent are consumed, but only when
/// they are complete: `1.` stops before the dot unless a digit follows, and `1e` stops before
/// the `e` unless a digit (after an optional sign) follows.
fn scan_number(text: &str, start: usize, spec: NumberSpec) -> usize {
    let bytes = text.as_bytes();
    let mut i = start;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if spec == NumberSpec::Real {
        if bytes.get(i) == Some(&b'.') && bytes.get(i + 1).is_some_and(u8::is_ascii_digit) {
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
        }
        if bytes.get(i).is_some_and(|&b| b == b'e' || b == b'E') {
            let mut j = i + 1;
            if bytes.get(j) == Some(&b'+') || bytes.get(j) == Some(&b'-') {
                j += 1;
            }
            if bytes.get(j).is_some_and(u8::is_ascii_digit) {
                i = j;
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    i += 1;
                }
            }
        }
    }
    i
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Associativity, CharClass, Operator};

    fn dialect() -> Dialect {
        Dialect::builder()
            .with_operator(Operator::binary(">", 1, Associativity::Left))
            .with_operator(Operator::binary(">=", 2, Associativity::Left))
            .with_operator(Operator::binary("&", 3, Associativity::Left))
            .with_operator(Operator::prefix("!", 4))
            .build()
            .expect("valid")
    }

    #[test]
    fn longest_operator_wins() {
        let tokens = tokenize(&dialect(), "a >= b > c").expect("valid");
        let kinds: Vec<_> = tokens
            .iter()
            .map(|t| (t.kind(), t.text("a >= b > c").unwrap().to_owned()))
            .collect();
        assert_eq!(
            kinds,
            vec![
                (TokenKind::Identifier, "a".to_owned()),
                (TokenKind::Operator, ">=".to_owned()),
                (TokenKind::Identifier, "b".to_owned()),
                (TokenKind::Operator, ">".to_owned()),
                (TokenKind::Identifier, "c".to_owned()),
            ]
        );
    }

    #[test]
    fn unicode_identifiers_follow_the_dialect() {
        let greek = Dialect::builder()
            .with_identifier_spec(crate::IdentifierSpec::new(
                CharClass::unicode_letters().union(CharClass::underscore()),
                CharClass::unicode_letters()
                    .union(CharClass::ascii_digits())
                    .union(CharClass::underscore()),
            ))
            .build()
            .expect("valid");
        let tokens = tokenize(&greek, "β1 _x γ").expect("valid");
        assert_eq!(tokens.len(), 3);
        assert_eq!(tokens[0].text("β1 _x γ"), Some("β1"));
        assert_eq!(tokens[1].text("β1 _x γ"), Some("_x"));
    }

    #[test]
    fn identifiers_with_many_continuation_characters_are_scanned_to_the_end() {
        // Regression: the scan once double-counted its position and swallowed the character
        // after a run of continuation characters.
        let tokens = tokenize(&dialect(), "abc >= abcd_x").expect("valid");
        let texts: Vec<_> = tokens
            .iter()
            .map(|t| t.text("abc >= abcd_x").unwrap())
            .collect();
        assert_eq!(texts, vec!["abc", ">=", "abcd_x"]);
    }

    #[test]
    fn unknown_characters_are_reported_with_positions_and_scanning_continues() {
        let error = tokenize(&dialect(), "a $ b\n  c % d").expect_err("two bad characters");
        assert_eq!(error.diagnostics().len(), 2);
        assert_eq!(error.diagnostics()[0].code(), "unexpected-character");
        assert_eq!(error.diagnostics()[0].position().to_string(), "1:3");
        assert_eq!(error.diagnostics()[1].position().to_string(), "2:5");
    }

    #[test]
    fn numbers_depend_on_the_dialect() {
        let integers = tokenize(&dialect(), "0 42 007").expect("valid");
        assert_eq!(integers.len(), 3);

        let reals = Dialect::builder()
            .with_numbers(NumberSpec::Real)
            .build()
            .expect("valid");
        // `1e` is not a complete exponent, so it is the number `1` followed by the identifier
        // `e`; `2.5e+4` is one number.
        let tokens = tokenize(&reals, "1.5 1e-3 1e 2.5e+4").expect("valid");
        let texts: Vec<_> = tokens
            .iter()
            .map(|t| t.text("1.5 1e-3 1e 2.5e+4").unwrap())
            .collect();
        assert_eq!(texts, vec!["1.5", "1e-3", "1", "e", "2.5e+4"]);

        let no_numbers = Dialect::builder()
            .with_numbers(NumberSpec::None)
            .build()
            .expect("valid");
        let error = tokenize(&no_numbers, "a 1").expect_err("numbers are not allowed");
        assert_eq!(error.diagnostics().len(), 1);
        assert_eq!(error.diagnostics()[0].code(), "unexpected-character");
    }

    #[test]
    fn a_number_with_a_bare_dot_stops_before_the_dot() {
        let reals = Dialect::builder()
            .with_numbers(NumberSpec::Real)
            .build()
            .expect("valid");
        // `1.2` is one number; the trailing dot starts no token.
        let error = tokenize(&reals, "1.2.").unwrap_err();
        assert_eq!(error.diagnostics().len(), 1);
        assert_eq!(error.diagnostics()[0].position().to_string(), "1:4");
    }
}
