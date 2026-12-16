//! The expression rules of the `.aeon` format, as data for the shared expression layer.

use biodivine_lib_io_core::{
    Associativity, CallSpec, CharClass, Dialect, IdentifierSpec, NumberSpec, Operator,
};

/// The characters a `.aeon` name is made of: the one definition of a name for the whole format
/// (defect D13). Unicode letters and numbers (what `char::is_alphanumeric` accepts), the
/// underscore, and the curly braces `{` and `}`. A name may start with any of them, digits
/// included; a name that reads as one of the constants (see [`crate::is_constant_text`]) is
/// rejected where a variable or a function is expected (defect D12).
pub(crate) fn name_chars() -> CharClass {
    CharClass::ascii_letters()
        .union(CharClass::ascii_digits())
        .union(CharClass::underscore())
        .union(CharClass::unicode_letters())
        .union(CharClass::unicode_digits())
        .with_char('{')
        .with_char('}')
}

/// Whether `text` is one of the constant spellings of the format: `true`, `false`, `0`, `1`,
/// and — outside the documented grammar, accepted by older readers — `True` and `False`.
///
/// The spellings are constants wherever an expression is read, so they are never variable names
/// and never function names (defect D12 makes a variable with such a name a diagnostic).
pub(crate) fn is_constant_text(text: &str) -> bool {
    matches!(text, "true" | "false" | "0" | "1" | "True" | "False")
}

/// The dialect of `.aeon` expressions.
///
/// The operators follow the reference implementation of the format: `!` binds tightest, then
/// `^`, then `&`, then `|`, then `=>` (implication), then `<=>` (equivalence) — so `a & b ^ c`
/// groups as `a & (b ^ c)`. **Every binary operator groups to the right**, exactly as the
/// reference parser builds its trees; the associativity is data of the dialect, not of a
/// private parser, and a test compares the trees with the reference implementation's.
///
/// Identifiers are `.aeon` names (see [`name_chars`]); there are no numeric literals — `0` and
/// `1` are names that the format reads as constants, so the dialect keeps them as identifiers.
/// Any name may be called with any number of arguments (uninterpreted function parameters);
/// whether a call is consistent with the rest of the model is checked by the parser of this
/// crate, not by the dialect.
///
/// # The nesting limit
///
/// The nesting limit is far above the default of the shared expression layer, as in the sibling
/// format crates: expressions can reach the crate from converted models whose right-associative
/// operators print with one parenthesis per term, and the whole pipeline (parse, print, compare,
/// clone, drop) is iterative, so the limit only keeps the work proportional to the input.
/// Inputs deeper than the limit still receive the `nesting-too-deep` diagnostic.
pub(crate) fn aeon_dialect() -> Dialect {
    Dialect::builder()
        .with_operator(Operator::binary("<=>", 1, Associativity::Right))
        .with_operator(Operator::binary("=>", 2, Associativity::Right))
        .with_operator(Operator::binary("|", 3, Associativity::Right))
        .with_operator(Operator::binary("&", 4, Associativity::Right))
        .with_operator(Operator::binary("^", 5, Associativity::Right))
        .with_operator(Operator::prefix("!", 6))
        .with_identifier_spec(IdentifierSpec::new(name_chars(), name_chars()))
        .with_numbers(NumberSpec::None)
        .with_calls(CallSpec::any())
        .with_nesting_limit(NESTING_LIMIT)
        .build()
        .expect("the .aeon dialect is valid by construction")
}

/// How deep an expression may nest; see [`aeon_dialect`].
pub(crate) const NESTING_LIMIT: usize = 1_000_000;

#[cfg(test)]
mod tests {
    use super::*;
    use biodivine_lib_io_core::{Associativity, Expression, Span, parse_expression};

    #[test]
    fn every_binary_operator_is_right_associative_in_the_dialect_data() {
        let dialect = aeon_dialect();
        for symbol in ["<=>", "=>", "|", "&", "^"] {
            let operator = dialect
                .find_operator(symbol)
                .unwrap_or_else(|| panic!("the dialect defines {symbol}"));
            assert_eq!(
                operator.associativity(),
                Associativity::Right,
                "{symbol} must group to the right"
            );
        }
    }

    #[test]
    fn precedence_follows_the_reference_implementation() {
        let dialect = aeon_dialect();
        // Trap S1 in .aeon: `^` binds tighter than `&`, so `a & b ^ c` is `a & (b ^ c)`. The
        // minimal-parentheses printing of that tree is the bare text; the tree itself is the
        // check.
        let tree = parse_expression(&dialect, "a & b ^ c").expect("valid");
        let expected = Expression::infix(
            Expression::identifier("a", Span::new(0, 1)),
            "&",
            Expression::infix(
                Expression::identifier("b", Span::new(4, 5)),
                "^",
                Expression::identifier("c", Span::new(8, 9)),
            ),
        );
        assert_eq!(tree.value(), &expected);
        // The other grouping needs its parentheses, and prints them.
        let tree = parse_expression(&dialect, "(a & b) ^ c").expect("valid");
        assert_eq!(dialect.print_expression(tree.value()), "(a & b) ^ c");
        // The full precedence chain, loosest first: <=>, =>, |, &, ^. The bare text already
        // parses to that grouping, so the minimal-parentheses printing keeps it bare.
        let tree = parse_expression(&dialect, "a <=> b => c | d & e ^ f").expect("valid");
        assert_eq!(
            dialect.print_expression(tree.value()),
            "a <=> b => c | d & e ^ f"
        );
        // A different grouping of the same operators needs its parentheses.
        let tree = parse_expression(&dialect, "(a <=> b) => c").expect("valid");
        assert_eq!(dialect.print_expression(tree.value()), "(a <=> b) => c");
        // Right-associativity: `a & b & c` is `a & (b & c)`, so the other grouping prints
        // with parentheses.
        let tree = parse_expression(&dialect, "(a & b) & c").expect("valid");
        assert_eq!(dialect.print_expression(tree.value()), "(a & b) & c");
    }

    #[test]
    fn names_cover_braces_and_non_ascii_letters() {
        let dialect = aeon_dialect();
        let tree = parse_expression(&dialect, "a{1} & β").expect("valid");
        assert_eq!(dialect.print_expression(tree.value()), "a{1} & β");
    }

    #[test]
    fn digits_are_names_not_numbers() {
        let dialect = aeon_dialect();
        // `123` is one identifier, never a numeric literal.
        let tree = parse_expression(&dialect, "123").expect("valid");
        assert!(matches!(
            tree.value(),
            biodivine_lib_io_core::Expression::Identifier { .. }
        ));
        assert!(is_constant_text("1"));
        assert!(!is_constant_text("123"));
    }
}
