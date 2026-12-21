//! Reading and writing the BooleanNet format: a text format for Boolean networks, in which
//! every line updates one variable to a Boolean expression of the others, and may also fix the
//! order in which the updates run (a *rank*) and the value a variable starts with.
//!
//! The format is the one of the Python package *BooleanNet*; its reference implementation
//! (`tokenizer.py` and `ruleparser.py`) defines the syntax:
//!
//! ```text
//! File        = {Statement Newline};
//! Statement   = [Rank] Update | Initial | Comment;
//! Rank        = Integer ":";                  (* `5:` orders the updates; bigger runs first *)
//! Update      = Name "*" "=" Expression;      (* `x* = f` updates `x` to the value of `f` *)
//! Initial     = Name { "=" Name } "=" ("True" | "False" | "Random");
//! Comment     = "#" rest-of-line;
//! Expression  = Name | "True" | "False" | "Random"
//!             | "not" Expression
//!             | "(" Expression ")"
//!             | Expression "and" Expression
//!             | Expression "or" Expression;
//! Name        = [a-zA-Z_+-] [a-zA-Z0-9_+-]*;  (* not a reserved word *)
//! ```
//!
//! `and` binds tighter than `or`, and `not` tighter than both. A name may contain `+` and `-`,
//! as in `Ca2+c` or `IL-2`; the words `and`, `or`, `not`, `True`, `False` and `Random` are
//! reserved and can never be names.
//!
//! The update marker `*` distinguishes an update rule from an initial value: `x = x` initialises
//! `x` to itself, while `x* = x` is the rule that leaves `x` unchanged — the way an input is
//! written in this format. The two are different statements, and this crate keeps them
//! different.
//!
//! # What this crate supports
//!
//! - update rules with a rank and without, initial-value statements (including chained ones,
//!   `a = b = True`, which initialise every name they chain, and the literal `Random`), and
//!   comments, all kept in the order of the file and written back;
//! - names with `+`, `-`, `_` and digits, kept exactly as written (no escaping);
//! - the whole expression grammar above, with the precedence of the reference implementation;
//! - a bare numeric literal in an expression (`x* = 1`): it is outside the grammar of the
//!   format, which has numbers only inside the simulation triplet below, but older readers
//!   accepted it, so it parses with the warning `number-outside-grammar` and is kept as a
//!   constant.
//!
//! # What this crate does not support
//!
//! - the **PLDE triplet** `(concentration, decay, threshold)` — the only place the reference
//!   grammar has numbers: it is a simulation parameter, not part of the Boolean model, and no
//!   other reader of the format accepts it either. It is reported with the error
//!   `plde-triplet`;
//! - a line that is not a statement (a stray expression, two names in a row, `B* A`): reported
//!   with `invalid-statement`, never skipped silently;
//! - the temporal syntax of the extended format and anything else the lexer does not know: a
//!   character that starts no token is `unexpected-character`.
//!
//! Ranks and initial values are part of the model and are written back; what they mean for a
//! simulation is the business of the simulator, and what they mean for a conversion is the
//! business of the converter.
//!
//! Every problem is reported with its position, and a parse recovers at the next line after a
//! bad one, so one file yields all of its diagnostics together.
//!
//! # Comparing the lexer with the reference implementation
//!
//! `crates/io-booleannet/test-inputs/tokenizer_reference.py` reproduces the token rules of
//! `reference/booleannet/booleannet/tokenizer.py` without importing it (the reference needs the
//! `ply` package, which is not installed). The unit test
//! `lexer::reference_comparison::the_lexer_agrees_with_the_reference_tokenizer_on_the_edge_cases`
//! runs the
//! script on every fixture of `test-inputs/edge_cases/` and compares the token streams; the
//! test `..._on_the_corpus` does the same for every `model.booleannet.txt` of the corpus when
//! the environment variable `BIODIVINE_CORPUS` points at the corpus directory. See
//! `test-inputs/README.md` for how to run it by hand.
//!
//! # Example
//!
//! ```
//! use biodivine_lib_io_booleannet::{BooleannetModel, InitialValue};
//!
//! let model = BooleannetModel::parse(
//!     "# a two-gene network\n\
//!      A = B = True\n\
//!      1: A* = not B\n\
//!      2: B* = A and B\n",
//! )
//! .expect("valid")
//! .into_value();
//!
//! // Variables are the targets, in the order the file defines.
//! let names: Vec<_> = model.variables().map(|v| v.to_string()).collect();
//! assert_eq!(names, ["A", "B"]);
//!
//! // Ranks and initial values are part of the model.
//! assert_eq!(model.rules().next().expect("one rule").rank(), Some(1));
//! assert_eq!(
//!     model.find_initial_value(&"B".parse().unwrap()),
//!     Some(InitialValue::True)
//! );
//!
//! // Printing gives the file format back, and parsing it again gives the same model.
//! let again = BooleannetModel::parse(&model.to_string())
//!     .expect("still valid")
//!     .into_value();
//! assert_eq!(again, model);
//! ```
//!
//! # Diagnostic codes
//!
//! - `unexpected-character` — a character that starts no token (error);
//! - `invalid-label` — a rank label too large for a 64-bit integer (error);
//! - `invalid-statement` — a line that is not an update rule, an initial-value statement or a
//!   comment: a bare name, `B* A`, a reserved word as a name, a rank on an initial statement
//!   (error);
//! - `invalid-initial-value` — an initial-value statement that does not end in `True`, `False`
//!   or `Random`, as `a = b` does not (error);
//! - `unexpected-token` — a token in the wrong place of an expression, such as a second
//!   expression in a row (error);
//! - `unexpected-end-of-input` — an expression that ends before it is complete (error);
//! - `expected-closing-parenthesis` — an opening `(` without its `)` (error);
//! - `plde-triplet` — the simulation triplet `(concentration, decay, threshold)`, which this
//!   crate does not support (error);
//! - `nesting-too-deep` — more than one million nested parentheses and applications of `not`
//!   (error);
//! - `number-outside-grammar` — a bare numeric literal in an expression, kept as a constant
//!   (warning).
//!
//! The lexer, parser, printer and model are private; only the items below are public.

mod dialect;
mod lexer;
mod model;
mod parser;
mod printer;

pub use crate::dialect::dialect;
pub use crate::model::{BooleannetModel, InitialValue, ModelError, Rule, VariableName};

// Re-export the shared diagnostics types so that a user of this crate does not need to depend
// on the core crate directly to handle a failed parse.
pub use biodivine_lib_io_core::{Diagnostic, ParseError, Parsed, Position, Severity, Span};
