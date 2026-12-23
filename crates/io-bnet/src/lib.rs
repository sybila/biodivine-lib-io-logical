//! Reading and writing Boolean networks in the `.bnet` format.
//!
//! A `.bnet` file has a header, and then one line for each variable with its update function:
//!
//! ```text
//! targets, factors
//! # A comment.
//! Gene1, !Gene2 | !Gene3
//! Gene2, Gene3 & Gene4
//! Gene3, Gene2 & !Gene1
//! Gene4, 1
//! ```
//!
//! The format was introduced by the R package [BoolNet](https://cran.r-project.org/package=BoolNet)
//! and is used by many other tools.
//!
//! # Example
//!
//! This example reads a model, looks at its content, and writes it again.
//!
//! ```
//! use biodivine_lib_io_bnet::BnetModel;
//!
//! let file = "targets, factors\nGene1, !Gene2 | (!Gene3)\nGene2, Gene1 & Gene3\nGene3, 1\n";
//! let model = BnetModel::parse(file).expect("valid").into_value();
//!
//! let names: Vec<&str> = model.variables().map(|name| name.as_str()).collect();
//! assert_eq!(names, ["Gene1", "Gene2", "Gene3"]);
//!
//! let written = model.to_string();
//! assert!(written.contains("Gene1, !Gene2 | !Gene3\n"));
//! ```
//!
//! # What to read next
//!
//! - [`BnetModel`] is the content of a file. It has methods to read, add, replace and remove rules
//!   and comments.
//! - [`Rule`] is one line with an update function, and [`VariableName`] is the name of a variable.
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
//! Network     = Header {Rule | Comment}
//! Header      = "targets" "," ("factors" | "functions") ["," "probabilities"]
//! Rule        = Name "," Expression ["," Probability]
//! Comment     = "#" Text
//! Expression  = Name | "0" | "1"
//!             | "!" Expression
//!             | "(" Expression ")"
//!             | Expression "&" Expression
//!             | Expression "|" Expression
//!             | ("all" | "any" | "maj") "(" Expression {"," Expression} ")"
//!             | ("sumgt" | "sumlt") "(" Expression {"," Expression} "," Integer ")"
//! ```
//!
//! The header can be in upper or lower case. Empty lines are ignored.
//!
//! - The functions `all`, `any` and `maj` hold when all, at least one, or most of the arguments
//!   hold. The functions `sumgt` and `sumlt` hold when the number of arguments that hold is greater
//!   or less than the last argument.
//! - In a *probabilistic network*, a variable can have several rules, each with a probability. This
//!   crate reads and writes such rules, but it does not check that the probabilities of a variable
//!   have the sum 1.
//! - The operator `=>` (implication) is not a part of the format, but some tools write it. It is
//!   accepted with a warning and written as it was read.
//! - BoolNet also has an *extended* format with temporal operators, such as `A[-1]` or `timeis(3)`.
//!   This crate does not support it, and reports such files with the code `temporal-syntax`.
//!
//! A model that is written and read again is equal to the original one. Only whitespace, redundant
//! parentheses, the letter case of the header and its position relative to comments are not kept.
//!
//! # Diagnostic codes
//!
//! The parser continues at the next line after a problem, so the result contains the problems of
//! the whole file. It uses these codes:
//!
//! | code | severity | meaning |
//! | --- | --- | --- |
//! | `missing-header` | error | the file does not start with a header |
//! | `invalid-header` | error | the header has unknown columns |
//! | `invalid-rule` | error | a rule does not have two or three columns |
//! | `invalid-name` | error | the first column is not a valid name |
//! | `invalid-probability` | error | the third column is not a number between 0 and 1 |
//! | `invalid-function` | error | a call of an unknown function, or with wrong arguments |
//! | `invalid-constant` | error | a number other than `0` and `1` |
//! | `temporal-syntax` | error | a part of the extended format |
//! | `operator-outside-grammar` | warning | the operator `=>` |
//!
//! Problems in the syntax of an expression have the codes that are listed in the documentation of
//! `biodivine-lib-io-core`.

mod dialect;
mod function;
mod model;
mod parser;
#[cfg(test)]
mod tests;

pub use crate::dialect::dialect;
pub use crate::model::{BnetModel, ModelError, Rule, VariableName};
pub use biodivine_lib_io_core::{
    Diagnostic, Dialect, Expression, ParseError, Parsed, Position, Severity, Span,
};
