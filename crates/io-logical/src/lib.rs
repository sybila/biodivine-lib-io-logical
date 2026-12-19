//! The common intermediate model of the Biodivine model I/O libraries: one semantic model that
//! every supported file format converts through, so that *n* formats need *n* converters to and
//! from it rather than *n²* converters between each other.
//!
//! # What the model is
//!
//! A [`LogicalModel`] is an ordered list of [`Variable`]s and an ordered list of
//! [`Regulation`]s between them, with the [`Annotations`] of the model as a whole: its
//! qualifier–resource pairs, notes, creators, contributors and dates. It is multi-valued and
//! never assumes Boolean models: every variable has levels `0..=max_level`, and its
//! [`UpdateFunction`] is either unknown — an input when nothing regulates it, partially
//! specified otherwise — or an ordered list of [`Term`]s and a default level, where the first
//! term whose [`Condition`] holds wins. A condition is a Boolean expression over comparisons of
//! variable levels, the two constants, and calls of uninterpreted functions, which only some
//! formats have. Every variable carries its own [`Annotations`].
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
//! # The formats at a glance
//!
//! The eight formats this crate converts between, and what each of them holds. "—" marks
//! something the format cannot express; the conversion that meets it reports or refuses it, as
//! the module of the format documents.
//!
//! | | `.aeon` | `.bnet` | BooleanNet | TabularQual | GINsim | MaBoSS | SBML-qual | BMA |
//! |---|---|---|---|---|---|---|---|---|
//! | multi-valued variables | — | — | — | yes (`MaxLevel`) | yes (`maxvalue`) | — | yes (`maxLevel`) | yes (ranges) |
//! | update function | one expression per variable | one expression per target | one rule per variable, with a rank | rows per target, by level, read in descending order | expression rules and/or parameter entries, merged level by level | the rates define the dynamics; `logic` is an alternative | transitions with a level and a rule, in document order | indicator formulas, one per variable |
//! | overlapping terms | n/a | n/a | n/a | made disjoint on export | n/a | n/a | made disjoint on export | n/a |
//! | initial states | — | — | yes (`True`/`False`/`Random`) | yes (`InitialLevel`) | yes (`initialState`) | yes (`.cfg` `istate`, groups) | yes (`initialLevel`) | — |
//! | regulations | yes (sign, observable mark) | — | — | yes (Interactions sheet) | yes (edges, per-level effects) | — | yes (transition inputs, sign) | yes (relationships) |
//! | annotations | `#!` path/value lines | — | — | Model sheet, species and interaction qualifiers | links and comments | RDF qualifiers, creators, dates | — | metadata (free key/value) |
//! | layout | — | — | — | — | yes (both representations) | — | — | yes (positions) |
//! | rates | — | — | — | — | — | yes | — | — |
//! | comments | `#` lines | `#` lines | `#` lines | unknown content, kept | — | `//`, `/* */`, `#` | — | — |
//! | constants | `true`, `false`, `0`, `1` | `0`, `1` | outside the grammar (warning) | constant levels | — | — | constant species | any formula, e.g. `1` |
//! | inputs | no function | identity `x, x` | `x* = x` | species with no rows | `input` flag | node with no attributes | species with a `thresholdLevel` | identity formula |
//!
//! The Boolean formats (`.aeon`, `.bnet`, BooleanNet, MaBoSS) hold Boolean models only: a
//! multi-valued model reaches them through the multi-valued-to-Boolean encoding under
//! [`Dynamics::Allow`], which moves the model one level at a time (see
//! [`LogicalModel::boolean_encoding`]). MaBoSS is the exception among the four: it never
//! applies the encoding, and a multi-valued model is the error `multi-level-variable` under
//! every option.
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
//! Input handling: [`ConversionOptions::with_input_handling`] chooses between the identity
//! encoding of an input and leaving its update function out. MaBoSS writes an input as a node
//! declaration with no attributes under [`InputHandling::Omit`], and GINsim writes its `input`
//! flag under both handlings (the flag is the format's own encoding); the other formats need one
//! function per variable and keep the identity under both, which the module documentation of
//! each says.
//!
//! Shared by the three Boolean formats:
//!
//! - `multi-level-variable` *(error)* — a variable, term, default or comparison level above `1`,
//!   which a Boolean format cannot express. A multi-valued model is refused with this error
//!   unless the options allow a change of dynamics, which applies the multi-valued-to-Boolean
//!   encoding described below.
//! - `boolean-encoding` *(entry)* — a multi-valued variable replaced by one Boolean variable per
//!   level under [`Dynamics::Allow`]; the encoding moves one level at a time.
//! - `regulation-dropped` *(entry)* — a regulation dropped because the Boolean encoding replaced
//!   its endpoints with Boolean bits.
//! - `comparison-not-boolean` *(error)* — an operator or comparison the common condition cannot
//!   hold without changing the meaning.
//! - `update-function-missing` *(error)* — a variable the model leaves without an update function
//!   while something regulates it; `.bnet` and BooleanNet need one rule per variable.
//! - `call-not-expressible` *(error)* — a call of an uninterpreted function, which the target has
//!   no place for.
//! - `operator-expanded` *(entry)* — an operator or defined function with no direct counterpart
//!   (`^`, `=>`, `<=>`, `all`, `any`) expanded into the Boolean structure it means.
//! - `invalid-name` *(error)* — a name the target cannot express, refused because renaming is off.
//! - `conditional-expression` *(error)* — an update function that holds a conditional expression;
//!   no grammar of the three Boolean formats has a conditional operator, so a parsed model never
//!   holds one, and a hand-built tree is refused rather than dropped silently.
//! - `renamed` *(entry)* — a name rewritten injectively by
//!   [`LogicalModel::rename_invalid_names`].
//! - `comments-dropped` *(entry)* — a comment, which the common model does not hold.
//! - `initial-level-dropped`, `position-dropped`, `display-name-dropped`,
//!   `variable-annotations-dropped`, `model-annotations-dropped` *(entry)* — variable and model
//!   metadata the target cannot write.
//!
//! `.aeon` only:
//!
//! - `sign-not-expressible` *(entry)* — a dual sign, which `.aeon` cannot write.
//! - `threshold-dropped` *(entry)* — a regulation threshold, which `.aeon` has no place for.
//! - `essentiality-not-expressible` *(entry)* — an unknown essentiality; `.aeon` marks a
//!   regulation observable or not, with no third value.
//! - `input-as-identity` *(entry)* — an input nothing else mentions, written with the identity
//!   function because `.aeon` has no other place for it.
//! - `duplicate-regulation` *(error)* — the model holds two regulations with the same source and
//!   target; a `.aeon` file writes one regulation line per ordered pair, so the conversion
//!   refuses rather than drops one. A GINsim round trip over a model with several edges between
//!   the same nodes produces such a model.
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
//! SBML-qual only:
//!
//! - `no-model` *(error)* — a document without a `<model>` element.
//! - `missing-species-id`, `duplicate-species`, `unknown-species` *(error)* — the species a
//!   transition needs are not declared, or are declared twice.
//! - `consumption-effect`, `production-effect` *(error)* — an input or output effect that changes
//!   levels outside the term structure.
//! - `invalid-formula` *(error)* — a formula outside the subset the common condition holds.
//! - `input-threshold-missing` *(error)* — a `<ci>` names an input or output with no
//!   `thresholdLevel` or `outputLevel` to represent.
//! - `invalid-attribute` *(error)* — an attribute value the format cannot parse.
//! - `document-error`, `invalid-text`, `unknown-variable` *(error)* — the written document is
//!   refused, a note cannot appear in XML, or a condition names no variable of the model.
//! - `conflicting-terms` *(entry)* — two terms that can hold together with different levels; the
//!   same code as the validation report.
//! - `constant-species` *(entry)* — a species marked `constant`, whose level never changes.
//! - `compartment-dropped`, `core-content-ignored` *(entry)* — content the common model has no
//!   place for.
//! - `multiple-transitions`, `outputless-transition` *(entry)* — a transition that assigns no
//!   level of its own.
//! - `operator-expanded` *(entry)* — `neq`, `implies` or `xor` expanded into the Boolean
//!   structure they mean.
//! - `threshold-dropped`, `essentiality-dropped`, `regulation-dropped`,
//!   `update-function-dropped` *(entry)* — regulation and update metadata the written document
//!   cannot carry.
//! - `annotation-ignored` *(entry)* — the annotations of an element are not RDF; their content
//!   is not read and is left in the document.
//! - `annotation-namespace-normalized` *(entry)* — the annotations of a variable sit in the
//!   `bqmodel` namespace; the common model holds the name of the qualifier, and a written
//!   document carries them as biological (`bqbiol`) qualifiers.
//!
//! TabularQual only:
//!
//! - `unknown-species`, `invalid-rule`, `function-not-expressible`, `duplicate-variable`,
//!   `invalid-name`, `unknown-variable`, `level-out-of-range` *(error)* — a rule, an interaction
//!   or a target names a species the sheet does not declare; a rule tree outside the shapes of
//!   the format; a call of an uninterpreted function, which the format has no syntax for; two
//!   species resolving to one identifier; a species without an id and a name; a condition or
//!   regulation the written sheets could not resolve; an `InitialLevel` or a rule level above the
//!   `MaxLevel` of its species, which the common model does not hold.
//! - `terms-not-ordered`, `default-level-not-expressible` *(error)* — the terms of an update
//!   function are not ordered by descending level, which the format restores when it reads the
//!   rows back; an update function whose default level is not `0`, which the format does not
//!   have. Both are refused unless the dynamics options allow the rewrite, which sorts the rows
//!   (`terms-reordered`) or appends a term at the default level with the constant condition `TRUE`
//!   (`default-level-expressed-as-term`), in both cases reported.
//! - `constant-species`, `compartment-dropped`, `species-type-dropped`, `comments-dropped`,
//!   `unknown-content-dropped`, `transition-id-dropped`, `model-identity-dropped`,
//!   `model-version-dropped`, `multiple-transitions` *(entry)* — content the common model has no
//!   place for, and a species targeted under more than one name whose first rule group wins. The
//!   annotations and notes of a rule are not dropped: they join the annotations of the variable
//!   the rule targets.
//! - `operator-expanded` *(entry)* — `^` or `!=` expanded into the Boolean structure they mean.
//! - `terms-made-disjoint` *(entry)* — the conditions of a variable's terms were conjoined with
//!   the negations of the earlier terms they can hold with; the level every state selects is
//!   unchanged.
//! - `constant-function-expressed-as-false-row` *(entry)* — an update function whose terms cannot
//!   hold selects its default level `0` in every state; a species with no row would be read back
//!   as an input, so one row whose rule never holds is written.
//! - `update-function-dropped`, `threshold-dropped`, `essentiality-dropped` *(entry)* — regulation
//!   and update metadata the format has no column for.
//! - `unknown-model-qualifier`, `annotation-field-ambiguous`, `invalid-sign` *(entry)* — a
//!   model-level annotation whose qualifier has no field of the Model sheet; `isDerivedFrom`
//!   annotations that the two `Origin_*` fields cannot keep apart; an interaction whose `Sign` is
//!   outside the controlled vocabulary.
//!
//! GINsim only:
//!
//! - `duplicate-variable`, `level-out-of-range`, `unknown-variable`, `invalid-name`,
//!   `name-not-expressible`, `renaming-failed`, `terms-not-ordered`,
//!   `default-level-not-expressible`, `missing-update-rule`,
//!   `initial-states-not-representable`, `initial-inputs-not-representable`,
//!   `malformed-initial-assignment`, `initial-level-out-of-range` *(error)* — a problem of the
//!   reading or of the written model that changes which level a state selects, or that the
//!   common model cannot hold; `to_logical` and `from_logical` refuse them.
//! - `both-encoding-merged`, `input-rule-dropped`, `initial-state-name-dropped`,
//!   `edge-range-dropped`, `edge-effects-dropped`, `edge-annotation-dropped`,
//!   `edge-layout-dropped`, `node-layout-dropped`, `node-style-dropped`, `edge-style-dropped`,
//!   `graph-identity-dropped`, `document-type-dropped`, `variable-attribute-dropped`,
//!   `annotation-attribute-dropped`, `ignored-content`, `non-model-archive-entry`,
//!   `regulation-threshold-dropped`, `essentiality-dropped`, `constant-condition`,
//!   `terms-reordered`, `default-level-expressed-as-term`,
//!   `constant-function-expressed-as-contradiction`, `renamed`,
//!   `annotation-unexpressible`, `unknown-model-qualifier`, `model-annotation-unexpressible`
//!   *(entry)* — content the common model has no place for, and the rewrites the dynamics
//!   options may ask for; the GINsim module documentation explains each.
//!
//! MaBoSS only:
//!
//! - `missing-parameter`, `unknown-alias`, `alias-cycle`, `unknown-node`, `unknown-function`,
//!   `rate-not-decidable`, `alias-expansion-too-large`, `duplicate-node`,
//!   `unresolvable-parameter`, `rate-call-not-expressible`,
//!   `function-state-space-too-large`, `function-evaluation-too-large`,
//!   `expression-evaluation-failed` *(error)* — the rates of a node do not derive a Boolean
//!   function under the parameter values of the configuration, or the derived function is
//!   outside what the written rates can hold; `to_logical` refuses them, each naming its node.
//!   The codes come from `DerivationError::code` of the `biodivine-lib-io-maboss` crate.
//! - `rates-dropped`, `logic-disagrees`, `logic-comparison-undecided`,
//!   `element-not-expressible`, `config-content-dropped`, `operator-expanded` *(entry)* — the
//!   rates the common model holds as a function and not as rates, a `logic` attribute that
//!   disagrees with them, declarations and run settings the conversion does not carry.
//! - `multi-level-variable`, `invalid-name`, `unknown-variable`, `update-function-missing`,
//!   `call-not-expressible` *(error; `from_logical`)*, and the shared codes `renamed`,
//!   `regulation-not-expressible`, `initial-level-dropped`, `position-dropped`,
//!   `display-name-dropped`, `variable-annotations-dropped`,
//!   `model-annotations-dropped` *(entry)* — as in the other converters.
//!
//! BMA only:
//!
//! - `invalid-range`, `duplicate-variable-id`, `invalid-formula`, `unknown-variable`,
//!   `function-table-too-large`, `table-evaluation-failed`, `too-many-variables`,
//!   `update-function-missing`, `call-not-expressible`, `level-out-of-range` *(error)* — a model
//!   whose function table cannot be read within the limits of
//!   `BmaImportOptions`, or a condition the written BMA functions cannot hold.
//! - `formula-too-deep`, `formula-not-expressible`, `too-many-variables` *(error; `from_logical`)*
//!   — a written formula the format's parser refuses.
//! - `renamed`, `range-shifted`, `one-level-per-step`, `constant-variable`,
//!   `default-update-function`, `invalid-sign`, `input-as-identity`, `threshold-dropped`,
//!   `essentiality-dropped`, `regulation-not-expressible`, `initial-level-dropped`,
//!   `position-dropped`, `display-name-dropped`, `variable-annotations-dropped`,
//!   `model-annotations-dropped`, `layout-dropped`, `model-metadata-dropped`,
//!   `model-name-dropped` *(entry)* — the shifts and the content the common model has no place
//!   for; the BMA module documentation explains each.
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
//! # The multi-valued-to-Boolean encoding
//!
//! A Boolean format holds the levels `0` and `1` and nothing else.
//! [`LogicalModel::boolean_encoding`] turns a multi-valued model into a Boolean one: variable
//! `x` with maximum level `m` becomes the Boolean variables `x_b1` to `x_bm`, a state's value
//! of `x` is its highest active bit, `x >= k` becomes `x_bk | ... | x_bm`, and bit `k` updates
//! to `(t_k & x_b(k-1)) | x_b(k+1)` — with `t_k` the condition under which the update function
//! of `x` selects a level of at least `k`, computed over the terms masked by the negation of
//! every earlier term. The encoding **moves one level at a time**: from a valid state it walks
//! the variable toward the selected level one step per step, and the valid states are the unary
//! ones (all bits below the highest active bit set): `(0,1,0)` reads as "2-like" and updates to
//! `(1,1,0)`, not to another level. The three Boolean converters apply it when the options allow
//! a change of dynamics, and report it per encoded variable.
//!
//! # Validation and term disjointness
//!
//! [`LogicalModel::validate`] reports the problems a model can have that its constructors do not
//! refuse, each with a stable kebab-case code and the variable it is about:
//!
//! - `level-out-of-range` — an initial level, a term level, a default level or a regulation
//!   threshold above the variable's maximum level. The model's setters already prevent these;
//!   the report is total for every model value.
//! - `unknown-variable` — a condition or a regulation refers to a name that no variable defines.
//! - `conflicting-terms` — two terms of one update function can hold in the same state while
//!   selecting different levels. The first matching term wins, so the choice is deterministic,
//!   but the overlap is nearly always a mistake.
//! - `unreachable-term` — a term never selects its level: an earlier term always wins first, or
//!   its condition never holds.
//! - `not-decidable` — an analysis was skipped because a condition contains a call of an
//!   uninterpreted function, whose meaning the model does not know. The analysis is reported as
//!   not decided, never performed on an assumed meaning of the call.
//! - `state-space-too-large` — an analysis was skipped because the states it ranges over are more
//!   than [`AnalysisOptions::state_space_limit`] allows.
//!
//! Whether two terms can hold together, or whether one is always shadowed by an earlier one, is
//! decided by enumerating the states over which the conditions range — the valuations of exactly
//! the variables they mention — so the answer is exact whenever that many states is within the
//! limit.
//!
//! [`LogicalModel::disjoint_update_functions`] rewrites every specified update function so that
//! its term conditions are pairwise disjoint, **preserving the selected level in every state**:
//! each condition after the first is conjoined with the negation of every earlier condition that
//! can hold together with it, and a negation is left out only where the model proves the two
//! conditions never hold together. This is what a target format whose rules must not overlap
//! needs; the SBML-qual specification, for instance, requires that states where several terms
//! hold give them equal levels.
//!
//! # What this crate does not do
//!
//! Reading and writing file formats lives in the format modules of this crate and in the format
//! crates of the workspace; the semantic model here knows no file format. Validation and
//! disjointness are steps of their own, called when they are needed; the model's constructors
//! only guard an invariant an edit can break.
#![deny(missing_docs)]

