//! Reading and writing the `.bnet` format: a text format for Boolean networks, in which the
//! first line is a header and every following line gives one target of the network, a Boolean
//! function of the other variables, and — in a probabilistic network — the probability of that
//! rule.
//!
//! The grammar is the one of the R package BoolNet, documented in its `loadNetwork` manual
//! page:
//!
//! ```text
//! Network           = Header Newline {Rule Newline | Comment Newline};
//! Header            = "targets" Separator "factors";
//! Rule              = GeneName Separator BooleanExpression [Separator Probability];
//! Comment           = "#" String;
//! BooleanExpression = GeneName
//!                     | "!" BooleanExpression
//!                     | "(" BooleanExpression ")"
//!                     | BooleanExpression " & " BooleanExpression
//!                     | BooleanExpression " | " BooleanExpression
//!                     | "all(" BooleanExpression {"," BooleanExpression} ")"
//!                     | "any(" BooleanExpression {"," BooleanExpression} ")"
//!                     | "maj(" BooleanExpression {"," BooleanExpression} ")"
//!                     | "sumgt(" BooleanExpression {"," BooleanExpression} "," Integer ")"
//!                     | "sumlt(" BooleanExpression {"," BooleanExpression} "," Integer ")";
//! Separator         = ",";
//! ```
//!
//! The documentation of the format also records the header spelling `targets, functions`, and a
//! probabilistic network may declare a third column `probabilities`; this crate accepts all of
//! these, in any letter case and with any spacing around the commas, and keeps the spelling it
//! read so that it writes it back.
//!
//! # What this crate supports
//!
//! - the whole grammar above, including the functions `all`, `any`, `maj`, `sumgt` and `sumlt`,
//!   and the constants `0` and `1`;
//! - probabilistic networks: several rules for one target, each with an optional probability in
//!   `[0, 1]`. The model keeps every rule and its probability. Converting a probabilistic model
//!   to a format without probabilities is refused by the converter, not by this crate;
//! - comments (`#` lines), kept as part of the model and written back;
//! - the header spellings `targets, factors`, `targets, functions`, and either with a third
//!   column `probabilities`, in any case and spacing;
//! - `=>` as an abbreviation of implication: it is outside the grammar, so it is accepted with
//!   the warning `operator-outside-grammar` and written back as it was read.
//!
//! # What this crate does not support
//!
//! - **temporal syntax** — time delays (`A[-1]`), temporal iterators (`all[i=1..2](...)`) and
//!   the temporal operators `timeis`, `timegt`, `timelt`, `timeStep` and `time`: these belong to
//!   the extended symbolic format of BoolNet, not to the truth-table format. They are recognized
//!   and rejected with the code `temporal-syntax`;
//! - constants other than `0` and 1, and function calls other than the five above (diagnostics
//!   `invalid-constant` and `invalid-function`);
//! - probabilities outside `[0, 1]` or that are not numbers (`invalid-probability`). Whether the
//!   probabilities of one target sum up to 1 is a property of the model, not of the syntax, and
//!   is left to the converter.
//!
//! Every problem is reported with its position, and a parse recovers at the next line, so one
//! file yields all of its diagnostics together.
//!
//! # Example
//!
//! ```
//! use biodivine_lib_io_bnet::BnetModel;
//!
//! let model = BnetModel::parse(
//!     "targets, factors\nGene1, !Gene2 | !Gene3\nGene2, Gene3 & Gene4\nGene3, Gene2 & !Gene1\nGene4, 1\n",
//! )
//! .expect("valid")
//! .into_value();
//!
//! // The order of the file is the order of the model.
//! let names: Vec<_> = model.variables().map(|v| v.to_string()).collect();
//! assert_eq!(names, ["Gene1", "Gene2", "Gene3", "Gene4"]);
//!
//! // Printing gives the file format back, and parsing it again gives the same model.
//! let again = BnetModel::parse(&model.to_string()).expect("still valid").into_value();
//! assert_eq!(again, model);
//! ```
//!
//! # Diagnostic codes
//!
//! - `missing-header` — the file has no `targets, factors` header (error);
//! - `invalid-header` — the first line looks like a header but is not an accepted spelling
//!   (error);
//! - `temporal-syntax` — a temporal construct of the extended format (error);
//! - `invalid-rule` — a line is not a well-formed rule: no `,`, an empty target or function, or
//!   more than three columns (error);
//! - `invalid-probability` — a probability is not a number in `[0, 1]` (error);
//! - `invalid-function` — a call of a name other than `all`, `any`, `maj`, `sumgt`, `sumlt`, or
//!   a `sumgt`/`sumlt` without an integer threshold (error);
//! - `invalid-constant` — a numeric literal other than `0` or `1` (error);
//! - `operator-outside-grammar` — `=>`, accepted for compatibility (warning).
//!
//! Expression problems carry the codes of the shared expression layer of
//! `biodivine-lib-io-core`: `unexpected-character`, `unexpected-end-of-input`,
//! `unexpected-token`, `expected-closing-parenthesis`, `nesting-too-deep` and
//! `non-associative-operator`.

mod dialect;
mod model;
mod parser;
mod printer;

pub use crate::dialect::dialect;
pub use crate::model::{BnetModel, ModelError, Rule, VariableName};

// Re-export the shared diagnostics types so that a user of this crate does not need to depend
// on the core crate directly to handle a failed parse.
pub use biodivine_lib_io_core::{Diagnostic, ParseError, Parsed, Position, Severity, Span};
