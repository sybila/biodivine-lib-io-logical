//! Conversion between the BMA format and the common [`LogicalModel`].
//!
//! A BMA model is a function table: every variable has an integer range and a formula —
//! arithmetic over `var(id)` references, the aggregations `min`, `max` and `avg`, the functions
//! `ceil`, `floor`, `abs` and the four arithmetic operations — that yields the variable's next
//! level. The crate that reads and writes the format is [`biodivine_lib_io_bma`]; this module
//! converts between its model and the common one.
//!
//! # What the conversion does
//!
//! [`to_logical`] reads a model into the common model by evaluating every formula. The reading
//! of a formula is exact, and it takes one of two routes.
//!
//! The first route reads a formula for a Boolean variable (range `0..=1`) node by node, when the
//! formula is built from variable references, constants, `min`, `max` and subtraction of a
//! subformula from `1` — the shape BMA's own tools write. Every subformula is mapped to the pair
//! of conditions `[subformula >= 1/2]` and `[subformula <= 1/2]` of its *normalized* value (the
//! value the formula sees, with every regulator level mapped into the target's range), and the
//! mapping is exact: `min` conjoins the first conditions and disjoins the second, `max` does the
//! opposite, `1 - e` swaps the two, and a variable reference becomes a comparison of its level
//! with the middle of its range. The condition of the term at level `1` is the first condition
//! of the whole formula, because a Boolean output is `1` exactly when its rounded value is at
//! least `1/2`. No state is enumerated on this route, however large the model is.
//!
//! The second route evaluates the formula in every combination of the values of the variables it
//! mentions — the BMA library's own evaluation, with its range normalization and its rounding —
//! and reads the resulting table as the terms of the update function: one term per level, its
//! condition the disjunction of the row conditions that select that level, the terms disjoint,
//! and the first matching term (the highest selected level) wins. This route is bounded: the
//! number of rows is the product of the ranges of the mentioned variables, and a table with more
//! rows than [`BmaImportOptions::table_size_limit`] allows is the error
//! `function-table-too-large`, which names the size. The limit is raised with
//! [`BmaImportOptions::with_table_size_limit`].
//!
//! A formula the format's parser could not read is the error `invalid-formula`, naming the
//! variable. A variable without a formula takes the default function BMA gives it — the average
//! of its activators minus the average of its inhibitors, `0` when it has neither — which the
//! reading reports as `default-update-function`. A variable whose range is a single value is a
//! constant: the common model holds it with the maximum level `0` and the report entry
//! `constant-variable`.
//!
//! **Ranges that do not start at `0` are shifted.** A variable with range `a..=b` becomes a
//! variable with levels `0..=b - a`, and every level the model holds for it — the rows of a
//! function table, the comparisons of a condition — is shifted by `a`; the report records every
//! shift as `range-shifted`.
//!
//! **BMA moves a variable one level at a time.** The table of a BMA model selects any level, but
//! the BMA tool walks a multi-valued variable toward the selected level one step per step. The
//! common model has no such restriction, and the conversion reports the difference as
//! `one-level-per-step` for every variable whose range holds more than two values.
//!
//! The relationships of the network become regulations: an activator is positive, an inhibitor
//! negative, and a relationship of a type the format does not define is a regulation with an
//! unknown sign and the report entry `invalid-sign`. The layout, the metadata and the name of the
//! model have no counterpart in the common model and are report entries.
//!
//! [`from_logical`] writes a common model as a BMA model: every variable becomes a variable with
//! the range `0..=maximum level` and a formula that evaluates to its selected level, and every
//! regulation becomes a relationship. A Boolean condition becomes an arithmetic expression whose
//! value is `1` when the condition holds and `0` when it does not: a comparison of a level with
//! `0` is `1`, a comparison that can never hold is `0`, a comparison of a Boolean variable with
//! `1` is the variable itself, and any other comparison becomes
//!
//! ```text
//! 1 - min(max(Q - var(id) * K, 0), 1)
//! ```
//!
//! whose value is `1` exactly when the (normalized) level of the variable reaches the threshold
//! `Q / K` — the threshold the comparison states, in the range normalization of the target. The
//! conjunctions and disjunctions of the condition become `min` and `max`, and its negations
//! `1 - e`. The terms of an update function are made disjoint first — each condition conjoined
//! with the negation of every earlier condition that can hold with it — so that the first-matching
//! term of the common model and the value of the written formula agree in every state.
//!
//! **The format moves one level at a time**, so the written table of a multi-valued variable
//! reports `one-level-per-step` as well: the formula selects the level directly, which the BMA
//! tool would never execute in a single step. An input — a variable with an unknown function
//! that nothing regulates — is written with the identity formula `var(id)`, the encoding the
//! BMA tools use for inputs and the one `.bnet` and BooleanNet use, and reported as
//! `input-as-identity`. A variable that is partially specified (nothing defines its function and
//! something regulates it) is the error `update-function-missing`.
//!
//! A condition that calls an uninterpreted function is the error `call-not-expressible`, and one
//! that names a variable the model does not define, or compares a level above that variable's
//! maximum, is `unknown-variable` or `level-out-of-range`. The written formulas are fully
//! parenthesized, and the parser of the format refuses a formula that nests more than 20,000
//! groups: a condition deeper than that is the error `formula-too-deep`, naming the variable.
//!
//! # Names
//!
//! The BMA format holds a variable name as free text — it may be empty, and it need not be
//! unique — while the common model needs one distinct, non-empty name per variable. The reading
//! repairs the names it cannot keep, injectively and in the order of the variables: an empty name
//! becomes `var_{id}`, and a name an earlier variable already holds gains a `_2`, `_3`, … suffix;
//! every rewrite is the report entry `renamed`, with the mapping in its message. The writing has
//! nothing to repair — every name of the common model is a name the format holds — so
//! [`Renaming`](crate::Renaming) has no work to do here.
//!
//! # What the format can express, and what it cannot
//!
//! BMA holds multi-valued variables with arithmetic update functions, integer levels, and
//! activator/inhibitor relationships. It has no place for a regulation threshold, an essentiality,
//! an initial level, a position, a display name, per-variable annotations or the annotations of
//! the model as a whole (report entries), and for a call of an uninterpreted function (error).
//! Its formulas are arithmetic over integers: a condition the common model holds maps to an
//! expression whose value is `0` or `1`, and a formula that would nest deeper than the format's
//! parser allows is refused.
//!
//! # Codes
//!
//! Report entries and errors produced here, in kebab-case:
//!
//! - `invalid-range` — a variable whose range does not start at or below where it ends (an error;
//!   `to_logical`).
//! - `duplicate-variable-id` — the model declares the same variable id twice (an error;
//!   `to_logical`).
//! - `invalid-formula` — a variable's formula is not an expression the format's parser reads; the
//!   error names the variable and the parser's message (an error; `to_logical`).
//! - `unknown-variable` — a formula, a relationship or a written condition names a variable id
//!   or a name the model does not define (an error; both directions).
//! - `function-table-too-large` — reading a formula by evaluation would enumerate more rows than
//!   [`BmaImportOptions::table_size_limit`] allows; the error names the size and the limit (an
//!   error; `to_logical`).
//! - `table-evaluation-failed` — evaluating a formula in a row of its table failed: a division by
//!   zero, or a missing value the formula mentions (an error; `to_logical`).
//! - `too-many-variables` — the model holds more variables than the format can give ids to (an
//!   error; `from_logical`).
//! - `update-function-missing` — a variable that is partially specified: every variable of a
//!   written model has a formula (an error; `from_logical`).
//! - `call-not-expressible` — a condition that calls an uninterpreted function, which the format
//!   has no syntax for (an error; `from_logical`).
//! - `level-out-of-range` — a comparison above the maximum level of the variable it compares
//!   (an error; `from_logical`).
//! - `formula-too-deep` — a written formula would nest more groups than the format's parser
//!   reads (an error; `from_logical`).
//! - `formula-not-expressible` — a written formula the format's parser refuses even though the
//!   conversion built it (an error; `from_logical`).
//! - `renamed` — a variable name the common model cannot keep, rewritten injectively (a report
//!   entry; `to_logical`).
//! - `range-shifted` — a variable whose range does not start at `0`; its levels shift down (a
//!   report entry; `to_logical`).
//! - `one-level-per-step` — a multi-valued variable: BMA moves one level per step, the common
//!   model's function may select any level (a report entry; both directions).
//! - `constant-variable` — a variable whose range is a single value (a report entry;
//!   `to_logical`).
//! - `default-update-function` — a variable without a formula, read through the default function
//!   BMA gives it (a report entry; `to_logical`).
//! - `invalid-sign` — a relationship of a type the format does not define (a report entry;
//!   `to_logical`).
//! - `input-as-identity` — an input written with the identity formula (a report entry;
//!   `from_logical`).
//! - `threshold-dropped`, `essentiality-dropped`, `regulation-not-expressible`,
//!   `initial-level-dropped`, `position-dropped`, `display-name-dropped`,
//!   `variable-annotations-dropped`, `model-annotations-dropped` — the same codes the other
//!   converters use, for the same content (report entries; `from_logical`).
//! - `layout-dropped`, `model-metadata-dropped`, `model-name-dropped` — the layout, the metadata
//!   and the name of a read model, which the common model has no place for (report entries;
//!   `to_logical`).
//!
//! # Example
//!
//! A model converts to BMA and back, and the functions survive:
//!
//! ```
//! use biodivine_lib_io_logical::{
//!     ComparisonOperator, Condition, ConversionOptions, Level, LogicalModel, Term,
//!     UpdateFunction, Variable, VariableName, bma,
//! };
//!
//! // Two inputs and one variable that follows them: `c` holds level 1 when `a` holds 1, or
//! // when `b` holds 1 and `a` holds 0.
//! let a = VariableName::new("a").unwrap();
//! let b = VariableName::new("b").unwrap();
//! let c = VariableName::new("c").unwrap();
//! let mut model = LogicalModel::new();
//! model.add_variable(Variable::new(a.clone())).unwrap();
//! model.add_variable(Variable::new(b.clone())).unwrap();
//! let mut c_variable = Variable::new(c.clone());
//! c_variable.set_max_level(Level::new(1)).unwrap();
//! model.add_variable(c_variable).unwrap();
//! model
//!     .set_update_function(
//!         &c,
//!         UpdateFunction::Specified {
//!             terms: vec![Term::new(
//!                 Level::new(1),
//!                 Condition::or(vec![
//!                     Condition::comparison(
//!                         a.clone(),
//!                         ComparisonOperator::GreaterOrEqual,
//!                         Level::new(1),
//!                     ),
//!                     Condition::and(vec![
//!                         Condition::comparison(
//!                             b.clone(),
//!                             ComparisonOperator::GreaterOrEqual,
//!                             Level::new(1),
//!                         ),
//!                         Condition::comparison(
//!                             a,
//!                             ComparisonOperator::LessOrEqual,
//!                             Level::new(0),
//!                         ),
//!                     ]),
//!                 ]),
//!             )],
//!             default_level: Level::new(0),
//!         },
//!     )
//!     .unwrap();
//!
//! let conversion = bma::from_logical(&model, &ConversionOptions::default()).unwrap();
//! let json = conversion.value().to_json_string().unwrap();
//! let read_back = biodivine_lib_io_bma::BmaModel::from_json_string(&json).unwrap();
//! let logical = bma::to_logical(&read_back).unwrap();
//!
//! assert_eq!(logical.value().variables().len(), 3);
//! let c = logical.value().find_variable(&c).expect("the variable is there");
//! let terms = c.update_function().terms().expect("c has a function");
//! assert!(matches!(
//!     &terms[0].condition(),
//!     Condition::Or(parts) if parts.len() == 2
//! ));
//! ```

