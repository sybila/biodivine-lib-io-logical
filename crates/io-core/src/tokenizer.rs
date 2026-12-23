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
    /// An identifier: a name written according to the dialect's identifier rules. The text of a
    /// quoted identifier includes the quotes.
    Identifier,
    /// A numeric literal, when the dialect allows numbers.
    Number,
    /// An operator of the dialect, or the `?` or `:` of a conditional.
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
/// use biodivine_lib_io_core::{Dialect, Operator};
///
/// let dialect = Dialect::builder()
///     .with_operator(Operator::nary("&", 1))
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
/// - A double quote starts a quoted identifier, when the dialect allows them. It ends at the next
///   double quote.
/// - At every other position it first tries the operator symbols of the dialect, longest symbol
///   first, so that `>=` is one operator and not `>` followed by `=`. An operator symbol wins
///   over an identifier or number start even if it begins with such a character. Only a symbol
///   that is a word (`not`) does not match the start of a longer identifier (`notch`).
/// - Then `(`, `)` and `,`, which are always punctuation.
/// - Then an identifier, when its first character is allowed by the dialect.
/// - Then a number, when the dialect allows numbers.
///
/// # Errors
///
/// Returns a [`ParseError`] holding every lexical problem found — in particular every character
/// that starts no token, and digits when the dialect allows no numbers — with the position of
/// each. Scanning continues after a problem (the offending character is skipped), so one call
/// reports all of them.
pub fn tokenize(dialect: &Dialect, input: &str) -> Result<Vec<Token>, ParseError> {
    let input = TextInput::new(input);
    tokenize_prepared(dialect, &input, 0, input.text().len())
}

