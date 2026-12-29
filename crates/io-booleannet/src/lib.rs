//! Reading and writing Boolean networks in the text format of BooleanNet.
//!
//! A file has one statement on each line: an *update rule* (with `*=`) or an *initial value*:
//!
//! ```text
//! # A comment.
//! A = B = True
//! Ca2+c = Random
//! 1: A* = not B
//! 1: B* = A and (B or Ca2+c)
//! 2: Ca2+c* = Ca2+c
//! ```
//!
//! The format was introduced by the Python package
//! [BooleanNet](https://github.com/ialbert/booleannet), and other tools read and write it as well.
//!
//! # Example
//!
//! This example reads a model, looks at its content, and writes it again.
//!
//! ```
//! use biodivine_lib_io_booleannet::{BooleannetModel, InitialValue};
//!
//! let file = "A = B = True\n1: A* = not B\n2: B* = (A) and B\n";
//! let model = BooleannetModel::parse(file).expect("valid").into_value();
//!
//! let names: Vec<&str> = model.variables().map(|name| name.as_str()).collect();
//! assert_eq!(names, ["A", "B"]);
//! let ranks: Vec<_> = model.rules().map(|rule| rule.rank()).collect();
//! assert_eq!(ranks, [Some(1), Some(2)]);
//! assert!(model.initial_values().all(|(_, value)| value == InitialValue::True));
//!
//! assert_eq!(model.to_string(), "A = B = True\n1: A* = not B\n2: B* = A and B\n");
//! ```
//!
//! # What to read next
//!
//! - [`BooleannetModel`] is the content of a file. It has methods to read, add, replace and remove
//!   rules, initial values and comments.
//! - [`Rule`] is one update rule, [`InitialValue`] is the initial value of a variable, and
//!   [`VariableName`] is the name of a variable.
//! - [`dialect`] gives the rules for the expressions of the format. Use it to parse or print a
//!   single update function. Its documentation also says how constants are represented.
//! - [`ModelError`] says why a change of a model was rejected, and [`ParseError`] contains the
//!   problems of a file.
//!
//! The types for expressions and diagnostics come from the crate `biodivine-lib-io-core`, which is
//! shared by the libraries for all formats. This crate exports the ones that appear in its API.
//!
//! # The format
//!
//! ```text
//! Line        = [Rule | Initial] ["#" Text]
//! Rule        = [Rank ":"] Name "*" "=" Expression
//! Initial     = Name {"=" Name} "=" Constant
//! Expression  = Name | Constant
//!             | "not" Expression
//!             | "(" Expression ")"
//!             | Expression "and" Expression
//!             | Expression "or" Expression
//! Constant    = "True" | "False" | "Random"
//! Rank        = a sequence of digits
//! Name        = a letter, "_", "+" or "-", and then also digits
//! ```
//!
//! The words `and`, `or`, `not`, `True`, `False` and `Random` are reserved, so they cannot be
//! names. Names are case-sensitive. A name is as long as possible: `a-b`, `-1` and `not-a` are single
//! names.
//!
//! - The *rank* has a meaning only in some simulations. With ranked asynchronous updates, the rules
//!   with a lower rank are applied first. With time synchronous updates, it is the time between
//!   two updates of the variable. A rule without a rank is the same as a rule with rank 1.
//! - A variable without regulators that keeps its value (an *input*) is written as `x* = x`.
//! - The constant `Random` is a new random value each time the expression is evaluated.
//! - A variable can have several rules and initial values. BooleanNet applies all of the rules,
//!   and the last initial value replaces the earlier ones.
//! - In the piecewise differential (PLDE) mode of BooleanNet, a value can also be a triplet of
//!   numbers `(concentration, decay, threshold)`. This crate does not support it, and reports it
//!   with the code `plde-triplet`. In the other modes, a triplet is true when `concentration` is
//!   larger than `threshold / decay`.
//!
//! # Differences from BooleanNet
//!
//! Several tools read and write variants of the format, so this crate accepts more than BooleanNet.
//! Each of the first two cases has a warning, because BooleanNet cannot read such a file:
//!
//! - Operators can be written as `!` or `~`, `&` or `&&`, and `|` or `||`. The letter case of operators
//!   and constants is not important, so `AND` and `true` are the same as `and` and `True`. The model
//!   contains the standard form, which is also the one that is written.
//! - A number in an update function is accepted, because some tools use `0` and `1` as constants. It is
//!   written as it was read. This crate does not check that it is `0` or `1`.
//! - The names of two variables can differ only in the letter case.
//!
//! In BooleanNet, an initial value can also be an expression (`A = not B`), and an assignment can be
//! nested in another one (`A* = B* = C`). These forms are errors, because models do not use them in
//! practice.
//!
//! A model that is written and read again is equal to the original one. Only whitespace, redundant
//! parentheses and the leading zeros of a rank are not kept, and a comment after a statement is
//! moved to its own line before it.
//!
//! # Diagnostic codes
//!
//! The parser continues at the next line after a problem, so the result contains the problems of
//! the whole file. It uses these codes:
//!
//! | code | severity | meaning |
//! | --- | --- | --- |
//! | `invalid-statement` | error | the line is not a rule or an initial value, or an initial value has a rank |
//! | `invalid-rank` | error | the rank is larger than [`u64::MAX`] |
//! | `invalid-name` | error | the text before a `=` is not a valid name |
//! | `invalid-initial-value` | error | the initial value is not `True`, `False` or `Random` |
//! | `plde-triplet` | error | a comma, which is only a part of a triplet of numbers |
//! | `number-outside-grammar` | warning | a number in an update function |
//! | `alternative-spelling` | warning | an operator or a constant that is not in the standard form, such as `&` or `true` |
//!
//! Problems in the syntax of an expression have the codes that are listed in the documentation of
//! `biodivine-lib-io-core`.

mod dialect;
mod model;
mod parser;
#[cfg(test)]
mod tests;

pub use crate::dialect::dialect;
pub use crate::model::{BooleannetModel, InitialValue, ModelError, Rule, VariableName};
pub use biodivine_lib_io_core::{
    Diagnostic, Dialect, Expression, ParseError, Parsed, Position, Severity, Span,
};
