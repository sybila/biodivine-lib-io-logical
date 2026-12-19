//! Reading and writing the `.aeon` format: a text format for Boolean networks, in which each
//! line is a regulation between two variables or an update function of one variable, with
//! comments and `#!` annotations as part of the model.
//!
//! The grammar below is the one of the reference implementation of the format
//! (`biodivine-lib-param-bn`), which this crate replaces:
//!
//! ```text
//! File     = { Line };
//! Line     = Comment | Annotation | Regulation | UpdateFunction;
//! Comment  = "#" { any character except a line break };
//! Annotation = "#!" { PathSegment ":" } [ Value ];
//! Regulation = Name "-" Sign [ "?" ] Name;
//! Sign     = ">" | "|" | "?";
//! UpdateFunction = "$" Name ":" Expression;
//! Expression = Name | "!" Expression | "(" Expression ")"
//!            | Expression "&" Expression | Expression "|" Expression
//!            | Expression "^" Expression | Expression "=>" Expression
//!            | Expression "<=>" Expression
//!            | Name "(" [ Expression { "," Expression } ] ")";
//! Name     = NameChar { NameChar };
//! NameChar = any Unicode letter or number | "_" | "{" | "}";
//! ```
//!
//! Blank lines carry no information and are not part of the model. The constants of the format
//! are the names `true`, `false`, `0` and `1` — and the legacy `True` and `False`, which are
//! outside the documented grammar, accepted with the warning `constant-outside-grammar` because
//! older readers accepted them. The names `0`, `1`, `true`, `false`, `True`, `False` can never
//! name a variable (defect D12).
//!
//! Every binary operator of the grammar groups to the **right**, exactly as the reference
//! implementation builds its trees: `a & b & c` is `a & (b & c)`. The precedence, from loosest
//! to tightest, is `<=>`, `=>`, `|`, `&`, `^`, and `!` binds tightest of all, so `a & b ^ c`
//! is `a & (b ^ c)`. The associativity and the precedence are data of the expression dialect
//! of `biodivine-lib-io-core`, not of a private parser.
//!
//! # What this crate supports
//!
//! - regulations with their sign (`>`, `|`, `?`) and their observability mark (a trailing `?`);
//!   the format has no regulation thresholds;
//! - update functions with uninterpreted function parameters: a name that is not a variable of
//!   the model is a function name, and every use of it must take the same number of arguments
//!   (a bare use counts as zero); a name that is a variable cannot be called;
//! - comments (`#` lines) and annotations (`#!` lines), kept as part of the model in file
//!   order, with the annotation language of the format (path segments, plain or backtick
//!   escaped, and values, including escaped ones);
//! - the one definition of a name (defect D13): Unicode letters and numbers, `_`, `{` and `}` —
//!   everywhere: in regulations, in function targets and inside functions. Older readers
//!   accepted `{}` and non-ASCII names only inside functions; this crate reports the same rule
//!   everywhere, with the diagnostics `invalid-name` where the text is not a name.
//!
//! # What this crate does not support
//!
//! - multi-valued variables: the format this crate reads is the Boolean one. Nothing in the
//!   model assumes or forbids more than the file says, and no other part of the workspace may
//!   assume that an `.aeon` model is Boolean.
//! - temporal or probabilistic extensions: none are defined by the grammar above.
//!
//! Every problem is reported with its position, and a parse recovers at the next line, so one
//! file yields all of its diagnostics together. For every model `m`,
//! `parse(m.to_string()) == m`.
//!
//! # Example
//!
//! ```
//! use biodivine_lib_io_aeon::{AeonModel, Sign};
//!
//! let model = AeonModel::parse(
//!     "# the toggle\nv_a -> v_b\nv_b -| v_a\n$v_a: v_b\n$v_b: !v_a\n",
//! )
//! .expect("valid")
//! .into_value();
//!
//! let regulation = model.regulations().next().expect("one regulation");
//! assert_eq!(regulation.sign(), Sign::Positive);
//! assert_eq!(model.find_update_function(&"v_b".parse().unwrap()).unwrap().to_string(), "$v_b: !v_a");
//!
//! // Printing gives the file format back, and parsing it again gives the same model.
//! let again = AeonModel::parse(&model.to_string()).expect("still valid").into_value();
//! assert_eq!(again, model);
//! ```
//!
//! # Diagnostic codes
//!
//! - `invalid-regulation` — a line is not a well-formed regulation: a name, the arrow `-`, the
//!   sign, and the target are not in the right order or one is missing (error);
//! - `invalid-function` — a line that starts with `$` is not a well-formed update function
//!   (error);
//! - `invalid-name` — a text in a name position is not a name: it contains a character outside
//!   the name rule (letters, digits, `_`, `{`, `}`) (error);
//! - `constant-name` — a variable or a function is named by one of the constant spellings
//!   (`true`, `false`, `0`, `1`, `True`, `False`), which inside a function are the constants
//!   and never names (error; defect D12);
//! - `duplicate-regulation` — the same ordered pair is regulated twice (error);
//! - `duplicate-function` — a variable has two update functions (error);
//! - `variable-function-clash` — a name that is a variable is called as a function (error);
//! - `inconsistent-function-arity` — a function name is used with two different numbers of
//!   arguments (error);
//! - `constant-outside-grammar` — the legacy constants `True` or `False`, accepted for
//!   compatibility (warning).
//!
//! Expression problems carry the codes of the shared expression layer of
//! `biodivine-lib-io-core`: `unexpected-character`, `unexpected-end-of-input`,
//! `unexpected-token`, `expected-closing-parenthesis` and `nesting-too-deep`.

mod dialect;
mod model;
mod parser;
mod printer;

pub use crate::dialect::dialect;
pub use crate::model::{
    AeonModel, Annotation, ModelError, Regulation, Sign, UpdateFunction, VariableName,
};

// Re-export the shared diagnostics types so that a user of this crate does not need to depend
// on the core crate directly to handle a failed parse.
pub use biodivine_lib_io_core::{Diagnostic, ParseError, Parsed, Position, Severity, Span};