/// Tokenizes the bytes `start..end` of a text that is already prepared by a [`TextInput`]. Both
/// ends must be character boundaries.
pub(crate) fn tokenize_prepared(
    dialect: &Dialect,
    input: &TextInput,
    start: usize,
    end: usize,
) -> Result<Vec<Token>, ParseError> {
    let text = &input.text()[..end];
    let mut tokens: Vec<Token> = Vec::new();
    let mut errors: Vec<Diagnostic> = Vec::new();
    let mut i = start;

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

        // Quoted identifiers.
        if c == '"' && dialect.has_quoted_identifiers() {
            let name_start = i + char_len;
            let name_len = text[name_start..].find('"');
            let end = name_len.map_or(text.len(), |len| name_start + len + 1);
            let span = Span::new(i, end);
            let problem = match name_len {
                None => Some("expected a closing `\"` after the name"),
                Some(0) => Some("expected a name between the quotes"),
                Some(_) => None,
            };
            match problem {
                Some(message) => errors.push(Diagnostic::at(
                    input,
                    "invalid-quoted-identifier",
                    crate::Severity::Error,
                    span,
                    message,
                )),
                None => tokens.push(Token {
                    kind: TokenKind::Identifier,
                    span,
                }),
            }
            i = end;
            continue;
        }

        // Operator symbols, longest first.
        if let Some(length) = dialect.operator_length_at(&text[i..]) {
            tokens.push(Token {
                kind: TokenKind::Operator,
                span: Span::new(i, i + length),
            });
            i += length;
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

        // Numbers. A fraction can start with a dot.
        let has_fractions = matches!(
            dialect.numbers(),
            NumberSpec::Real | NumberSpec::RealOrHexadecimal
        );
        let is_fraction = has_fractions && c == '.' && count_digits(&text[i + 1..], 10) > 0;
        if c.is_ascii_digit() || is_fraction {
            if dialect.numbers() == NumberSpec::None {
                errors.push(Diagnostic::at(
                    input,
                    "unexpected-character",
                    crate::Severity::Error,
                    Span::new(i, i + char_len),
                    format!("a number is not valid in this dialect, found the digit `{c}`"),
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
        errors.push(Diagnostic::at(
            input,
            "unexpected-character",
            crate::Severity::Error,
            Span::new(i, i + char_len),
            format!("expected an identifier, a number, an operator, `(`, `)` or `,`, found `{c}`",),
        ));
        i += char_len;
    }

    ParseError::new(errors).map_or_else(|| Ok(tokens), Err)
}

/// Scans a numeric literal starting at `start` (an ASCII digit, or a dot before one) and returns
/// the offset just past it. An exponent is a part of the number only when it is complete: `1e` stops
/// before the `e` unless a digit (after an optional sign) follows.
fn scan_number(text: &str, start: usize, spec: NumberSpec) -> usize {
    let number = &text[start..];
    let length = match spec {
        NumberSpec::None | NumberSpec::Integer => count_digits(number, 10),
        NumberSpec::Real => real_length(number),
        NumberSpec::RealOrHexadecimal => {
            hexadecimal_length(number).unwrap_or_else(|| real_length(number))
        }
    };
    start + length
}

/// The length of the decimal number at the start of `text`.
fn real_length(text: &str) -> usize {
    let mantissa = mantissa_length(text, 10);
    mantissa + exponent_length(&text[mantissa..], ['e', 'E'])
}

/// The length of the hexadecimal fraction at the start of `text`, if there is one.
fn hexadecimal_length(text: &str) -> Option<usize> {
    let digits = text.strip_prefix("0x")?;
    let mantissa = mantissa_length(digits, 16);
    let exponent = exponent_length(&digits[mantissa..], ['p', 'P']);
    let is_complete = exponent > 0 && digits[..mantissa].contains(|c| c != '.');
    is_complete.then_some("0x".len() + mantissa + exponent)
}

/// The length of the digits at the start of `text`, which can have a dot at any place.
fn mantissa_length(text: &str, radix: u32) -> usize {
    let whole = count_digits(text, radix);
    match text[whole..].strip_prefix('.') {
        Some(fraction) => whole + 1 + count_digits(fraction, radix),
        None => whole,
    }
}

/// The length of the exponent at the start of `text`, or 0 when it is missing or not complete.
fn exponent_length(text: &str, markers: [char; 2]) -> usize {
    let Some(exponent) = text.strip_prefix(markers) else {
        return 0;
    };
    let unsigned = exponent.strip_prefix(['+', '-']).unwrap_or(exponent);
    match count_digits(unsigned, 10) {
        0 => 0,
        digits => text.len() - unsigned.len() + digits,
    }
}

/// The number of digits at the start of `text`.
fn count_digits(text: &str, radix: u32) -> usize {
    text.chars().take_while(|c| c.is_digit(radix)).count()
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
    fn the_digits_on_one_side_of_the_dot_can_be_missing() {
        let texts = |numbers: NumberSpec, text: &str| -> Vec<String> {
            let dialect = Dialect::builder().with_numbers(numbers).build();
            let tokens = tokenize(&dialect.expect("valid"), text).expect("valid");
            let texts = tokens.iter().map(|t| t.text(text).unwrap().to_owned());
            texts.collect()
        };
        let text = "1. .5 1.e5 .5E-2 1..5 1e";
        let expected = ["1.", ".5", "1.e5", ".5E-2", "1.", ".5", "1", "e"];
        assert_eq!(texts(NumberSpec::Real, text), expected);
        assert_eq!(texts(NumberSpec::RealOrHexadecimal, text), expected);

        // A hexadecimal number needs digits and an exponent.
        let text = "0x1p3 0x1.8p-2 0x.Ap+1 0x1.p1 0x1 0xp1 0x1p";
        let expected = [
            "0x1p3", "0x1.8p-2", "0x.Ap+1", "0x1.p1", "0", "x1", "0", "xp1", "0", "x1p",
        ];
        assert_eq!(texts(NumberSpec::RealOrHexadecimal, text), expected);
        assert_eq!(texts(NumberSpec::Real, "0x1p3"), ["0", "x1p3"]);
        assert!(tokenize(&dialect(), ".5").is_err());
    }

    #[test]
    fn a_dot_without_digits_is_not_a_number() {
        let reals = Dialect::builder()
            .with_numbers(NumberSpec::Real)
            .build()
            .expect("valid");
        let error = tokenize(&reals, "1.2.").unwrap_err();
        assert_eq!(error.diagnostics().len(), 1);
        assert_eq!(error.diagnostics()[0].position().to_string(), "1:4");
    }

    #[test]
    fn quoted_identifiers_depend_on_the_dialect() {
        let error = tokenize(&dialect(), "\"a\"").expect_err("no quotes in this dialect");
        assert_eq!(error.first().code(), "unexpected-character");

        let quoted = Dialect::builder()
            .with_quoted_identifiers()
            .build()
            .expect("valid");
        let text = "\"a (b)\" \"c\"";
        let tokens = tokenize(&quoted, text).expect("valid");
        let texts: Vec<_> = tokens.iter().map(|t| t.text(text).unwrap()).collect();
        assert_eq!(texts, ["\"a (b)\"", "\"c\""]);

        let error = tokenize(&quoted, "a \"\" $ \"b c").expect_err("three problems");
        let codes: Vec<_> = error
            .diagnostics()
            .iter()
            .map(|d| (d.code(), d.position().column()))
            .collect();
        let expected = [
            ("invalid-quoted-identifier", 3),
            ("unexpected-character", 6),
            ("invalid-quoted-identifier", 8),
        ];
        assert_eq!(codes, expected);
    }

    #[test]
    fn quoted_identifiers_and_constants_are_not_function_names() {
        let dialect = Dialect::builder()
            .with_quoted_identifiers()
            .with_constants(["true"])
            .with_calls(crate::CallSpec::any())
            .build()
            .expect("valid");
        assert!(crate::parse_expression(&dialect, "f(a)").is_ok());
        for text in ["\"f\"(a)", "true(a)"] {
            let error = crate::parse_expression(&dialect, text).expect_err(text);
            assert_eq!(error.first().code(), "unexpected-token");
        }
    }
}
