//! Reading and writing the models of [MaBoSS](https://github.com/sysbio-curie/MaBoSS), a simulator
//! of Boolean networks where each change of a node has a rate.
//!
//! A model has a `.bnd` file with the network:
//!
//! ```text
//! // The node A becomes active when B is not.
//! node A {
//!   logic = NOT B;
//!   rate_up = @logic ? $fast : 0;
//!   rate_down = @logic ? 0 : 1;
//! }
//! B : A;
//! ```
//!
//! It also has one or more `.cfg` files with the parameters and the settings of the simulation:
//!
//! ```text
//! $fast = 10;
//! max_time = 100;
//! A.istate = 1;
//! ```
//!
//! # Example
//!
//! This example reads both files, and computes the Boolean function of each node from the rates.
//!
//! ```
//! use biodivine_lib_io_maboss::{BndModel, LogicComparison, RunConfigModel, dialect};
//!
//! let network = "node A { logic = NOT B; rate_up = @logic ? $fast : 0; rate_down = $slow; }\nB : A;";
//! let network = BndModel::parse(network).expect("valid").into_value();
//! let config = RunConfigModel::parse("$fast = 10; $slow = 0;").expect("valid").into_value();
//!
//! let parameters = config.parameter_values().expect("all values are known");
//! let nodes = network.derive_functions(&parameters).expect("all names are known");
//! assert_eq!(
//!     dialect().print_expression(nodes[0].function()),
//!     "!A & (!B ? 10 : 0) > 0 | A & !(0 > 0)"
//! );
//! // The rate `$slow` is 0, so `A` never becomes inactive. This is not what `logic` says.
//! assert_eq!(nodes[0].logic_comparison(), LogicComparison::Disagrees);
//! assert_eq!(nodes[1].logic_comparison(), LogicComparison::Agrees);
//! ```
//!
//! # What to read next
//!
//! - [`BndModel`] is the content of a `.bnd` file. It consists of nodes ([`NodeDecl`]), which have
//!   attributes ([`Attribute`]).
//! - [`RunConfigModel`] is the content of a `.cfg` file. The variants of [`RunConfigElement`] are
//!   the declarations that it can have.
//! - [`MaBoSSModel`] reads and writes all files of a model together.
//! - [`BndModel::derive_functions`] computes the Boolean functions of the nodes, and
//!   [`RunConfigModel::parameter_values`] the values of the parameters. The result is a list of
//!   [`DerivedNode`], or a [`DerivationError`]. It has an
//!   [`AttributeProblem`] when an attribute of a node is not valid.
//! - [`evaluate`] computes the value of one expression.
//! - [`dialect`] and [`config_dialect`] give the rules for the expressions of the two files. Use
//!   them to parse or print a single expression.
//! - [`ModelError`] says why a part of a model was rejected, and [`ParseError`] contains the problems
//!   of a file.
//!
//! The types for expressions and diagnostics come from the crate `biodivine-lib-io-core`, which is
//! shared by the libraries for all formats. This crate exports the ones that appear in its API.
//!
//! # The format
//!
//! ```text
//! Network     = {"node" Name "{" {Attribute} "}" | Name (":" | ",") Expression [";"]}
//! Attribute   = Name "=" (Expression | String) ";"
//!
//! Config      = {Declaration ";"}
//! Declaration = "$" Name "=" Expression
//!             | Name "=" Expression
//!             | Name "." Name "=" Expression
//!             | Name "." Name "=" Number ":" Expression {"," Number ":" Expression}
//!             | "[" Name {"," Name} "]" "." "istate" "=" Term {"," Term}
//! Term        = Expression "[" Expression {"," Expression} "]"
//! ```
//!
//! An expression has these operators, from the one that binds loosest to the one that binds
//! tightest. Note that "exclusive or" binds looser than "or".
//!
//! | operator | other ways to write it | in a `.cfg` file |
//! | --- | --- | --- |
//! | `c ? a : b` | | yes |
//! | `^` | `XOR` | only `^` |
//! | `\|` | `\|\|`, `OR` | no |
//! | `&` | `&&`, `AND` | no |
//! | `==`, `!=` | | no |
//! | `<`, `<=`, `>`, `>=` | | only `<` and `>` |
//! | `+`, `-` | | yes |
//! | `*`, `/` | | yes |
//! | `!`, `-`, `+` before an operand | `NOT` | only `!`, `-` and `+` |
//!
//! - The operands are numbers, parameters `$name`, and calls such as `log(x)`. In a `.bnd` file, they
//!   are also names of nodes, and references `@name` to another attribute of the same node. In a
//!   `.cfg` file, they are also `TRUE` and `FALSE`.
//! - Word operators, `node`, `TRUE` and `FALSE` can be in upper or lower case. In a `.bnd` file, the
//!   word operators, `node` and `single_expression` cannot be names.
//! - The short form `A : B;` has the same meaning as `node A { logic = B; }`. With a comma instead of
//!   the colon, it is similar to the format `.bnet`, and its header `targets, factors` is ignored.
//! - Comments are `// text` and `/* text */`. In a `.bnd` file, a line that starts with `#` is also a
//!   comment.
//! - An annotation is a comment with a text that starts with `#!`, such as `//#!name:Toggle`. In a
//!   `.bnd` file, the line `#!name:Toggle` is the same comment. This crate does not interpret
//!   annotations.
//! - A string can have the escape sequences of the language C.
//!
//! MaBoSS also has models with a population of cells. This crate does not support them, and reports
//! such files with the code `population-model`.
//!
//! A model that is written and read again is equal to the original one. Some details of a file are
//! not kept: whitespace, redundant parentheses, the way to write an operator or a comment, and the
//! short form of a node. A comment inside of a declaration moves after it.
//!
//! # Diagnostic codes
//!
//! The parser continues with the next declaration after a problem, so the result contains the
//! problems of the whole file. All of them are errors. It uses these codes:
//!
//! | code | meaning |
//! | --- | --- |
//! | `unexpected-token` | something else was expected here; the message says what |
//! | `unexpected-end-of-input` | the file or an expression ends too early |
//! | `unterminated-string` | a string has no closing quote |
//! | `unterminated-comment` | a comment has no closing `*/` |
//! | `population-model` | a part of a model with a population of cells |
//! | `missing-bnd-part` | [`MaBoSSModel::read_parts`] got no `.bnd` file |
//! | `multiple-bnd-parts` | [`MaBoSSModel::read_parts`] got several `.bnd` files |
//! | `unexpected-part` | a file with another extension, or two `.cfg` files with the same name |
//!
//! Problems in the syntax of an expression can also have the other codes that are listed in the
//! documentation of `biodivine-lib-io-core`.

mod comment;
mod config;
mod derive;
mod dialect;
mod error;
mod evaluate;
mod file_kind;
mod model;
mod network;
mod reader;
#[cfg(test)]
mod tests;

pub use crate::comment::Comment;
pub use crate::config::{
    IStateGroup, IStateTerm, NodeAttribute, NodeSchedule, ParameterAssignment, RunConfigElement,
    RunConfigModel, RunSetting, ScheduleEntry,
};
pub use crate::derive::{
    AttributeProblem, DerivationError, DerivedNode, DynamicsSource, LogicComparison,
};
pub use crate::dialect::{config_dialect, dialect};
pub use crate::error::ModelError;
pub use crate::evaluate::{EvaluationError, evaluate};
pub use crate::model::MaBoSSModel;
pub use crate::network::{Attribute, AttributeValue, BndModel, Element, NodeDecl, NodeItem};
pub use biodivine_lib_io_core::{
    Diagnostic, Dialect, Expression, ParseError, Parsed, Position, Severity, Span,
};
