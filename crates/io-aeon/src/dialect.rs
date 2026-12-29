use biodivine_lib_io_core::{
    Associativity, CallSpec, CharClass, Dialect, IdentifierSpec, NumberSpec, Operator,
};
use std::sync::LazyLock;

static DIALECT: LazyLock<Dialect> = LazyLock::new(|| {
    let name = CharClass::unicode_letters()
        .union(CharClass::unicode_digits())
        .union(CharClass::underscore())
        .with_char('{')
        .with_char('}');
    Dialect::builder()
        .with_operator(Operator::binary("<=>", 0, Associativity::Right))
        .with_operator(Operator::binary("=>", 1, Associativity::Right))
        .with_operator(Operator::nary("|", 2))
        .with_operator(Operator::nary("&", 3))
        .with_operator(Operator::binary("^", 4, Associativity::Right))
        .with_operator(Operator::prefix("!", 5))
        .with_identifier_spec(IdentifierSpec::new(name.clone(), name))
        .with_numbers(NumberSpec::None)
        .with_calls(CallSpec::any())
        .build()
        .expect("the dialect is valid")
});

/// The rules of `.aeon` expressions: `!` binds tightest, then `^`, `&`, `|`, `=>` and `<=>`.
///
/// Use it to parse or print a single update function. A name can start with a digit or consist only
/// of digits, so there are no numbers: the constants `0`, `1`, `true` and `false` are
/// [`Expression::Identifier`]s. The dialect does not check how names are used; the parser of the
/// model and [`AeonModel::add_update_function`] do that.
///
/// ```
/// use biodivine_lib_io_aeon::dialect;
/// use biodivine_lib_io_core::parse_expression;
///
/// let function = parse_expression(dialect(), "(!a) | (b & f(c, 1))").expect("valid");
/// assert_eq!(dialect().print_expression(function.value()), "!a | b & f(c, 1)");
/// ```
///
/// [`Expression::Identifier`]: crate::Expression::Identifier
/// [`AeonModel::add_update_function`]: crate::AeonModel::add_update_function
pub fn dialect() -> &'static Dialect {
    &DIALECT
}

/// Whether `name` is a constant, and therefore not the name of a variable or a function.
pub(crate) fn is_constant(name: &str) -> bool {
    matches!(name, "true" | "false" | "0" | "1") || is_legacy_constant(name)
}

/// Whether `name` is a constant that is not a part of the grammar, but is accepted.
pub(crate) fn is_legacy_constant(name: &str) -> bool {
    matches!(name, "True" | "False")
}
