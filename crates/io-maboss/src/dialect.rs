//! The operator table of the MaBoSS expression grammars, as data.
//!
//! Both grammars of the format — `BooleanGrammar.{l,y}` for a `.bnd` file and
//! `RunConfigGrammar.{l,y}` for a `.cfg` file — group their expressions the same way, from the
//! loosest to the tightest:
//!
//! ```text
//! conditional   c ? a : b            (the two branches are whole expressions; groups to the right)
//! xor           a XOR b,  a ^ b      (left)
//! or            a OR b,  a || b,  a | b   (right)
//! and           a AND b, a && b, a & b    (right)
//! equality      a == b,  a != b      (left; `.cfg` files have no equality operator at all)
//! relational    a < b, a > b, a <= b, a >= b   (left; a `.cfg` file has `<` and `>` only)
//! additive      a + b, a - b         (left)
//! multiplicative a * b, a / b        (left)
//! unary         !a, NOT a, -a, +a
//! call          f(a, b)
//! ```
//!
//! The table below is the same order as precedence numbers (a larger number binds tighter). The
//! printer of `biodivine-lib-io-core` reads it; the parser of this crate applies it.
//!
//! Two spellings of one operator are one operator: `&&` and `&` and `AND` are the format's
//! single logical and, `||`, `|` and `OR` its logical or, `XOR` and `^` its exclusive or, `NOT`
//! and `!` its negation. The case of a word operator does not matter (`strcasecmp` in the
//! reference lexer). The parser writes the canonical symbol of the tree — `&`, `|`, `^`, `!`,
//! `==`, `!=`, `<=`, `>=`, `<`, `>`, `+`, `-`, `*`, `/` — so a file that writes `AND` prints
//! back with `&`; the spelling of an operator is the one thing a round trip may change.

use std::sync::OnceLock;

use biodivine_lib_io_core::{Associativity, CallSpec, Dialect, NumberSpec, Operator};

/// How deep an expression may nest: the number of grouping constructs — open parentheses, call
/// argument lists, prefix-operator applications and conditional operators — open at the same
/// time.
///
/// The limit is far above the default of the shared expression layer, as in the `.aeon` and
/// TabularQual readers: models converted from other formats can carry deep expression chains,
/// and every one of them should be readable. The parser of this crate is a loop over explicit
/// stacks, and the tree prints, compares, clones and drops iteratively, so even the deepest
/// expression costs memory proportional to the input and never the stack. Inputs deeper than
/// the limit receive the `nesting-too-deep` diagnostic.
pub(crate) const NESTING_LIMIT: usize = 1_000_000;

/// Which file the expressions of an expression come from: the Boolean network (`.bnd`) or the
/// run configuration (`.cfg`).
///
/// The two grammars share their precedence table but not their operator set: the lexer of a
/// `.cfg` file has no rule for a multi-character operator, so a `.cfg` expression has `!`, `+`,
/// `-`, `*`, `/`, `<`, `>`, `^` and the conditional, and nothing else — no `&&`, no `==`, no
/// `<=`, no word operators. The reference grammar file declares the wider set of tokens and its
/// lexer can never produce them; this crate follows the lexer, which is what the reference
/// implementation runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum FileKind {
    /// A `.bnd` file: the full operator set of the table.
    Network,
    /// A `.cfg` file: the single-character operators its lexer can produce.
    Configuration,
}

impl FileKind {
    /// Whether the canonical operator `symbol` may appear in an expression of this file.
    pub(crate) fn allows(self, symbol: &str) -> bool {
        match self {
            FileKind::Network => matches!(
                symbol,
                "|" | "&"
                    | "^"
                    | "=="
                    | "!="
                    | "<="
                    | ">="
                    | "<"
                    | ">"
                    | "+"
                    | "-"
                    | "*"
                    | "/"
            ),
            FileKind::Configuration => matches!(symbol, "^" | "<" | ">" | "+" | "-" | "*" | "/"),
        }
    }

    /// Whether the prefix operator `symbol` may appear in an expression of this file. The two
    /// files have the same prefix operators.
    pub(crate) fn allows_prefix(self, symbol: &str) -> bool {
        matches!(symbol, "!" | "-" | "+")
    }
}

/// The canonical symbol of an operator written `written`, or [`None`] when the format has no
/// such operator. Word operators match in any case, as the reference lexer does.
pub(crate) fn canonical_binary(written: &str) -> Option<&'static str> {
    match written.to_ascii_uppercase().as_str() {
        "&&" | "&" | "AND" => Some("&"),
        "||" | "|" | "OR" => Some("|"),
        "XOR" | "^" => Some("^"),
        "==" => Some("=="),
        "!=" => Some("!="),
        "<=" => Some("<="),
        ">=" => Some(">="),
        "<" => Some("<"),
        ">" => Some(">"),
        "+" => Some("+"),
        "-" => Some("-"),
        "*" => Some("*"),
        "/" => Some("/"),
        _ => None,
    }
}

/// The canonical symbol of a prefix operator written `written`, or [`None`].
pub(crate) fn canonical_prefix(written: &str) -> Option<&'static str> {
    match written.to_ascii_uppercase().as_str() {
        "!" | "NOT" => Some("!"),
        "-" => Some("-"),
        "+" => Some("+"),
        _ => None,
    }
}

