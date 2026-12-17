//! The operator table of the TabularQual rule format, as data.
//!
//! The specification (Table 5, Table 6 and the paragraph after them) fixes the operators, their
//! precedence and their associativity:
//!
//! > "When parentheses are absent, operators bind in the following order (highest to lowest):
//! > comparison operators (>=, >, <=, <, =, !=), then NOT (!), AND (&), XOR (^), OR (|).
//! > Comparison expressions such as A >= 2 are treated as atomic terms before any logical
//! > operator is applied. All binary operators are left-associative."
//!
//! The parser and the printer of this crate implement exactly this table; the function here
//! exposes it as data, so that tests and users can read the format's operator rules without
//! running a parse.

use std::sync::OnceLock;

use biodivine_lib_io_core::{
    Associativity, CallSpec, CharClass, Dialect, IdentifierSpec, NumberSpec, Operator,
};

/// The one dialect of the format, built once: the printer asks for a precedence on every node of
/// a tree, and building the dialect anew each time dominated the cost of printing a chain of a
/// hundred thousand operators.
static CACHED: OnceLock<Dialect> = OnceLock::new();

/// How deep a rule may nest (grouping parentheses).
///
/// The limit is far above the default of the shared expression layer, as in the `.bnet` reader:
/// models converted from other formats can carry deep expression chains, and every one of them
/// should be readable. The parser, the printer, the comparison and the drop of a parsed
/// expression are iterative, so even the deepest expression costs memory proportional to the
/// input and never the stack. Inputs deeper than the limit receive the `nesting-too-deep`
/// diagnostic.
pub(crate) const NESTING_LIMIT: usize = 1_000_000;

/// The operators of a TabularQual rule, from the loosest to the tightest.
///
/// `|` (1), `^` (2), `&` (3) are left-associative binary operators; `!` (4) is a prefix
/// operator; the comparison operators (5) are binary and bind tightest, forming atomic terms
/// `name op level`. The colon notation `A:2` is the comparison `A >= 2` written compactly; it is
/// not an operator of its own.
pub fn dialect() -> Dialect {
    cached().clone()
}

pub(crate) fn cached() -> &'static Dialect {
    CACHED.get_or_init(build)
}

fn build() -> Dialect {
    Dialect::builder()
        .with_operator(Operator::binary("|", 1, Associativity::Left))
        .with_operator(Operator::binary("^", 2, Associativity::Left))
        .with_operator(Operator::binary("&", 3, Associativity::Left))
        .with_operator(Operator::prefix("!", 4))
        .with_operator(Operator::binary(">=", 5, Associativity::Left))
        .with_operator(Operator::binary(">", 5, Associativity::Left))
        .with_operator(Operator::binary("<=", 5, Associativity::Left))
        .with_operator(Operator::binary("<", 5, Associativity::Left))
        .with_operator(Operator::binary("=", 5, Associativity::Left))
        .with_operator(Operator::binary("==", 5, Associativity::Left))
        .with_operator(Operator::binary("!=", 5, Associativity::Left))
        .with_identifier_spec(IdentifierSpec::new(
            // An identifier is an SBML SId (specification section 3): ASCII, a letter or `_`
            // first, then letters, digits and `_`. Names outside this shape are quoted in a
            // rule; the lexer of this crate reads them, the dialect only describes the bare
            // form.
            CharClass::ascii_letters().union(CharClass::underscore()),
            CharClass::ascii_letters()
                .union(CharClass::underscore())
                .union(CharClass::ascii_digits()),
        ))
        .with_numbers(NumberSpec::Integer)
        // A rule has no function calls.
        .with_calls(CallSpec::none())
        .with_nesting_limit(NESTING_LIMIT)
        .build()
        .expect("the TabularQual dialect is valid by construction")
}

/// The precedence of the operator written `symbol`, per [`dialect`].
///
/// The printer uses this; a symbol the format does not define has no precedence and gets
/// parentheses on every side.
pub(crate) fn precedence_of(symbol: &str) -> Option<u8> {
    cached().find_operator(symbol).map(Operator::precedence)
}

/// Whether `symbol` is one of the comparison operators of the format.
pub(crate) fn is_comparison(symbol: &str) -> bool {
    matches!(symbol, ">=" | ">" | "<=" | "<" | "=" | "==" | "!=")
}
