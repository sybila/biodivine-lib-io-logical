//! The common intermediate model of the Biodivine model I/O libraries: one semantic model that
//! every supported file format converts through, so that *n* formats need *n* converters to and
//! from it rather than *n²* converters between each other.
//!
//! # What the model is
//!
//! A [`LogicalModel`] is an ordered list of [`Variable`]s and an ordered list of
//! [`Regulation`]s between them. It is multi-valued and never assumes Boolean models: every
//! variable has levels `0..=max_level`, and its [`UpdateFunction`] is either unknown — an input
//! when nothing regulates it, partially specified otherwise — or an ordered list of [`Term`]s
//! and a default level, where the first term whose [`Condition`] holds wins. A condition is a
//! Boolean expression over comparisons of variable levels, the two constants, and calls of
//! uninterpreted functions, which only some formats have.
//!
//! ```
//! use biodivine_lib_io_logical::{
//!     ComparisonOperator, Condition, Level, LogicalModel, Regulation, Sign, Term,
//!     UpdateFunction, Variable, VariableName,
//! };
//!
//! // A two-variable model: `a` is an input, `b` follows it.
//! let a = VariableName::new("a").unwrap();
//! let b = VariableName::new("b").unwrap();
//! let mut model = LogicalModel::new();
//! model.add_variable(Variable::new(a.clone())).unwrap();
//! let mut b_variable = Variable::new(b.clone());
//! b_variable.set_max_level(Level::new(1)).unwrap();
//! model.add_variable(b_variable).unwrap();
//! model
//!     .add_regulation(
//!         Regulation::new(a.clone(), b.clone()).with_sign(Sign::Positive),
//!     )
//!     .unwrap();
//! model
//!     .set_update_function(
//!         &b,
//!         UpdateFunction::Specified {
//!             terms: vec![Term::new(
//!                 Level::new(1),
//!                 Condition::comparison(a.clone(), ComparisonOperator::GreaterOrEqual, Level::new(1)),
//!             )],
//!             default_level: Level::new(0),
//!         },
//!     )
//!     .unwrap();
//! assert!(model.is_input(&a));
//! ```
//!
//! # Conversions
//!
//! A conversion produces a [`Conversion<T>`]: the converted value and a [`ConversionReport`]
//! of everything that was dropped or rewritten, each entry carrying a stable kebab-case code,
//! the affected variable and a message. A conversion that would change the *dynamics* of the
//! model is a [`ConversionError`] instead — unless [`ConversionOptions`] asks for it with
//! [`Dynamics::Allow`]. The options grow through `with_*` methods; the default refuses to
//! rewrite names and refuses to change dynamics.
//!
//! Names that a target format cannot express are rewritten injectively by
//! [`LogicalModel::rename_invalid_names`]: every invalid name gets a valid name that collides
//! with nothing, and the whole old-to-new mapping comes back as data and as report entries.
//!
//! # Deterministic order
//!
//! Variables and regulations keep the order of their source. No iteration order anywhere in
//! this crate depends on a hash map, so converting the same model twice gives the same result.
//!
//! # Report and error codes
//!
//! Every code the converters of this crate produce, in kebab-case. A code marked *(error)* makes
//! the conversion fail with a [`ConversionError`]; one marked *(entry)* is a [`ReportEntry`] of a
//! conversion that succeeded. The per-format modules list the same codes in their own
//! documentation.
//!
//! Shared by the three Boolean formats:
//!
//! - `multi-level-variable` *(error)* — a variable, term, default or comparison level above `1`,
//!   which a Boolean format cannot express. The multi-valued-to-Boolean encoding that will lift
//!   this is a separate piece of work; until it lands the conversion is refused.
//! - `comparison-not-boolean` *(error)* — an operator or comparison the common condition cannot
//!   hold without changing the meaning.
//! - `update-function-missing` *(error)* — a variable the model leaves without an update function
//!   while something regulates it; `.bnet` and BooleanNet need one rule per variable.
//! - `call-not-expressible` *(error)* — a call of an uninterpreted function, which the target has
//!   no place for.
//! - `operator-expanded` *(entry)* — an operator or defined function with no direct counterpart
//!   (`^`, `=>`, `<=>`, `all`, `any`) expanded into the Boolean structure it means.
//! - `invalid-name` *(error)* — a name the target cannot express, refused because renaming is off.
//! - `renamed` *(entry)* — a name rewritten injectively by
//!   [`LogicalModel::rename_invalid_names`].
//! - `comments-dropped` *(entry)* — a comment, which the common model does not hold.
//! - `initial-level-dropped`, `position-dropped`, `display-name-dropped`,
//!   `variable-annotations-dropped` *(entry)* — variable metadata the target cannot write.
//!
//! `.aeon` only:
//!
//! - `sign-not-expressible` *(entry)* — a dual sign, which `.aeon` cannot write.
//! - `threshold-dropped` *(entry)* — a regulation threshold, which `.aeon` has no place for.
//! - `essentiality-not-expressible` *(entry)* — an unknown essentiality; `.aeon` marks a
//!   regulation observable or not, with no third value.
//! - `input-as-identity` *(entry)* — an input nothing else mentions, written with the identity
//!   function because `.aeon` has no other place for it.
//!
//! `.bnet` only:
//!
//! - `probabilistic-model` *(error)* — a rule carries a probability, which the common model
//!   cannot hold.
//! - `repeated-target` *(error)* — a target has more than one rule.
//! - `function-not-expressible` *(error)* — `maj`, `sumgt` or `sumlt`, which count.
//! - `regulation-not-expressible` *(entry)* — a regulation, which `.bnet` has no syntax for.
//!
//! BooleanNet only:
//!
//! - `undefined-constant` *(error)* — `Random` inside a function, which has no Boolean value.
//! - `initial-value-random-dropped` *(entry)* — a `Random` initial value, which has no level.
//! - `rank-dropped` *(entry)* — a rule's rank label, which the common model does not hold.
//! - `regulation-not-expressible` *(entry)* — a regulation, which BooleanNet has no syntax for.
//!
//! # What a Boolean conversion does with what it cannot express
//!
//! A Boolean format holds the levels `0` and `1` and nothing else, so the converters are explicit
//! about every feature of the common model that does not fit. A level above `1` — on a variable,
//! a term, a default or a comparison — is the error `multi-level-variable`: writing it would
//! change which level a state selects, and nothing may do that silently. An initial level becomes
//! an initial-value statement where the format has one (BooleanNet) and is otherwise the report
//! entry `initial-level-dropped`. A regulation threshold, a dual sign, an unknown essentiality,
//! comments, positions, display names and per-variable annotations have no counterpart in these
//! formats and are report entries, named above. A regulation as a whole has no syntax in `.bnet`
//! or BooleanNet and is the report entry `regulation-not-expressible`. An input is written as the
//! identity function in `.bnet` and BooleanNet (their own way of saying a level never changes) and
//! in `.aeon` only when nothing else mentions it, which is reported.
//!
//! # What this crate does not do
//!
//! Reading and writing file formats lives in the format modules of this crate and in the format
//! crates of the workspace; the semantic model here knows no file format. Validation of a model
//! — levels in range, names that no variable defines, conflicting terms — is a step of its own
//! and is not performed by the model's constructors, which only guard an invariant an edit can
//! break. The multi-valued-to-Boolean encoding is not here yet; a multi-level model is refused
//! with `multi-level-variable` until it is.
#![deny(missing_docs)]

