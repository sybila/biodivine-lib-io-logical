//! Reading and writing Boolean networks in the `.aeon` format.
//!
//! An `.aeon` file describes a Boolean network that can be partially unknown. Each line is a
//! regulation between two variables, the update function of one variable, a comment, or an
//! annotation:
//!
//! ```text
//! # A comment.
//! #!layout:CtrA:10,20
//! CtrA -> CcrM
//! SciP -| CtrA
//! CtrA -?? CtrA
//! $CcrM: CtrA
//! $CtrA: !SciP & f(CtrA)
//! ```
//!
//! The format was introduced by the tool [AEON](https://biodivine.fi.muni.cz/aeon/). The library
//! [`biodivine-lib-param-bn`](https://crates.io/crates/biodivine-lib-param-bn) contains the
//! reference implementation.
//!
//! # Example
//!
//! This example reads a model, looks at its content, and writes it again.
//!
//! ```
//! use biodivine_lib_io_aeon::{AeonModel, Sign};
//!
//! let file = "a -> b\nb -|? a\n$b: (a)\n$a: f(b) | (!b)\n";
//! let model = AeonModel::parse(file).expect("valid").into_value();
//!
//! let names: Vec<&str> = model.variables().map(|name| name.as_str()).collect();
//! assert_eq!(names, ["a", "b"]);
//! let regulation = model.regulations().nth(1).expect("there are two regulations");
//! assert_eq!(regulation.sign(), Sign::Negative);
//! assert!(!regulation.is_observable());
//!
//! assert_eq!(model.to_string(), "a -> b\nb -|? a\n$b: a\n$a: f(b) | !b\n");
//! ```
//!
//! # What to read next
//!
//! - [`AeonModel`] is the content of a file. It has methods to read, add, replace and remove
//!   regulations, update functions, comments and annotations.
//! - [`Regulation`] (with its [`Sign`]), [`UpdateFunction`] and [`Annotation`] are the lines of a
//!   file, and [`VariableName`] is the name of a variable.
//! - [`dialect`] gives the rules for the expressions of the format. Use it to parse or print a
//!   single update function.
//! - [`ModelError`] says why a change of a model was rejected, and [`ParseError`] contains the
//!   problems of a file.
//!
//! The types for expressions and diagnostics come from the crate `biodivine-lib-io-core`, which is
//! shared by the libraries for all formats. This crate exports the ones that appear in its API.
//!
//! # The format
//!
//! ```text
//! Network     = {Regulation | Function | Annotation | Comment}
//! Regulation  = Name "-" Sign ["?"] Name
//! Sign        = ">" | "|" | "?"
//! Function    = "$" Name ":" Expression
//! Annotation  = "#!" {Key ":"} Value
//! Comment     = "#" Text
//! Expression  = Name | "0" | "1" | "false" | "true"
//!             | "!" Expression
//!             | "(" Expression ")"
//!             | Expression ("^" | "&" | "|" | "=>" | "<=>") Expression
//!             | Name "(" [Expression {"," Expression}] ")"
//! ```
//!
//! Each item is on its own line. Empty lines are ignored.
//!
//! - The *sign* of a regulation says that the source can only increase the target (`>`), can only
//!   decrease it (`|`), or that nothing is known (`?`). A second `?` means that the regulation does
//!   not have to be *observable*: the source may have no influence at all. There can be only one
//!   regulation with the same source and target.
//! - The *variables* are the names in regulations and before the `:` of update functions. A
//!   variable has at most one update function. Without one, its behavior is unknown.
//!   The reference implementation also requires a regulation for every variable that an update
//!   function uses, even for `$a: a`. This crate does not.
//! - Every other name in an update function is an *uninterpreted function*: an unknown Boolean
//!   function of its arguments. It must have the same number of arguments everywhere in the file.
//!   The parentheses can be left out when there are no arguments. A variable cannot be called.
//! - The operator `!` binds tightest, then `^` (exclusive or), `&`, `|`, `=>` (implication) and
//!   `<=>` (equivalence). The operators `^`, `=>` and `<=>` group to the right: `a => b => c` is
//!   `a => (b => c)`.
//! - A *name* consists of letters and numbers of any alphabet, `_`, `{` and `}`. The reference
//!   implementation accepts the characters outside of `a-z`, `A-Z`, `0-9` and `_` only for
//!   uninterpreted functions, so avoid them in the names of variables if it must read the file.
//! - The constants cannot be names. The reference implementation accepts a variable `1`, but `1` in
//!   an update function is still the constant. This crate reports such files with the code
//!   `constant-name`. The constants `True` and `False` are not a part of the format, but they are
//!   accepted with a warning and written as they were read.
//! - The keys of an *annotation* are words of `a-z`, `A-Z`, `0-9` and `_`, or any text in
//!   backticks. The rest of the line is the value. A value that contains a colon, or starts or ends
//!   with whitespace, is written between `` #` `` and `` `# ``.
//!
//! The format has no multi-valued variables.
//!
//! A model that is written and read again is equal to the original one. Only whitespace, redundant
//! parentheses and unnecessary escapes in annotations are not kept.
//!
//! # Diagnostic codes
//!
//! The parser continues at the next line after a problem, so the result contains the problems of
//! the whole file. When two lines contradict each other, the problem is reported for the later one.
//! The parser uses these codes:
//!
//! | code | severity | meaning |
//! | --- | --- | --- |
//! | `invalid-regulation` | error | a line is not a regulation or any other known item |
//! | `invalid-function` | error | a line that starts with `$` has no `:` |
//! | `invalid-name` | error | the name of a variable is missing or has invalid characters |
//! | `constant-name` | error | a variable or a called function has the name of a constant |
//! | `duplicate-regulation` | error | a second regulation with the same source and target |
//! | `duplicate-function` | error | a second update function of the same variable |
//! | `variable-function-clash` | error | a variable is called as a function |
//! | `inconsistent-function-arity` | error | a function is used with different numbers of arguments |
//! | `constant-outside-grammar` | warning | the constant `True` or `False` |
//!
//! Problems in the syntax of an expression have the codes that are listed in the documentation of
//! `biodivine-lib-io-core`.

mod annotation;
mod dialect;
mod error;
mod function;
mod model;
mod parser;
mod regulation;
mod symbols;
#[cfg(test)]
mod tests;
mod variable_name;

pub use crate::annotation::Annotation;
pub use crate::dialect::dialect;
pub use crate::error::ModelError;
pub use crate::model::{AeonModel, UpdateFunction};
pub use crate::regulation::{Regulation, Sign};
pub use crate::variable_name::VariableName;
pub use biodivine_lib_io_core::{
    Diagnostic, Dialect, Expression, ParseError, Parsed, Position, Severity, Span,
};
