//! The lexer of a TabularQual rule.
//!
//! The rule grammar (specification Tables 5 and 6, and the grammar document that ships with the
//! reference implementation) is lexed here by hand, for two reasons the shared expression layer
//! of `biodivine-lib-io-core` cannot express with its public builder:
//!
//! - a species name that is not SId-shaped is written in double quotes and may contain spaces
//!   and other characters; the shared tokenizer has no notion of a quoted identifier, and its
//!   identifier classes cannot include a space without making the unquoted text `A B` a single
//!   name — which is defect T3 of the reference implementation (it deletes every space before
//!   tokenizing, so `A B` reads as `AB`). Here `A B` is two tokens and the parser rejects it;
//! - the threshold shorthand `A:2` (a level comparison `A >= 2`) needs the `:` to be read in the
//!   context of the name before it.
//!
//! The trees are those of the shared expression layer, whose printing, comparison, cloning and
//! drop are iterative; this lexer is a linear scan.

use biodivine_lib_io_core::Span;

use crate::rule::RuleProblem;

/// One token of a rule, with the byte range it was read from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Tok {
    pub(crate) kind: Kind,
    pub(crate) start: usize,
    pub(crate) end: usize,
}

/// What a token is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Kind {
    /// A bare species name: an SId shape, `[A-Za-z_][A-Za-z0-9_]*`.
    Ident,
    /// A quoted species name; the token text is the name **without** the quotes, and its
    /// interior characters — spaces included — are kept exactly (defect T3).
    QuotedName,
    /// A run of ASCII digits.
    Number,
    /// The keyword `TRUE`.
    True,
    /// The keyword `FALSE`.
    False,
    /// A logical or comparison operator, exactly as written (`==` is kept as written; the
    /// printer canonicalises it to `=`).
    Op(&'static str),
    /// `(`.
    Open,
    /// `)`.
    Close,
    /// The `:` of the threshold shorthand `A:2`; the parser expects a [`Kind::Number`] after it.
    Colon,
}

