//! Shared building blocks for the Biodivine model I/O libraries: diagnostics, source spans,
//! the input preparation that every text parser starts from, and the parsed-value wrapper.
//!
//! This crate is format-agnostic: it knows nothing about any particular model file format, and
//! contains no rule of any one format. Its expression layer defines a small set of diagnostic
//! codes (listed below); the format crates (`biodivine-lib-io-aeon`, `biodivine-lib-io-bnet`
//! and their siblings) build their parsers on the types here and define the kebab-case codes of
//! their own diagnostics, listing them in their own documentation.
//!
//! # The pieces
//!
//! - [`TextInput`] prepares an input for parsing: it removes a leading byte-order mark and
//!   resolves byte offsets to 1-based line and character columns exactly, for all three
//!   line-ending styles (LF, CRLF, CR) and for multi-byte characters. It also splits the text
//!   into lines.
//! - [`Span`] marks a range of bytes in the prepared text; [`Position`] is a 1-based line and
//!   a 1-based column, where the column counts characters, not bytes.
//! - [`Diagnostic`] is one problem: a stable kebab-case code, a [`Severity`], the span and
//!   position of the problem, and a message saying what is wrong and what was expected.
//! - [`ParseError`] is the failure of a parse and holds **all** diagnostics found, never just
//!   the first; it can never be empty. [`Parsed`] is the success type and carries the
//!   warnings of a parse that succeeded with complaints.
//! - [`Annotation`] is a line such as `#!layout:a:10,20`, which stores additional data in the text
//!   formats whose comments start with `#`.
//!
//! # Expressions
//!
//! Every model format of this workspace contains Boolean or multi-valued expressions, and the
//! formats disagree about how they are written: the same text `a & b ^ c` groups differently in
//! different formats, and some formats have function calls while others do not. This crate
//! therefore has **one** tokenizer, **one** parser and **one** printer for expressions, all
//! driven by a [`Dialect`]: a description, in pure data, of the operators (symbol, precedence,
//! associativity, number of operands), the identifiers, the constants, the numeric literals and
//! the function calls of one format. A format crate defines its dialect with [`Dialect::builder`];
//! nothing about any particular format is hard-coded here, and a new format needs no change to
//! this library.
//!
//! - [`parse_expression`] parses one expression and returns an [`Expression`] tree.
//!   [`parse_expression_at`] does the same for an expression inside a file.
//! - [`Dialect::print_expression`] prints a tree back, with the parentheses that make it
//!   parse again to the same tree.
//! - [`tokenize`] splits text into [`Token`]s and reports every character that starts no token.
//!
//! The conditional operator `c ? a : b` is the only one with three operands. A dialect has it after
//! [`DialectBuilder::with_conditional`]. When a format has several ways to write one operator, such
//! as `&` and `AND`, the others are aliases of the first one, see [`Operator::with_alias`].
//!
//! ```
//! use biodivine_lib_io_core::{Associativity, Dialect, Operator, parse_expression};
//!
//! // `!` binds tightest, then `^`, then `&`, then `|`.
//! let dialect = Dialect::builder()
//!     .with_operator(Operator::nary("|", 1))
//!     .with_operator(Operator::nary("&", 2))
//!     .with_operator(Operator::binary("^", 3, Associativity::Right))
//!     .with_operator(Operator::prefix("!", 4))
//!     .build()
//!     .expect("the operators are valid");
//!
//! let tree = parse_expression(&dialect, "!a & b ^ c").expect("valid").into_value();
//! // `!` applies to `a` alone (it binds tighter than `&`), and `^` binds tighter than `&`, so
//! // no parentheses are needed anywhere:
//! assert_eq!(dialect.print_expression(&tree), "!a & b ^ c");
//! ```
//!
//! ## Long and deep expressions
//!
//! The operators for "and" and "or" ([`Operator::nary`]) take any number of operands: `a & b & c`
//! is one [`Expression::Nary`] with three operands, and so is `a & (b & c)`. All other operators
//! take one operand or two. Real models have chains of "and" and "or" with thousands of operands,
//! but nothing else in them is deep. The depth of an expression is therefore limited to
//! [`Expression::MAX_DEPTH`], and functions that work with expressions can be recursive.
//!
//! # How a parser uses these
//!
//! A parser recovers at the next line or element instead of stopping at the first problem, and
//! returns all diagnostics together:
//!
//! ```
//! use biodivine_lib_io_core::{Diagnostic, Parsed, ParseError, Severity, TextInput};
//!
//! // A toy parser: every non-empty line must be of the form `name = value`.
//! fn parse_rules(input_text: &str) -> Result<Parsed<Vec<String>>, ParseError> {
//!     let input = TextInput::new(input_text);
//!     let mut names = Vec::new();
//!     let mut problems = Vec::new();
//!     for line in input.lines().map(|line| line.trim(input.text())) {
//!         match line.text(input.text()).expect("a line is a part of the text") {
//!             "" => {}
//!             text => match text.split_once('=') {
//!                 Some((name, _)) => names.push(name.to_owned()),
//!                 None => problems.push(Diagnostic::at(
//!                     &input,
//!                     "missing-equals",
//!                     Severity::Error,
//!                     line,
//!                     "expected `=` between the name and the value",
//!                 )),
//!             },
//!         }
//!     }
//!     Parsed::from_diagnostics(names, problems)
//! }
//!
//! # parse_rules("a = 1\nb = 2\n").unwrap();
//! let error = parse_rules("a = 1\nbroken\nalso broken\n").unwrap_err();
//! assert_eq!(error.diagnostics().len(), 2);
//! assert_eq!(error.diagnostics()[1].position().to_string(), "3:1");
//! ```
//!
//! # Diagnostic codes
//!
//! The expression layer of this crate defines these codes; every diagnostic it produces carries
//! one of them:
//!
//! - `unexpected-character` — a character starts no token: it is not whitespace, an
//!   identifier, a number, an operator symbol or punctuation of the dialect.
//! - `invalid-quoted-identifier` — a quoted identifier is empty, or its closing quote is missing.
//! - `unexpected-end-of-input` — the input ended where an operand or more input was required.
//! - `unexpected-token` — a token appeared where the grammar does not allow it.
//! - `expected-closing-parenthesis` — a `(` was never closed; every open one is reported.
//! - `expression-too-deep` — more than [`Expression::MAX_DEPTH`] operators and calls contain
//!   each other.
//! - `non-associative-operator` — a non-associative operator followed another operator at the
//!   same precedence, which would be ambiguous.
//! - `unknown-function` — a call used a name that the dialect does not declare.
//! - `function-arity-mismatch` — a call of a declared function used the wrong number of
//!   arguments.
//!
//! Each format crate defines its own codes for its own problems and lists them in its crate
//! documentation, as the workspace guidelines require.

mod annotation;
mod diagnostic;
mod dialect;
mod expression;
mod input;
mod parse_error;
mod parsed;
mod parser;
mod printer;
mod span;
mod tokenizer;

pub use crate::annotation::{Annotation, InvalidAnnotation};
pub use crate::diagnostic::{Diagnostic, Severity};
pub use crate::dialect::{
    Associativity, CallSpec, CharClass, Dialect, DialectBuilder, DialectError, FunctionSpec,
    IdentifierSpec, NumberSpec, Operator, OperatorKind,
};
pub use crate::expression::Expression;
pub use crate::input::{LineEndings, TextInput};
pub use crate::parse_error::ParseError;
pub use crate::parsed::Parsed;
pub use crate::parser::{parse_expression, parse_expression_at};
pub use crate::span::{Position, Span};
pub use crate::tokenizer::{Token, TokenKind, tokenize};
