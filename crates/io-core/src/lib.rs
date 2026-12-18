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
//!   line-ending styles (LF, CRLF, CR) and for multi-byte characters.
//! - [`Span`] marks a range of bytes in the prepared text; [`Position`] is a 1-based line and
//!   a 1-based column, where the column counts characters, not bytes.
//! - [`Diagnostic`] is one problem: a stable kebab-case code, a [`Severity`], the span and
//!   position of the problem, and a message saying what is wrong and what was expected.
//! - [`ParseError`] is the failure of a parse and holds **all** diagnostics found, never just
//!   the first; it can never be empty. [`Parsed`] is the success type and carries the
//!   warnings of a parse that succeeded with complaints.
//!
//! # Expressions
//!
//! Every model format of this workspace contains Boolean or multi-valued expressions, and the
//! formats disagree about how they are written: the same text `a & b ^ c` groups differently in
//! different formats, and some formats have function calls while others do not. This crate
//! therefore has **one** tokenizer, **one** parser and **one** printer for expressions, all
//! driven by a [`Dialect`]: a description, in pure data, of the operators (symbol, precedence,
//! associativity, arity), the identifiers, the numeric literals, the function calls and the
//! nesting limit of one format. A format crate defines its dialect with [`Dialect::builder`];
//! nothing about any particular format is hard-coded here, and a new format needs no change to
//! this library.
//!
//! - [`parse_expression`] parses one expression and returns an [`Expression`] tree.
//! - [`Dialect::print_expression`] prints a tree back, with the smallest number of parentheses
//!   that makes it parse again to the same tree.
//! - [`tokenize`] splits text into [`Token`]s and reports every character that starts no token.
//!
//! A format whose grammar has a conditional operator — `c ? a : b`, as MaBoSS does — parses it
//! with its own parser and builds the [`Expression::Conditional`] node by hand; a [`Dialect`]
//! describes binary and prefix operators only, so [`parse_expression`] never produces one, and
//! the printer parenthesises a conditional wherever the grammar of any format needs it.
//!
//! ```
//! use biodivine_lib_io_core::{Associativity, Dialect, Operator, parse_expression};
//!
//! // A dialect with `!` binding tightest, then `^`, then `&`, then `|`; all binary operators
//! // group to the right.
//! let dialect = Dialect::builder()
//!     .with_operator(Operator::binary("|", 1, Associativity::Right))
//!     .with_operator(Operator::binary("&", 2, Associativity::Right))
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
//! ## Nesting, and why deep expressions are safe
//!
//! The dialect limits how deep an expression may *nest*: the number of grouping constructs —
//! open parentheses, call argument lists and prefix-operator applications — open at the same
//! time. Exceeding the limit (1,000 by default) is the `nesting-too-deep` diagnostic. A chain
//! of binary operators is **not** nesting: `a & a & ...` a hundred thousand times nests at
//! depth one, and parses to a tree a hundred thousand levels deep. Such a deep tree is
//! therefore an ordinary input, and no part of the pipeline may rely on the call stack for it:
//! the parser, [`Drop`], [`Clone`], [`PartialEq`], [`Hash`], [`std::fmt::Debug`] and the
//! printer of [`Expression`] are all iterative. See the documentation of [`Expression`].
//!
//! # How a parser uses these
//!
//! A parser recovers at the next line or element instead of stopping at the first problem, and
//! returns all diagnostics together:
//!
//! ```
//! use biodivine_lib_io_core::{Diagnostic, Parsed, ParseError, Severity, Span, TextInput};
//!
//! // A toy parser: every non-empty line must be of the form `name = value`.
//! fn parse_rules(input_text: &str) -> Result<Parsed<Vec<String>>, ParseError> {
//!     let input = TextInput::new(input_text);
//!     let mut names = Vec::new();
//!     let mut errors = Vec::new();
//!     let mut offset = 0;
//!     for line in input.text().split('\n') {
//!         let trimmed = line.trim_end_matches(['\n', '\r', ' ']);
//!         if !trimmed.is_empty() {
//!             match trimmed.split_once('=') {
//!                 Some((name, _)) => names.push(name.to_owned()),
//!                 None => {
//!                     let span = Span::new(offset, offset + trimmed.len());
//!                     errors.push(Diagnostic::new(
//!                         "missing-equals",
//!                         Severity::Error,
//!                         span,
//!                         input.position(span.start()),
//!                         "expected `=` between the name and the value",
//!                     ));
//!                 }
//!             }
//!         }
//!         offset += line.len() + 1; // plus the `\n` that `split` removed
//!     }
//!     match ParseError::new(errors) {
//!         Some(error) => Err(error),
//!         None => Ok(Parsed::new(names, Vec::new())),
//!     }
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
//! - `unexpected-end-of-input` — the input ended where an operand or more input was required.
//! - `unexpected-token` — a token appeared where the grammar does not allow it.
//! - `expected-closing-parenthesis` — a `(` was never closed; every open one is reported.
//! - `nesting-too-deep` — more grouping constructs are open at the same time than the
//!   dialect's nesting limit allows.
//! - `non-associative-operator` — a non-associative operator followed another operator at the
//!   same precedence, which would be ambiguous.
//! - `unknown-function` — a call used a name that the dialect does not declare.
//! - `function-arity-mismatch` — a call of a declared function used the wrong number of
//!   arguments.
//!
//! Each format crate defines its own codes for its own problems and lists them in its crate
//! documentation, as the workspace guidelines require.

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

pub use crate::diagnostic::{Diagnostic, Severity};
pub use crate::dialect::{
    Associativity, CallSpec, CharClass, Dialect, DialectBuilder, DialectError, FunctionSpec,
    IdentifierSpec, NumberSpec, Operator, OperatorKind,
};
pub use crate::expression::Expression;
pub use crate::input::{LineEndings, TextInput};
pub use crate::parse_error::ParseError;
pub use crate::parsed::Parsed;
pub use crate::parser::parse_expression;
pub use crate::span::{Position, Span};
pub use crate::tokenizer::{Token, TokenKind, tokenize};
