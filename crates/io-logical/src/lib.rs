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
//! Every code this crate produces, in kebab-case:
//!
//! - `renamed` — a report entry of [`LogicalModel::rename_invalid_names`]: a name was rewritten;
//!   the entry names the variable and the new name.
//! - `dynamics-changed` — an entry of [`ConversionError`], produced by the format converters of
//!   this crate when a conversion would change the dynamics of the model and the options do not
//!   ask for it.
//!
//! # What this crate does not do
//!
//! Reading and writing file formats lives in the format modules of this crate and in the format
//! crates of the workspace; the semantic model here knows no file format. Validation of a model
//! — levels in range, names that no variable defines, conflicting terms — is a step of its own
//! and is not performed by the model's constructors, which only guard the invariants an edit
//! can break.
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