use std::collections::{BTreeMap, HashMap, HashSet};

use biodivine_lib_io_bma::{
    BmaLayout, BmaModel, BmaNetwork, BmaRelationship, BmaVariable, Formula, RelationshipType,
    update_function::{AggregateFn, ArithOp, BmaExpressionNodeData, BmaUpdateFunction, Literal},
};

use crate::condition::{ComparisonOperator, Condition};
use crate::conversion::{Conversion, ConversionOptions, ConversionReport, ReportEntry};
use crate::error::ConversionError;
use crate::logical_model::LogicalModel;
use crate::name::{Level, VariableName};
use crate::regulation::{Essentiality, Regulation, Sign};
use crate::update::{Term, UpdateFunction};
use crate::variable::Variable;

/// The default limit on the number of rows a formula evaluation may enumerate: the table of a
/// variable is the product of the ranges of the variables its formula mentions, and a table above
/// the limit is the error `function-table-too-large` rather than memory use out of proportion to
/// the model. The limit is raised with [`BmaImportOptions::with_table_size_limit`].
pub const DEFAULT_TABLE_SIZE_LIMIT: usize = 1 << 16;

/// The stack size of the thread that evaluates a formula too deep for the caller's stack. The
/// evaluation of the format's expression trees is recursive, and a stack overflow aborts the
/// process; stack memory is reserved, not committed, so the cost of the reservation is address
/// space only. The same size, and the same measurements, the format crate's own parser guard
/// uses.
const DEEP_EVALUATION_STACK_SIZE: usize = 512 * 1024 * 1024;

/// The deepest formula tree evaluated on the caller's stack. The format crate measured its
/// recursive operations to overflow a 2 MiB stack somewhere between 200 and 300 nesting levels;
/// 128 keeps a wide margin, and a formula deeper than this is evaluated on a dedicated thread
/// with [`DEEP_EVALUATION_STACK_SIZE`].
const INLINE_DEPTH_LIMIT: usize = 128;

/// The deepest group nesting the parser of the BMA format reads. The format crate keeps the
/// number private (it refuses deeper formulas to avoid a stack overflow), so the conversion
/// mirrors it; a written formula deeper than this is the error `formula-too-deep` rather than a
/// formula the format refuses to read back.
const MAX_FORMULA_NESTING_DEPTH: usize = 20_000;

/// The options of the reading direction of the conversion. Options structs grow through `with_*`
/// methods and can never be constructed with missing fields; the default is the strictest
/// behaviour.
///
/// ```
/// use biodivine_lib_io_logical::bma::{BmaImportOptions, DEFAULT_TABLE_SIZE_LIMIT};
///
/// let options = BmaImportOptions::new().with_table_size_limit(1 << 20);
/// assert_eq!(options.table_size_limit(), 1 << 20);
/// assert_eq!(BmaImportOptions::default().table_size_limit(), DEFAULT_TABLE_SIZE_LIMIT);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct BmaImportOptions {
    table_size_limit: usize,
}

impl Default for BmaImportOptions {
    fn default() -> Self {
        BmaImportOptions {
            table_size_limit: DEFAULT_TABLE_SIZE_LIMIT,
        }
    }
}

impl BmaImportOptions {
    /// The default options: a function table of at most [`DEFAULT_TABLE_SIZE_LIMIT`] rows.
    pub fn new() -> Self {
        BmaImportOptions::default()
    }

    /// The maximum number of rows a formula evaluation may enumerate.
    pub fn table_size_limit(&self) -> usize {
        self.table_size_limit
    }

    /// Sets the maximum number of rows a formula evaluation may enumerate.
    pub fn with_table_size_limit(mut self, limit: usize) -> Self {
        self.table_size_limit = limit;
        self
    }
}

