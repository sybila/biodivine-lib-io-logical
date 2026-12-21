//! The expression rules of the BooleanNet format, as data for the shared expression layer.
//!
//! The file parser of this crate is hand-written (its lexer keeps the spans of the rank labels,
//! the initial-value chains and the comments), so this dialect exists for the *users* of the
//! crate: parsing an expression of the format from text, to build an update rule, and printing
//! one in the format's spelling. The test module below checks that the dialect and the file
//! parser agree on the trees they build, so the two cannot drift apart silently.

use biodivine_lib_io_core::{
    Associativity, CallSpec, CharClass, Dialect, IdentifierSpec, NumberSpec, Operator,
};

use crate::parser::NESTING_LIMIT;

/// The dialect of BooleanNet expressions.
///
/// The grammar of the format is `not` binding tightest, then `and`, then `or`, all of them
/// left-associative words; names are the identifiers of the format (letters, digits, `_`, `+`
/// and `-`, with a letter, `_`, `+` or `-` first). The reserved words `True`, `False` and
/// `Random` are read as names inside an expression, exactly as the file parser reads them; a
/// name that is one of `and`, `or` or `not` cannot be an operand and the dialect rejects it as
/// an operator in operand position. Calls are not part of the grammar and are rejected, and so
/// are bare numbers: names such as `IL-2` or `Ca2+c` matter far more in real files than numbers
/// that the file parser only accepts with a warning (`number-outside-grammar`).
///
/// ```
/// use biodivine_lib_io_booleannet::dialect;
/// use biodivine_lib_io_core::parse_expression;
///
/// let dialect = dialect();
/// let tree = parse_expression(&dialect, "not a and b or c").expect("valid").into_value();
/// assert_eq!(dialect.print_expression(&tree), "not a and b or c");
/// ```
pub fn dialect() -> Dialect {
    let identifier = CharClass::ascii_letters()
        .union(CharClass::underscore())
        .union(CharClass::empty().with_char('+'))
        .union(CharClass::empty().with_char('-'));
    Dialect::builder()
        .with_operator(Operator::binary("or", 1, Associativity::Left))
        .with_operator(Operator::binary("and", 2, Associativity::Left))
        .with_operator(Operator::prefix("not", 3))
        .with_identifier_spec(IdentifierSpec::new(
            identifier.clone(),
            identifier.union(CharClass::ascii_digits()),
        ))
        .with_numbers(NumberSpec::None)
        .with_calls(CallSpec::none())
        .with_nesting_limit(NESTING_LIMIT)
        .build()
        .expect("the BooleanNet dialect is valid by construction")
}

#[cfg(test)]
mod tests {
    use super::*;
    use biodivine_lib_io_core::parse_expression;

    /// Parses `x* = <expr>` with the file parser and returns its function.
    fn from_file(expr: &str) -> biodivine_lib_io_core::Expression {
        let model = crate::BooleannetModel::parse(&format!("x* = {expr}\n"))
            .expect("a valid rule")
            .into_value();
        model.rules().next().expect("one rule").function().clone()
    }

    #[test]
    fn the_dialect_and_the_file_parser_agree() {
        for expr in [
            "a",
            "not a",
            "a and b",
            "a or b",
            "not a and b",
            "a and b or c",
            "a and b and c",
            "a or b or c",
            "not not a",
            "(a or b) and c",
            "not (a and b)",
            "True",
            "False",
            "Random",
            "a+b",
            "IL-2",
            "_x",
            "x1",
        ] {
            let via_dialect = parse_expression(&dialect(), expr)
                .unwrap_or_else(|e| panic!("{expr:?}: {e}"))
                .into_value();
            let via_parser = from_file(expr);
            assert_eq!(
                via_dialect, via_parser,
                "the trees differ for {expr:?}: {via_dialect:?} vs {via_parser:?}"
            );
        }
    }

    #[test]
    fn calls_are_rejected() {
        assert!(parse_expression(&dialect(), "f(a)").is_err());
    }
}
