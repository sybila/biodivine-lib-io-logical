use biodivine_lib_io_core::{Associativity, CallSpec, Dialect, NumberSpec, Operator};
use std::sync::LazyLock;

static DIALECT: LazyLock<Dialect> = LazyLock::new(|| {
    Dialect::builder()
        .with_operator(Operator::binary("=>", 0, Associativity::Right))
        .with_operator(Operator::nary("|", 1))
        .with_operator(Operator::nary("&", 2))
        .with_operator(Operator::prefix("!", 3))
        .with_numbers(NumberSpec::Integer)
        .with_calls(CallSpec::any())
        .build()
        .expect("the dialect is valid")
});

/// The rules of `.bnet` expressions: `!` binds tightest, then `&`, then `|`, then `=>`.
///
/// Use it to parse or print a single update function. The dialect is more general than the
/// format: it allows any function name and any number, because it cannot describe functions with a
/// variable number of arguments. The parser of the model and [`BnetModel::add_rule`] check the rest.
///
/// ```
/// use biodivine_lib_io_bnet::dialect;
/// use biodivine_lib_io_core::parse_expression;
///
/// let function = parse_expression(dialect(), "(!a) | (b & c)").expect("valid");
/// assert_eq!(dialect().print_expression(function.value()), "!a | b & c");
/// ```
///
/// [`BnetModel::add_rule`]: crate::BnetModel::add_rule
pub fn dialect() -> &'static Dialect {
    &DIALECT
}