/// Reads a BMA model into the common model, with the default options.
///
/// See [`to_logical_with`] for the reading with a raised table-size limit.
///
/// ```
/// use biodivine_lib_io_logical::bma;
///
/// // `a` is the constant 1; `b` follows it and a third variable `c`: `b` holds 1 when `a`
/// // does or when `c` holds 1 and `a` holds 0.
/// let json = r#"{"Model":{"Name":"","Variables":[
///     {"Id":0,"Name":"a","RangeFrom":0,"RangeTo":1,"Formula":"1"},
///     {"Id":1,"Name":"c","RangeFrom":0,"RangeTo":1,"Formula":"var(0)"},
///     {"Id":2,"Name":"b","RangeFrom":0,"RangeTo":1,
///      "Formula":"max(var(0), min(var(1), (1 - var(0))))"}],
///     "Relationships":[]}}"#;
/// let model = biodivine_lib_io_bma::BmaModel::from_json_string(json).unwrap();
/// let logical = bma::to_logical(&model).unwrap();
///
/// // The formula of `b` was read node by node: its condition is the disjunction of `a >= 1`
/// // and `c >= 1 and a <= 0`, with no state enumerated.
/// let b = logical
///     .value()
///     .find_variable(&biodivine_lib_io_logical::VariableName::new("b").unwrap())
///     .expect("the variable is there");
/// let terms = b.update_function().terms().expect("b has a function");
/// assert!(matches!(
///     &terms[0].condition(),
///     biodivine_lib_io_logical::Condition::Or(parts) if parts.len() == 2
/// ));
/// ```
pub fn to_logical(model: &BmaModel) -> Result<Conversion<LogicalModel>, ConversionError> {
    to_logical_with(model, &BmaImportOptions::new())
}

/// Reads a BMA model into the common model.
///
/// Every variable becomes a variable of the common model, with its range shifted to start at `0`
/// when it does not, and its formula read as an update function — node by node when the formula
/// is Boolean and built from `min`, `max`, `1 - e`, references and constants, and by evaluating
/// every row of its function table otherwise, within [`BmaImportOptions::table_size_limit`].
/// Every relationship becomes a regulation. The report holds everything the reading dropped or
/// rewrote; the errors are the ones the module documentation lists.
pub fn to_logical_with(
    model: &BmaModel,
    options: &BmaImportOptions,
) -> Result<Conversion<LogicalModel>, ConversionError> {
    let mut errors: Vec<ReportEntry> = Vec::new();
    let mut report: Vec<ReportEntry> = Vec::new();

    // The ids the model declares, and the ones it declares more than once.
    let mut seen_ids: HashSet<u32> = HashSet::new();
    for variable in model.network().variables() {
        if !seen_ids.insert(variable.id()) {
            errors.push(entry(
                "duplicate-variable-id",
                None,
                format!(
                    "the model declares the variable id {} twice; a BMA variable id must be \
                     unique",
                    variable.id()
                ),
            ));
        }
        if variable.range().0 > variable.range().1 {
            errors.push(entry(
                "invalid-range",
                None,
                format!(
                    "the variable id {} has the range {}..={}, which does not start at or below \
                     where it ends",
                    variable.id(),
                    variable.range().0,
                    variable.range().1
                ),
            ));
        }
    }

    // The names the common model can hold: distinct and non-empty, in the order of the variables.
    let (names, renamings) = import_names(model.network(), &mut errors);
    report.extend(renamings);

    if !errors.is_empty() {
        return Err(fail(errors));
    }

    // The variables, in the order of the network.
    let mut logical = LogicalModel::new();
    for variable in model.network().variables() {
        let name = names
            .get(&variable.id())
            .cloned()
            .expect("every variable has a name");
        let (low, high) = variable.range();

        let mut read_variable = Variable::new(name.clone());
        if low == high {
            // A constant: the common model holds its single value as level 0.
            read_variable
                .set_max_level(Level::new(0))
                .expect("the level 0 is always valid");
            read_variable
                .set_update_function(UpdateFunction::Specified {
                    terms: Vec::new(),
                    default_level: Level::new(0),
                })
                .expect("a constant has no terms and its default is 0");
            logical
                .add_variable(read_variable)
                .expect("the name is distinct and non-empty");
            report.push(entry(
                "constant-variable",
                Some(name),
                format!(
                    "the variable has the constant range {low}..={high}; the common model holds \
                     it at level 0"
                ),
            ));
            continue;
        }

        if low > 0 {
            report.push(entry(
                "range-shifted",
                Some(name.clone()),
                format!(
                    "the variable's range is {low}..={high}; the common model holds levels from \
                     0, so every level shifted down by {low}"
                ),
            ));
        }
        if high - low > 1 {
            report.push(entry(
                "one-level-per-step",
                Some(name.clone()),
                "BMA moves a variable by at most one level per step, while the common model's \
                 update function selects any level directly; the converted function can select \
                 a level the BMA tool would reach in several steps",
            ));
        }

        read_variable
            .set_max_level(Level::new(high - low))
            .expect("the range is not constant, so the width is at least 1");
        let update_function = import_update_function(
            model.network(),
            variable,
            &names,
            options,
            &mut errors,
            &mut report,
        );
        read_variable
            .set_update_function(update_function)
            .expect("the terms are at levels the variable holds");
        logical
            .add_variable(read_variable)
            .expect("the name is distinct and non-empty");
    }

    // The relationships, in the order of the network.
    for relationship in model.network().relationships() {
        let source = match names.get(&relationship.source()) {
            Some(name) => name.clone(),
            None => {
                errors.push(entry(
                    "unknown-variable",
                    None,
                    format!(
                        "the relationship {} starts at the variable id {}, which the model does \
                         not define",
                        relationship.id(),
                        relationship.source()
                    ),
                ));
                continue;
            }
        };
        let target = match names.get(&relationship.target()) {
            Some(name) => name.clone(),
            None => {
                errors.push(entry(
                    "unknown-variable",
                    None,
                    format!(
                        "the relationship {} ends at the variable id {}, which the model does \
                         not define",
                        relationship.id(),
                        relationship.target()
                    ),
                ));
                continue;
            }
        };
        let (sign, invalid_type) = match &relationship.relationship_type() {
            RelationshipType::Activator => (Sign::Positive, None),
            RelationshipType::Inhibitor => (Sign::Negative, None),
            RelationshipType::Unknown(value) => (Sign::Unknown, Some(value.clone())),
        };
        if let Some(value) = invalid_type {
            report.push(entry(
                "invalid-sign",
                Some(target.clone()),
                format!(
                    "the relationship {} has the type `{value}`, which the format does not \
                     define; the regulation keeps an unknown sign",
                    relationship.id()
                ),
            ));
        }
        if let Err(error) = logical.add_regulation(Regulation::new(source, target).with_sign(sign))
        {
            errors.push(entry(
                "unknown-variable",
                None,
                format!("the relationship cannot be read: {error}"),
            ));
        }
    }

    // The parts of the model the common model has no place for.
    if !model.network().name().is_empty() {
        report.push(entry(
            "model-name-dropped",
            None,
            format!(
                "the model's name `{}` has no counterpart in the common model; it is dropped",
                model.network().name()
            ),
        ));
    }
    if !model.layout().variables().is_empty()
        || !model.layout().containers().is_empty()
        || !model.layout().description().is_empty()
        || model.layout().zoom_level().is_some()
        || model.layout().pan().is_some()
    {
        report.push(entry(
            "layout-dropped",
            None,
            "the layout of the model (positions, containers, description, zoom and pan) has no \
             counterpart in the common model; it is dropped",
        ));
    }
    if !model.metadata().is_empty() {
        let keys: Vec<&str> = model.metadata().keys().map(String::as_str).collect();
        report.push(entry(
            "model-metadata-dropped",
            None,
            format!(
                "the model's metadata ({}) has no counterpart in the common model; it is dropped",
                keys.join(", ")
            ),
        ));
    }

    if !errors.is_empty() {
        return Err(fail(errors));
    }
    Ok(Conversion::new(logical, ConversionReport::new(report)))
}