/// The one dialect of the format, built once: the printer of `biodivine-lib-io-core` asks for a
/// precedence on every node of a tree, and building the dialect anew each time would dominate
/// the cost of printing.
static CACHED: OnceLock<Dialect> = OnceLock::new();

/// The expression dialect of the format: the operators of the table above, C-style identifiers,
/// real numeric literals, calls of any name with any number of arguments (the format lets a
/// user function be called, and the set of functions is not part of the file), and the nesting
/// limit of [`NESTING_LIMIT`].
///
/// The dialect describes the operators the printer needs and the shape of the tokens; the
/// lexical rules of the two files — the `$` of a parameter, the `@` of an alias, the strings of
/// a `.bnd` file, the `TRUE` and `FALSE` of a `.cfg` file, the numeric literals of the two
/// lexers — live in the lexer of this crate, which reads exactly what the reference grammars
/// read.
///
/// ```
/// use biodivine_lib_io_maboss::dialect;
///
/// let dialect = dialect();
/// // The grammar nests xor < or < and < equality < relational < additive < multiplicative:
/// let xor = dialect.find_operator("^").expect("the xor of the format");
/// let or = dialect.find_operator("|").expect("the or of the format");
/// let and = dialect.find_operator("&").expect("the and of the format");
/// assert!(xor.precedence() < or.precedence());
/// assert!(or.precedence() < and.precedence());
/// ```
pub fn dialect() -> Dialect {
    cached().clone()
}

pub(crate) fn cached() -> &'static Dialect {
    CACHED.get_or_init(build)
}

fn build() -> Dialect {
    Dialect::builder()
        // Loosest first in grammar order; a larger number binds tighter. The conditional is not
        // an operator of the dialect (it takes three operands); the parser of this crate handles
        // it and the shared printer parenthesises it correctly.
        .with_operator(Operator::binary("^", 2, Associativity::Left))
        .with_operator(Operator::binary("|", 3, Associativity::Right))
        .with_operator(Operator::binary("&", 4, Associativity::Right))
        .with_operator(Operator::binary("==", 5, Associativity::Left))
        .with_operator(Operator::binary("!=", 5, Associativity::Left))
        .with_operator(Operator::binary("<", 6, Associativity::Left))
        .with_operator(Operator::binary(">", 6, Associativity::Left))
        .with_operator(Operator::binary("<=", 6, Associativity::Left))
        .with_operator(Operator::binary(">=", 6, Associativity::Left))
        .with_operator(Operator::binary("+", 7, Associativity::Left))
        .with_operator(Operator::binary("-", 7, Associativity::Left))
        .with_operator(Operator::binary("*", 8, Associativity::Left))
        .with_operator(Operator::binary("/", 8, Associativity::Left))
        .with_operator(Operator::prefix("!", 9))
        .with_operator(Operator::prefix("-", 9))
        .with_operator(Operator::prefix("+", 9))
        .with_numbers(NumberSpec::Real)
        // The format calls the functions a user links into the simulation; which names exist is
        // not part of the file, so any name may be called with any number of arguments.
        .with_calls(CallSpec::any())
        .with_nesting_limit(NESTING_LIMIT)
        .build()
        .expect("the MaBoSS dialect is valid by construction")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_precedence_table_follows_the_grammar() {
        // The grammar nests conditional < xor < or < and < equality < relational < additive <
        // multiplicative < unary, so a larger number binds tighter along that chain.
        let dialect = dialect();
        let prec = |symbol: &str| dialect.find_operator(symbol).map(|op| op.precedence());
        assert!(prec("^").unwrap() < prec("|").unwrap());
        assert!(prec("|").unwrap() < prec("&").unwrap());
        assert!(prec("&").unwrap() < prec("==").unwrap());
        assert!(prec("==").unwrap() < prec("<").unwrap());
        assert!(prec("<").unwrap() < prec("+").unwrap());
        assert!(prec("+").unwrap() < prec("*").unwrap());
        assert!(prec("*").unwrap() < prec("!").unwrap());
    }

    #[test]
    fn the_spellings_of_one_operator_canonicalise_to_one_symbol() {
        assert_eq!(canonical_binary("&&"), Some("&"));
        assert_eq!(canonical_binary("&"), Some("&"));
        assert_eq!(canonical_binary("AND"), Some("&"));
        assert_eq!(canonical_binary("and"), Some("&"));
        assert_eq!(canonical_binary("Or"), Some("|"));
        assert_eq!(canonical_binary("XOR"), Some("^"));
        assert_eq!(canonical_prefix("NOT"), Some("!"));
        assert_eq!(canonical_prefix("not"), Some("!"));
        assert_eq!(canonical_prefix("!"), Some("!"));
        assert_eq!(canonical_binary("%"), None);
        assert_eq!(canonical_prefix("AND"), None);
    }

    #[test]
    fn a_configuration_file_has_the_operators_its_lexer_can_produce() {
        assert!(FileKind::Configuration.allows("^"));
        assert!(!FileKind::Configuration.allows("&"));
        assert!(!FileKind::Configuration.allows("=="));
        assert!(FileKind::Network.allows("=="));
        assert!(FileKind::Network.allows_prefix("!"));
    }
}