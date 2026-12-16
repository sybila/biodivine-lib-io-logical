//! The expression rules of the `.bnet` format, as data for the shared expression layer.

use biodivine_lib_io_core::{
    Associativity, CallSpec, CharClass, Dialect, IdentifierSpec, NumberSpec, Operator,
};

/// The dialect of `.bnet` expressions.
///
/// The operators follow the grammar of the R package BoolNet (`boolnet-loadNetwork.Rd`): `!`
/// binds tightest, then `&`, then `|`. `=>` is **not** part of that grammar; it is accepted
/// because other tools (and older readers of `.bnet` files) accept it, with the warning
/// `operator-outside-grammar`, and it binds loosest of all, like an implication.
///
/// Calls are checked by the parser of this crate, not by the dialect: `all`, `any`, `maj`,
/// `sumgt` and `sumlt` take a variable number of arguments, which the dialect's fixed-arity
/// function declarations cannot express, so the dialect allows any name to be called and the
/// parser validates the result (`invalid-function`).
///
/// # The nesting limit
///
/// The nesting limit is far above the default of the shared expression layer: real `.bnet`
/// models nest tens of thousands of parentheses deep (six models of the reference corpus of
/// 285 models reach 8,500 to 53,000), and every one of them must parse. The limit exists only
/// to keep the input proportional to the work: the depth of an expression cannot exceed its
/// length, and the parser, the printer, the comparison and the drop of a parsed expression are
/// all iterative, so even the deepest expression costs memory proportional to the file and
/// never the stack. Inputs deeper than the limit still receive the `nesting-too-deep`
/// diagnostic.
pub(crate) fn bnet_dialect() -> Dialect {
    Dialect::builder()
        .with_operator(Operator::binary("|", 1, Associativity::Left))
        .with_operator(Operator::binary("&", 2, Associativity::Left))
        .with_operator(Operator::prefix("!", 3))
        .with_operator(Operator::binary("=>", 0, Associativity::Right))
        .with_identifier_spec(IdentifierSpec::new(
            CharClass::ascii_letters().union(CharClass::underscore()),
            CharClass::ascii_letters()
                .union(CharClass::underscore())
                .union(CharClass::ascii_digits()),
        ))
        .with_numbers(NumberSpec::Integer)
        .with_calls(CallSpec::any())
        .with_nesting_limit(NESTING_LIMIT)
        .build()
        .expect("the .bnet dialect is valid by construction")
}

/// How deep an expression may nest; see [`bnet_dialect`].
pub(crate) const NESTING_LIMIT: usize = 1_000_000;

#[cfg(test)]
mod tests {
    use super::*;
    use biodivine_lib_io_core::parse_expression;

    #[test]
    fn operators_have_the_grammar_s_precedence() {
        let dialect = bnet_dialect();
        // `!` binds tightest, then `&`, then `|`.
        let tree = parse_expression(&dialect, "!a | b & c").expect("valid");
        assert_eq!(dialect.print_expression(tree.value()), "!a | b & c");
        // Parens change the grouping and are printed when needed.
        let tree = parse_expression(&dialect, "(!a | b) & c").expect("valid");
        assert_eq!(dialect.print_expression(tree.value()), "(!a | b) & c");
    }

    #[test]
    fn implication_binds_loosest() {
        let dialect = bnet_dialect();
        let tree = parse_expression(&dialect, "a => b & c").expect("valid");
        assert_eq!(dialect.print_expression(tree.value()), "a => b & c");
        let tree = parse_expression(&dialect, "a & b => c").expect("valid");
        assert_eq!(dialect.print_expression(tree.value()), "a & b => c");
    }
}