/// Lexes one rule.
///
/// Returns the tokens and every lexical diagnostic; when the diagnostics are not empty the
/// caller must not parse the token stream (the report is the lexical ones, without cascading
/// parser errors).
pub(crate) fn lex(text: &str) -> (Vec<Tok>, Vec<RuleProblem>) {
    let bytes = text.as_bytes();
    let mut toks = Vec::new();
    let mut diags = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        let c = bytes[i];
        match c {
            b' ' | b'\t' | b'\r' | b'\n' => i += 1,
            b'"' => {
                // A quoted name: everything up to the next quote, interior characters kept.
                let start = i;
                match text[i + 1..].find('"') {
                    Some(rel) => {
                        let close = i + 1 + rel;
                        let interior = &text[i + 1..close];
                        if interior.is_empty() {
                            diags.push(RuleProblem {
                                code: "invalid-quoted-name",
                                span: Span::new(start, close + 1),
                                message: "an empty quoted name; a quoted name must contain the \
                                          name of a species"
                                    .into(),
                            });
                        } else {
                            toks.push(Tok {
                                kind: Kind::QuotedName,
                                start,
                                end: close + 1,
                            });
                        }
                        i = close + 1;
                    }
                    None => {
                        diags.push(RuleProblem {
                            code: "invalid-quoted-name",
                            span: Span::new(start, text.len()),
                            message: "a quoted name without its closing double quote".into(),
                        });
                        i = text.len();
                    }
                }
            }
            b'0'..=b'9' => {
                let start = i;
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    i += 1;
                }
                toks.push(Tok {
                    kind: Kind::Number,
                    start,
                    end: i,
                });
            }
            b'A'..=b'Z' | b'a'..=b'z' | b'_' => {
                let start = i;
                while i < bytes.len()
                    && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_')
                {
                    i += 1;
                }
                let word = &text[start..i];
                let kind = match word {
                    "TRUE" => Kind::True,
                    "FALSE" => Kind::False,
                    _ => Kind::Ident,
                };
                toks.push(Tok { kind, start, end: i });
            }
            b'(' => {
                toks.push(Tok {
                    kind: Kind::Open,
                    start: i,
                    end: i + 1,
                });
                i += 1;
            }
            b')' => {
                toks.push(Tok {
                    kind: Kind::Close,
                    start: i,
                    end: i + 1,
                });
                i += 1;
            }
            b':' => {
                // The threshold shorthand: `:` is valid only directly before a level.
                if i + 1 < bytes.len() && bytes[i + 1].is_ascii_digit() {
                    toks.push(Tok {
                        kind: Kind::Colon,
                        start: i,
                        end: i + 1,
                    });
                    i += 1;
                } else {
                    diags.push(RuleProblem {
                        code: "unexpected-character",
                        span: Span::new(i, i + 1),
                        message: "unexpected character `:`; a colon is valid only in the \
                                  threshold shorthand `A:2`, which reads `A >= 2`"
                            .into(),
                    });
                    i += 1;
                }
            }
            _ => {
                // Operators and everything else.
                let (symbol, kind) = match c {
                    b'&' => ("&", Kind::Op("&")),
                    b'|' => ("|", Kind::Op("|")),
                    b'^' => ("^", Kind::Op("^")),
                    b'!' if bytes.get(i + 1) == Some(&b'=') => ("!=", Kind::Op("!=")),
                    b'!' => ("!", Kind::Op("!")),
                    b'>' if bytes.get(i + 1) == Some(&b'=') => (">=", Kind::Op(">=")),
                    b'>' => (">", Kind::Op(">")),
                    b'<' if bytes.get(i + 1) == Some(&b'=') => ("<=", Kind::Op("<=")),
                    b'<' => ("<", Kind::Op("<")),
                    b'=' if bytes.get(i + 1) == Some(&b'=') => ("==", Kind::Op("==")),
                    b'=' => ("=", Kind::Op("=")),
                    _ => {
                        let ch = text[i..].chars().next().expect("a byte is a char boundary");
                        diags.push(RuleProblem {
                            code: "unexpected-character",
                            span: Span::new(i, i + ch.len_utf8()),
                            message: format!(
                                "unexpected character `{ch}`; a rule holds species names (bare \
                                 when SId-shaped, quoted otherwise), the levels 0, 1, 2, …, the \
                                 keywords TRUE and FALSE, the operators & | ^ ! ( ) and the \
                                 comparisons >= > <= < = ==",
                            ),
                        });
                        i += ch.len_utf8();
                        continue;
                    }
                };
                toks.push(Tok {
                    kind,
                    start: i,
                    end: i + symbol.len(),
                });
                i += symbol.len();
            }
        }
    }
    (toks, diags)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(text: &str) -> Vec<Kind> {
        lex(text).0.into_iter().map(|t| t.kind).collect()
    }

    #[test]
    fn a_quoted_name_keeps_its_interior_spaces() {
        // T3: the reference drops the spaces inside a quoted name; the specification keeps the
        // characters of a name.
        let (toks, diags) = lex("IKK & ! \"NFκB complex\"");
        assert!(diags.is_empty());
        assert_eq!(
            toks.iter()
                .map(|t| t.kind.clone())
                .collect::<Vec<_>>(),
            vec![
                Kind::Ident,
                Kind::Op("&"),
                Kind::Op("!"),
                Kind::QuotedName,
            ],
        );
        let quoted = &toks[3];
        assert_eq!(text_of("IKK & ! \"NFκB complex\"", quoted), "\"NFκB complex\"");
    }

    #[test]
    fn two_bare_names_are_two_tokens() {
        // T3: `A B` is not the name `AB`; it is two tokens, which the parser rejects.
        assert_eq!(kinds("A B"), vec![Kind::Ident, Kind::Ident]);
    }

    #[test]
    fn the_colon_shorthand_is_one_colon_before_a_number() {
        assert_eq!(kinds("A:2"), vec![Kind::Ident, Kind::Colon, Kind::Number]);
        let (_, diags) = lex("A:");
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].code, "unexpected-character");
    }

    #[test]
    fn the_longest_operator_wins() {
        assert_eq!(
            kinds(">= <= == != > < = ! & | ^"),
            vec![
                Kind::Op(">="),
                Kind::Op("<="),
                Kind::Op("=="),
                Kind::Op("!="),
                Kind::Op(">"),
                Kind::Op("<"),
                Kind::Op("="),
                Kind::Op("!"),
                Kind::Op("&"),
                Kind::Op("|"),
                Kind::Op("^"),
            ],
        );
    }

    #[test]
    fn the_keywords_are_recognised() {
        assert_eq!(kinds("TRUE"), vec![Kind::True]);
        assert_eq!(kinds("FALSE"), vec![Kind::False]);
        // A longer name that starts with a keyword is one identifier.
        assert_eq!(kinds("TRUEX"), vec![Kind::Ident]);
    }

    fn text_of<'a>(text: &'a str, tok: &Tok) -> &'a str {
        &text[tok.start..tok.end]
    }
}