/// The name every variable id maps to in the common model: the name the network holds when it is
/// non-empty and an earlier variable does not hold it, and an injective rewrite otherwise. An
/// empty name becomes `var_{id}`; a held name gains the `_2`, `_3`, … suffix the rewriting of
/// other formats uses. Every rewrite is a `renamed` report entry.
fn import_names(
    network: &BmaNetwork,
    errors: &mut Vec<ReportEntry>,
) -> (HashMap<u32, VariableName>, Vec<ReportEntry>) {
    let mut names: HashMap<u32, VariableName> = HashMap::new();
    let mut report: Vec<ReportEntry> = Vec::new();
    // The names taken by a kept name or by a generated one; a name is kept by its first
    // occurrence and by no later variable.
    let mut taken: HashSet<String> = HashSet::new();

    for variable in network.variables() {
        let original = variable.name();
        let base = if original.is_empty() {
            format!("var_{}", variable.id())
        } else {
            original.to_owned()
        };
        let mut chosen = None;
        if !original.is_empty() && !taken.contains(base.as_str()) {
            chosen = Some(base);
        } else {
            for attempt in 1..=10_000 {
                let candidate = if attempt == 1 {
                    base.clone()
                } else {
                    format!("{base}_{attempt}")
                };
                if !taken.contains(candidate.as_str()) {
                    chosen = Some(candidate);
                    break;
                }
            }
        }
        let Some(chosen) = chosen else {
            errors.push(entry(
                "renamed",
                None,
                format!(
                    "no free name could be generated for the variable id {} within 10,000 \
                     attempts",
                    variable.id()
                ),
            ));
            continue;
        };
        taken.insert(chosen.clone());
        if chosen != original {
            let reason = if original.is_empty() {
                format!(
                    "the variable id {} has an empty name, which the common model cannot hold; \
                     it was renamed to `{chosen}`",
                    variable.id()
                )
            } else {
                format!(
                    "the name `{original}` is already held (or a generated name took it), and \
                     the common model needs distinct names; this variable was renamed to \
                     `{chosen}`"
                )
            };
            report.push(entry(
                "renamed",
                Some(VariableName::new(chosen.clone()).expect("the generated name is not empty")),
                reason,
            ));
        }
        match VariableName::new(chosen) {
            Ok(name) => {
                names.insert(variable.id(), name);
            }
            Err(_) => {
                errors.push(entry(
                    "renamed",
                    None,
                    format!(
                        "the name generated for the variable id {} is empty",
                        variable.id()
                    ),
                ));
            }
        }
    }
    (names, report)
}

/// The update function of one variable, read from its formula — or from the default function BMA
/// gives a variable without one.
fn import_update_function(
    network: &BmaNetwork,
    variable: &BmaVariable,
    names: &HashMap<u32, VariableName>,
    options: &BmaImportOptions,
    errors: &mut Vec<ReportEntry>,
    report: &mut Vec<ReportEntry>,
) -> UpdateFunction {
    let name = names
        .get(&variable.id())
        .cloned()
        .expect("every variable has a name");

    // The formula: the one the variable holds, or the default function BMA gives it.
    let function = match variable.formula() {
        Some(Formula::Valid(function)) => function.clone(),
        Some(Formula::Invalid(error)) => {
            errors.push(entry(
                "invalid-formula",
                Some(name.clone()),
                format!(
                    "the update function of the variable is not an expression the format reads: \
                     {} at position {}",
                    error.message(),
                    error.position()
                ),
            ));
            return UpdateFunction::Unknown;
        }
        None => {
            let function = default_update_function(network, variable.id());
            report.push(entry(
                "default-update-function",
                Some(name.clone()),
                "the variable has no formula; it was read through the default function BMA gives \
                 it: the average of its activators minus the average of its inhibitors",
            ));
            function
        }
    };

    // What the formula mentions, how deep it nests, and whether it is in the fragment the
    // node-by-node reading covers.
    let ranges: HashMap<u32, (u32, u32)> = network
        .variables()
        .iter()
        .map(|var| (var.id(), var.range()))
        .collect();
    let info = analyze_formula(&function, &ranges, names);
    let mut unknown = false;
    for id in &info.unknown_ids {
        errors.push(entry(
            "unknown-variable",
            Some(name.clone()),
            format!(
                "the update function of the variable mentions the variable id {id}, which the \
                 model does not define"
            ),
        ));
        unknown = true;
    }
    if unknown {
        return UpdateFunction::Unknown;
    }

    // The node-by-node reading, when it applies: a Boolean target and a formula in the fragment.
    if variable.range() == (0, 1)
        && let Some((selects_one, _)) = info.symbolic
    {
        let terms = if matches!(selects_one, Condition::False) {
            Vec::new()
        } else {
            vec![Term::new(Level::new(1), selects_one)]
        };
        return UpdateFunction::Specified {
            terms,
            default_level: Level::new(0),
        };
    }

    // The evaluation reading: every combination of the values of the mentioned variables.
    let inputs: Vec<&BmaVariable> = info
        .references
        .iter()
        .filter_map(|id| network.find_variable(*id))
        .collect();
    let mut rows: u128 = 1;
    let mut too_large = false;
    for input in &inputs {
        let span = u128::from(input.range().1 - input.range().0) + 1;
        rows = rows.saturating_mul(span);
        if rows > u128::try_from(options.table_size_limit).expect("a usize fits a u128") {
            too_large = true;
            break;
        }
    }
    if too_large {
        errors.push(entry(
            "function-table-too-large",
            Some(name.clone()),
            format!(
                "reading the update function by evaluation would enumerate {rows} rows (the \
                 product of the ranges of its {} regulator variables), above the limit {}; raise \
                 it with `BmaImportOptions::with_table_size_limit`",
                inputs.len(),
                options.table_size_limit
            ),
        ));
        return UpdateFunction::Unknown;
    }

    let sources: Vec<BmaVariable> = inputs.into_iter().cloned().collect();
    let target = variable.clone();
    let table = if info.depth > INLINE_DEPTH_LIMIT {
        // The evaluation of a deep formula is recursive; it runs on a thread with a large stack.
        // The clones are shallow: the formula is an `Arc`, and a variable is data.
        let (function, sources, target) = (function.clone(), sources.clone(), target.clone());
        match std::thread::Builder::new()
            .stack_size(DEEP_EVALUATION_STACK_SIZE)
            .spawn(move || evaluate_table(&function, &sources, &target))
        {
            Ok(handle) => match handle.join() {
                Ok(result) => result,
                Err(_) => {
                    errors.push(entry(
                        "table-evaluation-failed",
                        Some(name),
                        "the thread evaluating the deep formula of the variable failed (a panic \
                         or a stack overflow)",
                    ));
                    return UpdateFunction::Unknown;
                }
            },
            Err(error) => {
                errors.push(entry(
                    "table-evaluation-failed",
                    Some(name),
                    format!(
                        "the formula of the variable nests deeper than {INLINE_DEPTH_LIMIT} and \
                         must be evaluated on a separate thread with a large stack, but that \
                         thread could not be started: {error}"
                    ),
                ));
                return UpdateFunction::Unknown;
            }
        }
    } else {
        evaluate_table(&function, &sources, &target)
    };

    let table = match table {
        Ok(table) => table,
        Err(message) => {
            errors.push(entry(
                "table-evaluation-failed",
                Some(name.clone()),
                format!("evaluating the update function of the variable failed: {message}"),
            ));
            return UpdateFunction::Unknown;
        }
    };

    // The terms: one per level, disjoint, the highest selected level winning.
    let shift = target.range().0;
    let highest = target.range().1 - shift;
    let highest_usize = usize::try_from(highest).expect("a BMA level fits a usize");
    let mut per_level: Vec<Vec<Condition>> = vec![Vec::new(); highest_usize + 1];
    for (levels, output) in &table {
        let Some(logical) = output.checked_sub(shift) else {
            // `normalize_output_level` clamps into the range, so this cannot happen; the branch
            // keeps the function total without a panic.
            errors.push(entry(
                "table-evaluation-failed",
                Some(name.clone()),
                format!(
                    "the evaluation selected the level {output}, below the variable's range \
                     {}..={}",
                    target.range().0,
                    target.range().1
                ),
            ));
            return UpdateFunction::Unknown;
        };
        let literal = row_condition(levels, &sources, names);
        per_level[usize::try_from(logical).expect("the output is within the range")].push(literal);
    }
    let mut terms: Vec<Term> = Vec::new();
    for logical in (1..=highest).rev() {
        let rows_at_level = &per_level[usize::try_from(logical).expect("a BMA level fits a usize")];
        if rows_at_level.is_empty() {
            continue;
        }
        terms.push(Term::new(
            Level::new(logical),
            Condition::or(rows_at_level.clone()),
        ));
    }
    UpdateFunction::Specified {
        terms,
        default_level: Level::new(0),
    }
}