mod analysis;
mod annotations;
mod condition;
mod conversion;
mod disjoint;
mod encoding;
mod error;
mod format;
mod logical_model;
mod name;
mod regulation;
mod renaming;
mod update;
mod validation;
mod variable;

// The expression walk is used only by the format converters, so it exists only when at least one
// of them does.
#[cfg(any(
    feature = "aeon",
    feature = "bnet",
    feature = "booleannet",
    feature = "maboss"
))]
mod expression_walk;

// The RDF annotation mapping is used by the SBML and the TabularQual converters.
#[cfg(any(feature = "sbml", feature = "tabular-qual"))]
mod rdf;

pub use crate::annotations::{Annotation, Annotations, Person};
pub use crate::condition::{ComparisonOperator, Condition};

// One public module per file format, each with the pair `to_logical` and `from_logical` (the
// section-5.1 shape); the BMA module adds `to_logical_with`, whose options raise the limit on the
// function-table evaluation. They exist only when the format feature is on.
#[cfg(feature = "aeon")]
pub mod aeon;
#[cfg(feature = "bma")]
pub mod bma;
#[cfg(feature = "bnet")]
pub mod bnet;
#[cfg(feature = "booleannet")]
pub mod booleannet;
#[cfg(feature = "ginsim")]
pub mod ginsim;
#[cfg(feature = "maboss")]
pub mod maboss;
#[cfg(feature = "sbml")]
pub mod sbml;
#[cfg(feature = "tabular-qual")]
pub mod tabular_qual;

pub use crate::conversion::{
    Conversion, ConversionOptions, ConversionReport, Dynamics, InputHandling, Renaming, ReportEntry,
};
pub use crate::error::{ConversionError, LevelContext, ModelError, RenamingError};
pub use crate::format::ModelFormat;
pub use crate::logical_model::LogicalModel;
pub use crate::name::{Level, Position, VariableName};
pub use crate::regulation::{Essentiality, Regulation, Sign};
pub use crate::renaming::{NameChange, NameRewriting};
pub use crate::update::{Term, UpdateFunction};
pub use crate::validation::{AnalysisOptions, ValidationIssue, ValidationReport};
pub use crate::variable::Variable;
