//! Macros that make hand-written models shorter.

/// Creates a [`VariableName`](crate::VariableName) from a string literal.
///
/// The compiler checks that the name is not empty, so there is no error to handle. Use
/// [`VariableName::new`](crate::VariableName::new) for names that are not literals.
///
/// ```
/// use biodivine_lib_io_logical::variable_name;
///
/// assert_eq!(variable_name!("cI").as_str(), "cI");
/// ```
///
/// An empty name is not compiled:
///
/// ```compile_fail
/// biodivine_lib_io_logical::variable_name!("");
/// ```
#[macro_export]
macro_rules! variable_name {
    ($name:literal) => {{
        const { assert!(!$name.is_empty(), "the name of a variable is empty") };
        $crate::VariableName::new($name).expect("the compiler checks that the name is not empty")
    }};
}

/// Creates a [`FunctionName`](crate::FunctionName) from a string literal.
///
/// The compiler checks that the name is not empty, so there is no error to handle. Use
/// [`FunctionName::new`](crate::FunctionName::new) for names that are not literals.
///
/// ```
/// use biodivine_lib_io_logical::function_name;
///
/// assert_eq!(function_name!("f").as_str(), "f");
/// ```
///
/// An empty name is not compiled:
///
/// ```compile_fail
/// biodivine_lib_io_logical::function_name!("");
/// ```
#[macro_export]
macro_rules! function_name {
    ($name:literal) => {{
        const { assert!(!$name.is_empty(), "the name of a function is empty") };
        $crate::FunctionName::new($name).expect("the compiler checks that the name is not empty")
    }};
}

/// Creates a [`Condition`](crate::Condition) from an expression with comparisons, `!`, `&` and `|`.
///
/// ```
/// use biodivine_lib_io_logical::condition;
///
/// // The level of `a` is at least 2 and `b` is not active, or the level of `c` is 0.
/// condition!("a" >= 2 & !"b" | "c" == 0);
/// ```
///
/// - The left side of a comparison is a variable. A string literal is the name of the variable. An
///   identifier is a Rust variable with a [`VariableName`](crate::VariableName), a
///   [`LevelExpression`](crate::LevelExpression), or another condition. Its value is cloned.
/// - The right side is a [`Level`](crate::Level) or a number.
/// - The operators are `<`, `<=`, `==`, `!=`, `>=` and `>`.
/// - Without a comparison, the level must be at least 1. For a Boolean variable, this means that it
///   is active.
/// - `true` and `false` are the constant conditions.
///
/// Comparisons are evaluated first, then `!`, `&`, and `|`. Parentheses change this order.
///
/// # Example
///
/// Larger conditions can be created from smaller ones. A call of an uninterpreted function is also
/// created separately.
///
/// ```
/// use biodivine_lib_io_logical::{Condition, LevelExpression, condition, function_name};
///
/// let is_stressed = condition!("heat" >= 2 | "acid");
/// let arguments = [is_stressed.clone().into(), condition!("signal").into()];
/// let response = LevelExpression::call(function_name!("f"), arguments);
///
/// let condition = condition!(response >= 2 & !(is_stressed & "blocked"));
/// assert!(matches!(condition, Condition::And(parts) if parts.len() == 2));
/// ```
///
/// The macro is made for short conditions. For a condition with more than about 50 names, levels
/// and operators, the compiler can ask for a higher `recursion_limit`.
#[macro_export]
macro_rules! condition {
    ($($expression:tt)+) => {
        $crate::__condition!(@or [] [] $($expression)+)
    };
}

/// The implementation of [`condition!`]. It is separate, so that the documentation does not show it.
///
/// `@or` and `@and` split the expression at their operator. They have a list of finished operands,
/// the tokens of the current operand, and the remaining tokens. `@one` is a single operand.
#[doc(hidden)]
#[macro_export]
macro_rules! __condition {
    (@or [$($done:expr,)*] [$($current:tt)+] | $($rest:tt)+) => {
        $crate::__condition!(
            @or [$($done,)* $crate::__condition!(@and [] [] $($current)+),] [] $($rest)+
        )
    };
    (@or [$($done:expr,)*] [$($current:tt)*] $next:tt $($rest:tt)*) => {
        $crate::__condition!(@or [$($done,)*] [$($current)* $next] $($rest)*)
    };
    (@or [] [$($current:tt)+]) => {
        $crate::__condition!(@and [] [] $($current)+)
    };
    (@or [$($done:expr,)+] [$($current:tt)+]) => {
        $crate::Condition::or([$($done,)+ $crate::__condition!(@and [] [] $($current)+)])
    };

    (@and [$($done:expr,)*] [$($current:tt)+] & $($rest:tt)+) => {
        $crate::__condition!(
            @and [$($done,)* $crate::__condition!(@one $($current)+),] [] $($rest)+
        )
    };
    (@and [$($done:expr,)*] [$($current:tt)*] $next:tt $($rest:tt)*) => {
        $crate::__condition!(@and [$($done,)*] [$($current)* $next] $($rest)*)
    };
    (@and [] [$($current:tt)+]) => {
        $crate::__condition!(@one $($current)+)
    };
    (@and [$($done:expr,)+] [$($current:tt)+]) => {
        $crate::Condition::and([$($done,)+ $crate::__condition!(@one $($current)+)])
    };

    (@one ! $($inner:tt)+) => { !$crate::__condition!(@one $($inner)+) };
    (@one ($($inner:tt)+)) => { $crate::condition!($($inner)+) };
    (@one true) => { $crate::Condition::True };
    (@one false) => { $crate::Condition::False };
    (@one $left:tt) => { $crate::__condition!(@compare $left GreaterOrEqual $crate::Level::ONE) };
    (@one $left:tt < $level:expr) => { $crate::__condition!(@compare $left Less $level) };
    (@one $left:tt <= $level:expr) => { $crate::__condition!(@compare $left LessOrEqual $level) };
    (@one $left:tt == $level:expr) => { $crate::__condition!(@compare $left Equal $level) };
    (@one $left:tt != $level:expr) => { !$crate::__condition!(@compare $left Equal $level) };
    (@one $left:tt >= $level:expr) => {
        $crate::__condition!(@compare $left GreaterOrEqual $level)
    };
    (@one $left:tt > $level:expr) => { $crate::__condition!(@compare $left Greater $level) };

    (@compare $name:literal $operator:ident $level:expr) => {
        $crate::Condition::comparison(
            $crate::variable_name!($name),
            $crate::ComparisonOperator::$operator,
            $level,
        )
    };
    (@compare $value:ident $operator:ident $level:expr) => {
        $crate::Condition::comparison(
            $value.clone(),
            $crate::ComparisonOperator::$operator,
            $level,
        )
    };

    (@ $($other:tt)*) => {
        ::core::compile_error!(
            "expected conditions such as `\"a\"` or `\"a\" >= 2`, with the operators `!`, `&` and `|`"
        )
    };
}