/// The default update function BMA gives a variable without one: the average of its activators
/// minus the average of its inhibitors, and `0` when it has neither. The regulators are sorted by
/// id, so the function — and the reading of it — does not depend on any hash order.
fn default_update_function(network: &BmaNetwork, var_id: u32) -> BmaUpdateFunction {
    let mut activators: Vec<u32> = Vec::new();
    let mut inhibitors: Vec<u32> = Vec::new();
    for relationship in network.relationships() {
        if relationship.target() != var_id {
            continue;
        }
        match relationship.relationship_type() {
            RelationshipType::Activator => activators.push(relationship.source()),
            RelationshipType::Inhibitor => inhibitors.push(relationship.source()),
            RelationshipType::Unknown(_) => {}
        }
    }
    activators.sort_unstable();
    inhibitors.sort_unstable();
    activators.dedup();
    inhibitors.dedup();

    let average = |ids: &[u32]| -> BmaUpdateFunction {
        if ids.is_empty() {
            BmaUpdateFunction::mk_constant(0)
        } else {
            let args: Vec<BmaUpdateFunction> = ids
                .iter()
                .map(|id| BmaUpdateFunction::mk_variable(*id))
                .collect();
            BmaUpdateFunction::mk_aggregation(AggregateFn::Avg, &args)
        }
    };
    if activators.is_empty() && inhibitors.is_empty() {
        return BmaUpdateFunction::mk_constant(0);
    }
    BmaUpdateFunction::mk_arithmetic(ArithOp::Minus, &average(&activators), &average(&inhibitors))
}

/// What the iterative analysis of one formula found: the variables it mentions (sorted), how
/// deep it nests, the ids it mentions that no variable defines, and — when every node is in the
/// fragment the node-by-node reading covers — the pair of conditions `[value >= 1/2]` and
/// `[value <= 1/2]` of its normalized value at the root.
struct FormulaInfo {
    references: Vec<u32>,
    depth: usize,
    unknown_ids: Vec<u32>,
    symbolic: Option<(Condition, Condition)>,
}

/// One frame of the explicit stack the analysis walks on.
enum AnalysisFrame<'a> {
    /// Visit the node, at its depth in the tree.
    Visit {
        function: &'a BmaUpdateFunction,
        depth: usize,
    },
    /// Combine the `count` values on the operand stack: the `min` or `max` of an aggregation, or
    /// the swap `1 - e` does to the pair of conditions.
    Combine { kind: CombineKind, count: usize },
    /// Drop the values of a node's children from the operand stack and push the node's own
    /// (non-symbolic) value in their place: a node the fragment does not cover. `count` is the
    /// number of children, and so of values, the node replaces.
    Discard { count: usize },
}

/// The combination an aggregation or a `1 - e` performs on the conditions of its operands.
enum CombineKind {
    Min,
    Max,
    SubtractFromOne,
}

/// Analyzes a formula without recursion: the walk uses an explicit stack, so a formula that
/// nests a hundred thousand levels neither overflows the stack nor is rejected here.
fn analyze_formula(
    function: &BmaUpdateFunction,
    ranges: &HashMap<u32, (u32, u32)>,
    names: &HashMap<u32, VariableName>,
) -> FormulaInfo {
    let mut stack: Vec<AnalysisFrame<'_>> = vec![AnalysisFrame::Visit { function, depth: 1 }];
    // The operand stack: the `(>= 1/2, <= 1/2)` pair of every completed subtree, or `None` for a
    // subtree the fragment does not cover.
    let mut operands: Vec<Option<(Condition, Condition)>> = Vec::new();
    let mut references: Vec<u32> = Vec::new();
    let mut unknown_ids: Vec<u32> = Vec::new();
    let mut depth = 1;
    let mut symbolic = true;

    while let Some(frame) = stack.pop() {
        match frame {
            AnalysisFrame::Visit {
                function,
                depth: node_depth,
            } => {
                depth = depth.max(node_depth);
                match function.as_data() {
                    BmaExpressionNodeData::Terminal(Literal::Var(id)) => {
                        references.push(*id);
                        let range = ranges.get(id);
                        let name = names.get(id);
                        match (range, name) {
                            (Some(&(low, high)), Some(name)) => {
                                // `[x >= 1/2]` and `[x <= 1/2]` of the normalized value, in the
                                // levels of the common model. The normalization maps the range
                                // of the variable into the target's, monotonically, so both
                                // conditions are comparisons of the shifted level with the ends
                                // of the middle of the range — except for a constant variable,
                                // whose value the normalization takes as it is.
                                let (selects, at_most) = if low == high {
                                    (
                                        if low >= 1 {
                                            Condition::True
                                        } else {
                                            Condition::False
                                        },
                                        if low == 0 {
                                            Condition::True
                                        } else {
                                            Condition::False
                                        },
                                    )
                                } else {
                                    let width = high - low;
                                    (
                                        Condition::comparison(
                                            name.clone(),
                                            ComparisonOperator::GreaterOrEqual,
                                            Level::new(width.div_ceil(2)),
                                        ),
                                        Condition::comparison(
                                            name.clone(),
                                            ComparisonOperator::LessOrEqual,
                                            Level::new(width / 2),
                                        ),
                                    )
                                };
                                operands.push(Some((selects, at_most)));
                            }
                            _ => {
                                unknown_ids.push(*id);
                                operands.push(None);
                                symbolic = false;
                            }
                        }
                    }
                    BmaExpressionNodeData::Terminal(Literal::Const(value)) => {
                        // A constant is not normalized: `>= 1/2` holds exactly when it is at
                        // least 1, and `<= 1/2` exactly when it is at most 0.
                        operands.push(Some((
                            if *value >= 1 {
                                Condition::True
                            } else {
                                Condition::False
                            },
                            if *value <= 0 {
                                Condition::True
                            } else {
                                Condition::False
                            },
                        )));
                    }
                    BmaExpressionNodeData::Aggregation(op, arguments)
                        if matches!(op, AggregateFn::Min | AggregateFn::Max) =>
                    {
                        let kind = match op {
                            AggregateFn::Min => CombineKind::Min,
                            _ => CombineKind::Max,
                        };
                        if arguments.is_empty() {
                            // The parser refuses this; a hand-built tree could hold it.
                            operands.push(None);
                            symbolic = false;
                            continue;
                        }
                        stack.push(AnalysisFrame::Combine {
                            kind,
                            count: arguments.len(),
                        });
                        for argument in arguments.iter().rev() {
                            stack.push(AnalysisFrame::Visit {
                                function: argument,
                                depth: node_depth + 1,
                            });
                        }
                    }
                    BmaExpressionNodeData::Arithmetic(ArithOp::Minus, left, right)
                        if matches!(
                            left.as_data(),
                            BmaExpressionNodeData::Terminal(Literal::Const(1))
                        ) =>
                    {
                        // `1 - e`: the two conditions of the result are the two of `e`, swapped.
                        stack.push(AnalysisFrame::Combine {
                            kind: CombineKind::SubtractFromOne,
                            count: 1,
                        });
                        stack.push(AnalysisFrame::Visit {
                            function: right,
                            depth: node_depth + 1,
                        });
                    }
                    _ => {
                        // Every other node — the other arithmetic operations, `avg`, `ceil`,
                        // `floor`, `abs`, negation — is outside the fragment, which the
                        // evaluation reading covers. The children are still visited, for the
                        // references and the depth.
                        //
                        // The node's own value replaces the values of its children on the
                        // operand stack, so the discard frame knows the arity: a binary
                        // operation leaves one value per child plus its own, and dropping only
                        // one of them would leak a value per node (the final invariant — one
                        // value per formula — caught it in a debug build; in a release build
                        // the leak was invisible because `symbolic` is false for every formula
                        // that holds such a node, and the root value is unused then).
                        let children: Vec<&BmaUpdateFunction> = match function.as_data() {
                            BmaExpressionNodeData::Arithmetic(_, left, right) => vec![right, left],
                            BmaExpressionNodeData::Unary(_, child) => vec![child],
                            BmaExpressionNodeData::Aggregation(_, arguments) => {
                                arguments.iter().rev().collect()
                            }
                            _ => Vec::new(),
                        };
                        stack.push(AnalysisFrame::Discard {
                            count: children.len(),
                        });
                        for child in children {
                            stack.push(AnalysisFrame::Visit {
                                function: child,
                                depth: node_depth + 1,
                            });
                        }
                        symbolic = false;
                    }
                }
            }
            AnalysisFrame::Combine { kind, count } => {
                let taken: Vec<Option<(Condition, Condition)>> = operands
                    .drain(operands.len().saturating_sub(count)..)
                    .collect();
                let complete = taken.len() == count && taken.iter().all(Option::is_some);
                if !complete {
                    operands.push(None);
                    continue;
                }
                let values: Vec<(Condition, Condition)> = taken
                    .into_iter()
                    .map(|value| value.expect("checked above"))
                    .collect();
                let combined = match kind {
                    CombineKind::Min => {
                        let selects: Vec<Condition> =
                            values.iter().map(|(selects, _)| selects.clone()).collect();
                        let at_most: Vec<Condition> =
                            values.iter().map(|(_, at_most)| at_most.clone()).collect();
                        (collapse(selects, true), collapse(at_most, false))
                    }
                    CombineKind::Max => {
                        let selects: Vec<Condition> =
                            values.iter().map(|(selects, _)| selects.clone()).collect();
                        let at_most: Vec<Condition> =
                            values.iter().map(|(_, at_most)| at_most.clone()).collect();
                        (collapse(selects, false), collapse(at_most, true))
                    }
                    CombineKind::SubtractFromOne => {
                        let (selects, at_most) = values
                            .into_iter()
                            .next()
                            .expect("the combination has one operand");
                        (at_most, selects)
                    }
                };
                operands.push(Some(combined));
            }
            AnalysisFrame::Discard { count } => {
                for _ in 0..count {
                    operands.pop();
                }
                operands.push(None);
            }
        }
    }

    references.sort_unstable();
    references.dedup();
    let root = operands.pop();
    // The analysis leaves exactly one value per formula. The frames mirror the tree they walk,
    // so no file can break this; a breach is a bug of this function, and a release build must
    // not silently answer with a wrong result, so it fails loudly in every build.
    assert!(
        operands.is_empty(),
        "the analysis leaves one value per formula"
    );
    let symbolic = if symbolic { root.flatten() } else { None };
    FormulaInfo {
        references,
        depth,
        unknown_ids,
        symbolic,
    }
}