mod annotations;
mod condition;
mod conversion;
mod error;
mod format;
mod logical_model;
mod name;
mod regulation;
mod renaming;
mod update;
mod variable;

// The expression walk is used only by the format converters, so it exists only when at least one
// of them does.
#[cfg(any(feature = "aeon", feature = "bnet", feature = "booleannet"))]
mod expression_walk;

pub use crate::annotations::{Annotation, Annotations};
pub use crate::condition::{ComparisonOperator, Condition};

// One public module per Boolean text format, each with exactly the pair `to_logical` and
// `from_logical` (the section-5.1 shape). They exist only when the format feature is on.
#[cfg(feature = "aeon")]
pub mod aeon;
#[cfg(feature = "bnet")]
pub mod bnet;
#[cfg(feature = "booleannet")]
pub mod booleannet;

pub use crate::conversion::{
    Conversion, ConversionOptions, ConversionReport, Dynamics, Renaming, ReportEntry,
};
pub use crate::error::{ConversionError, LevelContext, ModelError, RenamingError};
pub use crate::format::ModelFormat;
pub use crate::logical_model::LogicalModel;
pub use crate::name::{Level, Position, VariableName};
pub use crate::regulation::{Essentiality, Regulation, Sign};
pub use crate::renaming::{NameChange, NameRewriting};
pub use crate::update::{Term, UpdateFunction};
pub use crate::variable::Variable;