/// The conjunction (`is_and`) or the disjunction of `conditions`, without the repetition a
/// formula like `max(var(0), var(0))` would otherwise write: when every operand is the same
/// condition, the combination is that condition.
fn collapse(conditions: Vec<Condition>, is_and: bool) -> Condition {
    if conditions.len() > 1 && conditions.iter().all(|other| other == &conditions[0]) {
        return conditions
            .into_iter()
            .next()
            .expect("the list has one element");
    }
    if is_and {
        Condition::and(conditions)
    } else {
        Condition::or(conditions)
    }
}

/// Evaluates a formula in every combination of the values of `sources`, in the order the
/// combinations come: the lowest value of the last source first, the highest last. The result is
/// one `(levels, output)` pair per row — the levels in the order of `sources`, the output within
/// the range of the target.
///
/// This is the BMA library's own evaluation — the range normalization of the inputs and the
/// rounding of the output — and it is recursive in the formula, so the caller runs it on a large
/// stack when the formula nests deeply.
fn evaluate_table(
    function: &BmaUpdateFunction,
    sources: &[BmaVariable],
    target: &BmaVariable,
) -> Result<Vec<(Vec<u32>, u32)>, String> {
    let spans: Vec<usize> = sources
        .iter()
        .map(|source| {
            usize::try_from(source.range().1 - source.range().0).expect("a BMA range fits a usize")
                + 1
        })
        .collect();
    let mut index = vec![0usize; spans.len()];
    let mut table: Vec<(Vec<u32>, u32)> = Vec::new();

    loop {
        let mut valuation = BTreeMap::new();
        let mut levels: Vec<u32> = Vec::with_capacity(sources.len());
        for (position, source) in sources.iter().enumerate() {
            let step = u32::try_from(index[position]).expect("the index fits a u32");
            let level = source.range().0 + step;
            valuation.insert(source.id(), target.normalize_input_level(source, level));
            levels.push(level);
        }
        let raw = function
            .evaluate_raw(&valuation)
            .map_err(|error| error.to_string())?;
        table.push((levels, target.normalize_output_level(raw)));

        if spans.is_empty() {
            // A formula without references has the single empty row.
            return Ok(table);
        }
        // The odometer step: the last position first.
        let mut position = spans.len();
        while position > 0 {
            position -= 1;
            index[position] += 1;
            if index[position] < spans[position] {
                break;
            }
            if position == 0 {
                return Ok(table);
            }
            index[position] = 0;
        }
    }
}

/// The condition of one row of a function table: the conjunction of `variable == level` for
/// every input, at the levels of the common model.
fn row_condition(
    levels: &[u32],
    sources: &[BmaVariable],
    names: &HashMap<u32, VariableName>,
) -> Condition {
    let mut comparisons: Vec<Condition> = Vec::new();
    for (source, level) in sources.iter().zip(levels) {
        let name = names
            .get(&source.id())
            .cloned()
            .expect("every source has a name");
        comparisons.push(Condition::comparison(
            name,
            ComparisonOperator::Equal,
            Level::new(level - source.range().0),
        ));
    }
    Condition::and(comparisons)
}

/// Writes a common model as a BMA model.
///
/// Every variable becomes a variable with the range `0..=maximum level` and a formula that
/// evaluates to its selected level; every regulation becomes a relationship. The report holds
/// everything the writing dropped; the errors are the ones the module documentation lists.
///
/// The BMA format holds a variable name as free text, so every name of the common model is
/// expressible and [`Renaming`](crate::Renaming) has nothing to do here.
pub fn from_logical(
    model: &LogicalModel,
    _options: &ConversionOptions,
) -> Result<Conversion<BmaModel>, ConversionError> {
    let mut report: Vec<ReportEntry> = Vec::new();
    let mut errors: Vec<ReportEntry> = Vec::new();

    if model.variables().len() > usize::try_from(u32::MAX).expect("u32::MAX fits a usize") {
        errors.push(entry(
            "too-many-variables",
            None,
            "the model holds more variables than the BMA format can give ids to",
        ));
        return Err(fail(errors));
    }

    // The id every variable name maps to, in the order of the model.
    let mut ids: HashMap<&VariableName, u32> = HashMap::new();
    for (index, variable) in model.variables().iter().enumerate() {
        ids.insert(
            variable.identifier(),
            u32::try_from(index).expect("the loop index fits a u32"),
        );
    }

    let mut variables: Vec<BmaVariable> = Vec::new();
    for (index, variable) in model.variables().iter().enumerate() {
        let id = u32::try_from(index).expect("the loop index fits a u32");
        let name = variable.identifier();

        // The variable metadata the format cannot write.
        if variable.initial_level().is_some() {
            report.push(entry(
                "initial-level-dropped",
                Some(name.clone()),
                "the BMA format holds no initial state; the initial level is dropped",
            ));
        }
        if variable.position().is_some() {
            report.push(entry(
                "position-dropped",
                Some(name.clone()),
                "the BMA format has no variable position; it is dropped",
            ));
        }
        if variable.display_name().is_some() {
            report.push(entry(
                "display-name-dropped",
                Some(name.clone()),
                "the BMA format has no display name; it is dropped",
            ));
        }
        if !variable.annotations().qualifiers().is_empty()
            || !variable.annotations().notes().is_empty()
        {
            report.push(entry(
                "variable-annotations-dropped",
                Some(name.clone()),
                "the common model's per-variable annotations have no BMA counterpart; they are \
                 dropped",
            ));
        }
        if variable.max_level().value() > 1 {
            report.push(entry(
                "one-level-per-step",
                Some(name.clone()),
                "the written formula selects the level directly, but BMA moves a variable by at \
                 most one level per step; the BMA tool would reach the selected level in several \
                 steps",
            ));
        }

        let formula = match variable.update_function() {
            UpdateFunction::Unknown if model.is_input(name) => {
                report.push(entry(
                    "input-as-identity",
                    Some(name.clone()),
                    "the variable is an input; the BMA tools write inputs with the identity \
                     formula, and the conversion does the same",
                ));
                format!("var({id})")
            }
            UpdateFunction::Unknown => {
                errors.push(entry(
                    "update-function-missing",
                    Some(name.clone()),
                    "the variable has no update function and something regulates it; every \
                     variable of a BMA model has a formula",
                ));
                continue;
            }
            UpdateFunction::Specified {
                terms,
                default_level,
            } => match update_function_formula(
                terms,
                *default_level,
                variable.max_level().value(),
                &ids,
                model,
            ) {
                Ok(formula) => formula,
                Err(error) => {
                    errors.extend(error.entries().iter().cloned());
                    continue;
                }
            },
        };

        // The formula the format's parser must read back.
        let nesting = max_paren_nesting(&formula);
        if nesting > MAX_FORMULA_NESTING_DEPTH {
            errors.push(entry(
                "formula-too-deep",
                Some(name.clone()),
                format!(
                    "the formula of the variable nests {nesting} groups, above the \
                     {MAX_FORMULA_NESTING_DEPTH} the BMA format's parser reads"
                ),
            ));
            continue;
        }
        let function = match BmaUpdateFunction::try_from(formula.as_str()) {
            Ok(function) => function,
            Err(error) => {
                errors.push(entry(
                    "formula-not-expressible",
                    Some(name.clone()),
                    format!("the formula the conversion wrote does not read back: {error}"),
                ));
                continue;
            }
        };
        variables.push(BmaVariable::new(
            id,
            name.as_str(),
            (0, variable.max_level().value()),
            Some(function),
        ));
    }

    // The regulations, in the order of the model.
    let mut relationships: Vec<BmaRelationship> = Vec::new();
    let mut relationship_id = 0u32;
    for regulation in model.regulations() {
        let source = match ids.get(regulation.source()) {
            Some(id) => *id,
            None => {
                errors.push(entry(
                    "unknown-variable",
                    Some(regulation.source().clone()),
                    "a regulation starts at a name the model does not define",
                ));
                continue;
            }
        };
        let target = match ids.get(regulation.target()) {
            Some(id) => *id,
            None => {
                errors.push(entry(
                    "unknown-variable",
                    Some(regulation.target().clone()),
                    "a regulation ends at a name the model does not define",
                ));
                continue;
            }
        };
        if regulation.threshold().is_some() {
            report.push(entry(
                "threshold-dropped",
                Some(regulation.target().clone()),
                "the BMA format holds no regulation threshold; it is dropped",
            ));
        }
        if regulation.essentiality() != Essentiality::Unknown {
            report.push(entry(
                "essentiality-dropped",
                Some(regulation.target().clone()),
                "the BMA format holds no regulation essentiality; it is dropped",
            ));
        }
        let signs: &[Sign] = match regulation.sign() {
            Sign::Positive => &[Sign::Positive],
            Sign::Negative => &[Sign::Negative],
            Sign::Dual => &[Sign::Positive, Sign::Negative],
            Sign::Unknown => {
                report.push(entry(
                    "regulation-not-expressible",
                    Some(regulation.target().clone()),
                    "the BMA format holds only activator and inhibitor relationships; a \
                     regulation with an unknown sign is dropped",
                ));
                continue;
            }
        };
        for sign in signs {
            let relationship = match sign {
                Sign::Positive => BmaRelationship::new_activator(relationship_id, source, target),
                _ => BmaRelationship::new_inhibitor(relationship_id, source, target),
            };
            relationships.push(relationship);
            relationship_id += 1;
        }
    }

    // The annotations of the model as a whole.
    if !model.annotations().qualifiers().is_empty() || !model.annotations().notes().is_empty() {
        report.push(entry(
            "model-annotations-dropped",
            None,
            "the common model's annotations have no BMA counterpart; they are dropped",
        ));
    }

    if !errors.is_empty() {
        return Err(fail(errors));
    }

    let network = BmaNetwork::new(variables, relationships);
    Ok(Conversion::new(
        BmaModel::new(network, BmaLayout::default(), BTreeMap::new()),
        ConversionReport::new(report),
    ))
}

/// The formula of one update function: the terms made disjoint, each disjoint condition as an
/// arithmetic expression of `0`s and `1`s, and the selected level as their combination.
fn update_function_formula(
    terms: &[Term],
    default_level: Level,
    target_max: u32,
    ids: &HashMap<&VariableName, u32>,
    model: &LogicalModel,
) -> Result<String, ConversionError> {
    let mut errors: Vec<ReportEntry> = Vec::new();

    // The disjoint conditions: each conjoined with the negation of every earlier condition, so
    // that the first matching term of the common model and the value of the formula agree in
    // every state. The negation is one running disjunction of the ORIGINAL conditions: a term
    // holds first exactly when it holds and no earlier condition holds, and negating the
    // disjointed conditions instead would embed every earlier condition inside every later one,
    // doubling the size per term — a function of a few dozen terms would write a formula of
    // gigabytes.
    let mut disjoint: Vec<Condition> = Vec::with_capacity(terms.len());
    let mut earlier: Option<Condition> = None;
    for term in terms {
        let mut parts = vec![term.condition().clone()];
        if let Some(previous) = &earlier {
            parts.push(Condition::Not(Box::new(previous.clone())));
        }
        disjoint.push(Condition::and(parts));
        earlier = Some(match earlier {
            Some(previous) => Condition::or(vec![previous, term.condition().clone()]),
            None => term.condition().clone(),
        });
    }

    // The indicator expression of every disjoint condition.
    let mut indicators: Vec<String> = Vec::with_capacity(disjoint.len());
    for condition in &disjoint {
        match condition_indicator(condition, ids, model, target_max, &mut errors) {
            Ok(indicator) => indicators.push(indicator),
            Err(error) => {
                errors.extend(error.entries().iter().cloned());
                break;
            }
        }
    }
    if !errors.is_empty() || indicators.len() != disjoint.len() {
        return Err(fail(std::mem::take(&mut errors)));
    }

    // The selected level: `default + sum of (term level - default) * indicator`.
    let default = default_level.value();
    let mut pieces: Vec<String> = Vec::new();
    if default != 0 {
        pieces.push(format!("{default}"));
    }
    for (term, indicator) in terms.iter().zip(indicators.iter()) {
        let coefficient = i64::from(term.level().value()) - i64::from(default);
        match coefficient {
            0 => {}
            1 => pieces.push(format!("({indicator})")),
            -1 => pieces.push(format!("(0 - {indicator})")),
            value if value < 0 => pieces.push(format!("((0 - {}) * {indicator})", -value)),
            value => pieces.push(format!("({value} * {indicator})")),
        }
    }
    if pieces.is_empty() {
        return Ok("0".to_string());
    }
    let mut formula = pieces.remove(0);
    for piece in pieces {
        formula = format!("({formula} + {piece})");
    }
    Ok(formula)
}

/// The maximum nesting of groups in a formula text, computed with a scan — the format's own
/// parser counts the same way.
fn max_paren_nesting(formula: &str) -> usize {
    let mut depth = 0usize;
    let mut max_depth = 0usize;
    for character in formula.chars() {
        match character {
            '(' => {
                depth += 1;
                max_depth = max_depth.max(depth);
            }
            ')' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    max_depth
}

/// One frame of the explicit stack the indicator emission walks on.
enum EmitFrame {
    Condition(Condition),
    /// Combine the `count` operands on the operand stack with `min` or `max`.
    Combine {
        name: &'static str,
        count: usize,
    },
    /// `1 - operand`.
    SubtractFromOne,
}

/// The arithmetic expression whose value is `1` when the condition holds and `0` when it does
/// not: the emissions of the module documentation. The walk is iterative, so a condition that
/// nests a hundred thousand levels neither overflows the stack nor is rejected here.
fn condition_indicator(
    condition: &Condition,
    ids: &HashMap<&VariableName, u32>,
    model: &LogicalModel,
    target_max: u32,
    errors: &mut Vec<ReportEntry>,
) -> Result<String, ConversionError> {
    let mut stack: Vec<EmitFrame> = vec![EmitFrame::Condition(condition.clone())];
    let mut operands: Vec<String> = Vec::new();

    while let Some(frame) = stack.pop() {
        match frame {
            EmitFrame::Condition(condition) => match &condition {
                Condition::True => operands.push("1".to_string()),
                Condition::False => operands.push("0".to_string()),
                Condition::Comparison {
                    variable,
                    operator,
                    level,
                } => {
                    match comparison_indicator(
                        variable, operator, level, ids, model, target_max, errors,
                    ) {
                        Ok(formula) => operands.push(formula),
                        Err(error) => {
                            errors.extend(error.entries().iter().cloned());
                            return Err(fail(std::mem::take(errors)));
                        }
                    }
                }
                Condition::Not(inner) => {
                    stack.push(EmitFrame::SubtractFromOne);
                    stack.push(EmitFrame::Condition((**inner).clone()));
                }
                Condition::And(parts) => {
                    stack.push(EmitFrame::Combine {
                        name: "min",
                        count: parts.len(),
                    });
                    for part in parts.iter().rev() {
                        stack.push(EmitFrame::Condition(part.clone()));
                    }
                }
                Condition::Or(parts) => {
                    stack.push(EmitFrame::Combine {
                        name: "max",
                        count: parts.len(),
                    });
                    for part in parts.iter().rev() {
                        stack.push(EmitFrame::Condition(part.clone()));
                    }
                }
                Condition::Call { function, .. } => {
                    errors.push(entry(
                        "call-not-expressible",
                        None,
                        format!(
                            "a condition calls the uninterpreted function `{function}`, which \
                             the BMA format has no syntax for"
                        ),
                    ));
                    return Err(fail(std::mem::take(errors)));
                }
            },
            EmitFrame::Combine { name, count } => {
                let taken: Vec<String> = operands
                    .drain(operands.len().saturating_sub(count)..)
                    .collect();
                operands.push(format!("{name}({})", taken.join(", ")));
            }
            EmitFrame::SubtractFromOne => {
                let operand = operands.pop().expect("the operand is there");
                operands.push(format!("(1 - {operand})"));
            }
        }
    }

    match operands.pop() {
        Some(formula) if operands.is_empty() => Ok(formula),
        _ => {
            errors.push(entry(
                "formula-not-expressible",
                None,
                "the emission of a condition did not produce one expression",
            ));
            Err(fail(std::mem::take(errors)))
        }
    }
}

/// The indicator of one comparison: the emission the module documentation gives, with the shapes
/// the Boolean cases take.
fn comparison_indicator(
    variable: &VariableName,
    operator: &ComparisonOperator,
    level: &Level,
    ids: &HashMap<&VariableName, u32>,
    model: &LogicalModel,
    target_max: u32,
    errors: &mut Vec<ReportEntry>,
) -> Result<String, ConversionError> {
    let read_variable = match model.find_variable(variable) {
        Some(read_variable) => read_variable,
        None => {
            errors.push(entry(
                "unknown-variable",
                Some(variable.clone()),
                "a condition names a variable the model does not define",
            ));
            return Err(fail(std::mem::take(errors)));
        }
    };
    let maximum = read_variable.max_level().value();
    let threshold = level.value();
    if threshold > maximum {
        errors.push(entry(
            "level-out-of-range",
            Some(variable.clone()),
            format!(
                "a condition compares the level of the variable with {threshold}, above its \
                 maximum level {maximum}"
            ),
        ));
        return Err(fail(std::mem::take(errors)));
    }
    let id = *ids
        .get(variable)
        .expect("every variable of the model has an id");

    // The indicator `[variable >= t]` for the threshold the operator asks for, and the
    // indicator of the next level up, where the operators that need it do.
    let (at_least, above) = match operator {
        ComparisonOperator::GreaterOrEqual => (threshold, threshold + 1),
        ComparisonOperator::Greater => (threshold + 1, threshold + 2),
        ComparisonOperator::LessOrEqual => (threshold + 1, threshold + 1),
        ComparisonOperator::Less => (threshold, threshold + 1),
        ComparisonOperator::Equal => (threshold, threshold + 1),
    };
    let Some(at_least_formula) = level_indicator(id, maximum, target_max, at_least) else {
        errors.push(entry(
            "formula-not-expressible",
            Some(variable.clone()),
            format!(
                "the indicator of a comparison of the variable needs constants above the ones \
                 the formulas of the format hold (its range is 0..={maximum}, the target's is \
                 0..={target_max})"
            ),
        ));
        return Err(fail(std::mem::take(errors)));
    };
    let above_formula = if above > maximum {
        None
    } else {
        match level_indicator(id, maximum, target_max, above) {
            Some(formula) => Some(formula),
            None => {
                errors.push(entry(
                    "formula-not-expressible",
                    Some(variable.clone()),
                    format!(
                        "the indicator of a comparison of the variable needs constants above \
                         the ones the formulas of the format hold (its range is 0..={maximum}, \
                         the target's is 0..={target_max})"
                    ),
                ));
                return Err(fail(std::mem::take(errors)));
            }
        }
    };

    Ok(match operator {
        ComparisonOperator::GreaterOrEqual => at_least_formula,
        ComparisonOperator::Greater => {
            if threshold + 1 > maximum {
                "0".to_string()
            } else {
                at_least_formula
            }
        }
        ComparisonOperator::LessOrEqual => {
            if threshold + 1 > maximum {
                "1".to_string()
            } else {
                format!("(1 - {})", above_formula.expect("checked above"))
            }
        }
        ComparisonOperator::Less => {
            if threshold == 0 {
                "0".to_string()
            } else {
                format!("(1 - {at_least_formula})")
            }
        }
        ComparisonOperator::Equal => match above_formula {
            Some(above_formula) => format!("({at_least_formula} - {above_formula})"),
            None => at_least_formula,
        },
    })
}

/// The indicator `[variable >= threshold]` of one variable whose range is `0..=maximum`: `1`
/// when the (normalized) level of the variable reaches the threshold, `0` when it does not.
///
/// The normalization of the source range into the target's range maps the level by the factor
/// `target_max / maximum`, so the comparison is the comparison of `Q - var(id) * K` with `0`,
/// where `K` is the width of the source range and `Q = (threshold - 1) * target_max + 1`. The
/// expression is `1` exactly when that difference is not negative, up to the rounding of the
/// decimal arithmetic — errors far below `1/2`, which the rounding of the output level removes.
///
/// `None` when the numbers do not fit the integer constants the format's formulas hold.
fn level_indicator(id: u32, maximum: u32, target_max: u32, threshold: u32) -> Option<String> {
    if threshold == 0 {
        return Some("1".to_string());
    }
    if threshold > maximum {
        return Some("0".to_string());
    }
    if maximum == 1 && target_max == 1 {
        // A Boolean variable of a Boolean target: its normalized level is the level itself.
        return Some(format!("var({id})"));
    }
    let scaled = i64::from(threshold - 1) * i64::from(target_max) + 1;
    let scaled = i32::try_from(scaled).ok()?;
    let width = i32::try_from(maximum).ok()?;
    Some(format!(
        "(1 - min(max((({scaled}) - (var({id}) * {width})), 0), 1))"
    ))
}

fn entry(code: &str, variable: Option<VariableName>, message: impl Into<String>) -> ReportEntry {
    ReportEntry::new(code, variable, message)
}

fn fail(errors: Vec<ReportEntry>) -> ConversionError {
    ConversionError::new(errors).expect("the errors are not empty")
}
