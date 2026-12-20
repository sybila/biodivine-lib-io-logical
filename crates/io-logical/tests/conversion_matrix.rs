//! The conversion matrix: every ordered pair of the eight formats, over stratified cohorts of
//! real models, with the update functions checked after every conversion round.
//!
//! # What the matrix is
//!
//! A conversion library is trustworthy when *every* pair of formats it supports converts both
//! ways and the models keep their dynamics. This test walks the full matrix: the eight formats
//! are `.aeon`, `.bnet`, BooleanNet, TabularQual, GINsim, MaBoSS, SBML-qual and BMA, and every
//! ordered pair `(A, B)` with `A != B` runs — that is `8 × 8 − 8 = 56` pairs per cohort (the
//! eight same-format pairs are the identity and carry no information).
//!
//! Each pair runs two rounds from a starting model `L`:
//!
//! 1. `L` is written to format `A` and read back, giving `L₁`. Every update function of `L₁`
//!    must select the same level in every state as the model `L` designates for round one (see
//!    below for the Boolean formats and multi-valued models).
//! 2. `L₁` is written to format `B` and read back, giving `L₂`. Every update function of `L₂`
//!    must select the same level as `L₁` does (again, see below).
//!
//! A pair *passes* when both rounds succeed and both comparisons hold. A pair gives an
//! *asserted error* when a round fails with exactly the error the cohort's documentation
//! predicts — the test asserts the error code, so an error nobody predicted fails the run.
//! Any other failure fails the run. The test prints one tally line per pair per cohort.
//!
//! # The options, uniformly
//!
//! Every conversion in the matrix runs with the same options: renaming allowed (a name a
//! target cannot express is rewritten injectively and reported) and dynamics allowed (what a
//! format cannot hold exactly is rewritten and reported; the rewrites preserve the level every
//! state selects). With renaming allowed, the round trip may rename variables; the comparison
//! therefore aligns the two models **by name**: a round that rewrote a name reports which name
//! to which (the `renamed` entries of its report), and the expected model takes that mapping —
//! exact whatever the order of the two models, which matters because a round trip through
//! `.aeon` (no variable list; its reader collects the variables in the order they first appear)
//! reorders them. A difference in the number of variables, or in the maximum levels, fails the
//! run: nothing may be dropped.
//!
//! # The comparison, per encoding
//!
//! - **Boolean models** (every maximum level is 1): the update functions are compared as BDDs
//!   over one state bit per variable (the test utility's encoding). For Boolean variables the
//!   bit reading is faithful whatever the structure of the conditions, so the comparison is
//!   sound for models of any size. An input (an unknown function nothing references) is read as
//!   the identity function on both sides; a function that is unknown on both sides agrees.
//! - **Multi-valued models to a multi-valued target**: the functions are compared by enumerating
//!   every state of the variables each function mentions (the target included) and selecting the
//!   level in it. This is sound whatever the structure of the conditions; the state space of one
//!   function of the cohorts is bounded (the test asserts a million states per function).
//! - **Multi-valued models to BMA**: the BMA format moves one level per step, and its round trip
//!   is exact under the *unary-state constraint* (the bits of a variable form a prefix), so the
//!   functions are compared as BDDs restricted to that constraint.
//! - **Multi-valued models to a Boolean target** (`.aeon`, `.bnet`, BooleanNet): under
//!   `Dynamics::Allow` the multi-valued-to-Boolean encoding replaces each variable `x` with
//!   maximum level `m` by Boolean variables `x_b1` to `x_bm`, the value of a state being the
//!   highest active bit. The round trip must then reproduce *that* model: the expected model for
//!   the comparison is `L.boolean_encoding()`, itself Boolean, so the comparison is the Boolean
//!   BDD one. (MaBoSS is Boolean by definition and does not apply the encoding: a multi-valued
//!   model is the error `multi-level-variable` under every option.)
//!
//! # The cohorts
//!
//! - **boolean** — the Boolean models of the corpus, each started from its `model.aeon`. The
//!   cohort is the stratified subset recorded in the test's documentation below, chosen to carry
//!   the hard cases of the corpus: the models whose expression chains nest deeper than the SBML
//!   library's validation guard, the deepest chain models, the models whose `.bnet` export lost
//!   an unreferenced input, the largest models by variable count, and models with inputs and
//!   with many regulations. The full 285-model coverage of each single format lives in the
//!   per-format corpus suites (`corpus_convert`, `sbml_corpus`, `bma_corpus`, `maboss_corpus`,
//!   `ginsim_corpus`); the matrix multiplies every model by 56 pairs, and the run time of the
//!   full cohort is recorded in the run's notes together with the measurement behind the
//!   subset.
//! - **multivalued-sbml** — all 51 multi-valued SBML-qual models of the corpus, each started
//!   from its SBML file. This cohort exercises the multi-valued paths of every pair: the
//!   disjointness rewrites, the Boolean encoding of the Boolean targets, the one-level-per-step
//!   behaviour of BMA and the `multi-level-variable` refusal of MaBoSS.
//! - **ginsim** — all GINsim models of the corpus (`reference/corpus/ginsim/`), each started
//!   from its `.zginml` archive: 50 multi-valued, 36 Boolean, models with several edges between
//!   the same nodes, models whose names are not valid SBML identifiers (the renaming path) and
//!   models with variables that carry no rule.
//! - **maboss** — the MaBoSS reference models that convert to a common model: of the 45 `.bnd`
//!   files of the reference tree, 24 convert (the other 21 give the specific import errors the
//!   MaBoSS reference suite pins — a parameter without a value, an interpreted call, a file the
//!   reference itself refuses, or text that is not valid UTF-8 — and cannot start a matrix).
//!
//! A model whose starting function holds more than [`MAX_START_TERMS`] terms is excluded from
//! its cohort, with its term count printed: the disjointness rewrite and the multi-valued-to-
//! Boolean encoding build the masked condition of every term from the disjunction of all the
//! earlier ones, and their work grows with the square of the number of terms — the merged GINsim
//! functions of the corpus's cell-cycle models hold a few thousand terms and allocate tens of
//! gigabytes under those rewrites, while the models at the budget stay under a couple of
//! gigabytes. The exclusion list is asserted in both directions, so a corpus model that grows
//! above the budget fails the run until the list is updated with a reason; the per-format corpus
//! suites, which round-trip every model of every format without those rewrites, still cover the
//! excluded models.
//!
//! # Run it in release mode
//!
//! The matrix is heavy: the corpus holds models of several megabytes and the comparisons walk
//! deep conditions. Run it with
//!
//! ```text
//! BIODIVINE_CORPUS=/path/to/corpus \
//! CONVERSION_MATRIX_REQUIRE=1 \
//! cargo test -p biodivine-lib-io-logical --all-features --release \
//!     --test conversion_matrix -- --nocapture
//! ```
//!
//! The test needs the corpus and the MaBoSS reference tree (`BIODIVINE_MABOSS`, default
//! `/sandbox/reference/MaBoSS`), and self-skips with a printed message when either is absent;
//! `CONVERSION_MATRIX_REQUIRE=1` turns that skip into a failure, so a self-skipped acceptance
//! test is not a passed test. The measurement knobs `CONVERSION_MATRIX_MODELS` (a
//! comma-separated list of model ids, applied to every cohort) and `CONVERSION_MATRIX_COHORTS`
//! (a comma-separated list of cohort names) exist for timing experiments and narrow the run; the
//! default run uses every cohort in full. The cohorts run on their own threads, the models of
//! a cohort on a few worker threads, and the pairs of one model on a few more — the three levels
//! are independent of each other and the run is heavy — and the outcomes are merged in the
//! order of the models and of the pairs, so the printed tallies are deterministic whatever order
//! the workers finish in. The run needs memory for the heaviest models of all four cohorts at
//! once (tens of gigabytes on the corpus's own models).

#![cfg(all(
    feature = "aeon",
    feature = "bnet",
    feature = "booleannet",
    feature = "tabular-qual",
    feature = "ginsim",
    feature = "maboss",
    feature = "sbml",
    feature = "bma"
))]

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};

use biodivine_lib_bdd::Bdd;
use biodivine_lib_io_aeon::AeonModel;
use biodivine_lib_io_bma::BmaModel;
use biodivine_lib_io_bnet::BnetModel;
use biodivine_lib_io_booleannet::BooleannetModel;
use biodivine_lib_io_ginsim::GinsimModel;
use biodivine_lib_io_logical::{
    ComparisonOperator, Condition, ConversionOptions, Dynamics, Level, LogicalModel, Renaming,
    Term, UpdateFunction, VariableName, aeon, bma, bnet, booleannet, ginsim, maboss, sbml,
    tabular_qual,
};
use biodivine_lib_io_maboss::MaBoSSModel;
use biodivine_lib_io_tabular_qual::TabularQualModel;
use biodivine_lib_sbml::Sbml;
use common::{functions_equal_agreed_unknowns, shared_level_bdds};

/// The largest state space the per-variable enumeration compares: the product of the domains of
/// the variables one function mentions. The GINsim semantics corpus test pins the largest
/// per-function state space of the corpus at 18,432; the bound leaves room and refuses a model
/// that grows beyond it rather than comparing it slowly.
const MAX_ENUMERATED_STATES: u64 = 1_000_000;

// The matrix reads BMA models with the import limit's DEFAULT, not a raised one. A raised
// limit lets the reading of a large multi-valued function table succeed, but the conditions it
// reads back grow with the table (one row conjunction per state), and every pair that continues
// from such a model then writes and compares those conditions: measured on corpus model 152, a
// single pair took 33 minutes under a raised limit. With the default limit a model whose table
// exceeds it gives the specific error `function-table-too-large`, which the matrix asserts (the
// prediction is `bma_table_bound`); the raisable limit itself is verified by the converter's
// fixture tests and by the BMA library's comparison gate, which reads real multi-valued models
// within a raised limit.

// ---------------------------------------------------------------------------------------------
// The formats and the pairs
// ---------------------------------------------------------------------------------------------

/// One of the eight formats of the matrix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Format {
    Aeon,
    Bnet,
    Booleannet,
    TabularQual,
    Ginsim,
    MaBoSS,
    Sbml,
    Bma,
}

const FORMATS: [Format; 8] = [
    Format::Aeon,
    Format::Bnet,
    Format::Booleannet,
    Format::TabularQual,
    Format::Ginsim,
    Format::MaBoSS,
    Format::Sbml,
    Format::Bma,
];

impl Format {
    fn name(self) -> &'static str {
        match self {
            Format::Aeon => ".aeon",
            Format::Bnet => ".bnet",
            Format::Booleannet => "BooleanNet",
            Format::TabularQual => "TabularQual",
            Format::Ginsim => "GINsim",
            Format::MaBoSS => "MaBoSS",
            Format::Sbml => "SBML-qual",
            Format::Bma => "BMA",
        }
    }

    /// The formats that are Boolean: under `Dynamics::Allow` a multi-valued model reaches them
    /// through the multi-valued-to-Boolean encoding.
    fn is_boolean(self) -> bool {
        matches!(
            self,
            Format::Aeon | Format::Bnet | Format::Booleannet | Format::MaBoSS
        )
    }

    /// Every ordered pair of distinct formats: `8 × 8 − 8 = 56`. The same-format pairs are the
    /// identity and are not part of the matrix.
    fn ordered_pairs() -> Vec<(Format, Format)> {
        let mut pairs = Vec::new();
        for a in FORMATS {
            for b in FORMATS {
                if a != b {
                    pairs.push((a, b));
                }
            }
        }
        assert_eq!(pairs.len(), 56, "8 formats give 8×8−8 = 56 ordered pairs");
        pairs
    }
}

impl fmt::Display for Format {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

// ---------------------------------------------------------------------------------------------
// The rounds: writing a model to a format and reading it back
// ---------------------------------------------------------------------------------------------

/// The outcome of one successful round: the model it produced, and the names the conversion
/// rewrote — the source and the target of every `renamed` entry of the report. A comparison that
/// needs the two models aligned by name takes the mapping from here: it is exactly the mapping
/// the conversion applied, whatever the order of the models and whatever the format.
#[derive(Debug, Clone)]
struct Round {
    model: LogicalModel,
    renames: Vec<(String, String)>,
}

/// The (source, target) pairs of the report's `renamed` entries, in the order of the report. The
/// entry carries the source as its variable and the target in its message, whose format this
/// test writes and asserts here.
fn rename_pairs(report: &biodivine_lib_io_logical::ConversionReport) -> Vec<(String, String)> {
    report
        .entries()
        .iter()
        .filter(|entry| entry.code() == "renamed")
        .map(|entry| {
            let source = entry
                .variable()
                .expect("a renamed entry carries the source name")
                .to_string();
            let message = entry.message();
            let parts: Vec<&str> = message.split('`').collect();
            assert!(
                parts.len() >= 5 && parts[1] == source,
                "the renamed entry's message carries both names: {message:?}"
            );
            (source, parts[3].to_string())
        })
        .collect()
}

/// Why a round did not produce a model: the conversion refused, the written text does not
/// parse, or the written parts do not read. The codes are the format's own diagnostic codes.
#[derive(Debug, Clone)]
struct RoundError {
    codes: Vec<String>,
    message: String,
}

impl RoundError {
    fn conversion(entries: &[biodivine_lib_io_logical::ReportEntry]) -> Self {
        RoundError {
            codes: entries
                .iter()
                .map(|entry| entry.code().to_owned())
                .collect(),
            message: entries
                .first()
                .map(|entry| entry.message().to_owned())
                .unwrap_or_default(),
        }
    }

    fn other(code: &str, message: String) -> Self {
        RoundError {
            codes: vec![code.to_owned()],
            message,
        }
    }
}

/// Writes `model` to `format`, serialises it the way the format's files are written, reads it
/// back and converts the result to a common model. This is one round of the matrix.
fn round_trip(
    format: Format,
    model: &LogicalModel,
    options: &ConversionOptions,
) -> Result<Round, RoundError> {
    let conversion_error =
        |entries: &[biodivine_lib_io_logical::ReportEntry]| RoundError::conversion(entries);
    match format {
        Format::Aeon => {
            let conversion = aeon::from_logical(model, options)
                .map_err(|error| conversion_error(error.entries()))?;
            let renames = rename_pairs(conversion.report());
            let written = conversion.into_value();
            let text = written.to_string();
            let read = AeonModel::parse(&text)
                .map_err(|error| RoundError::other("parse", error.to_string()))?
                .into_value();
            aeon::to_logical(&read)
                .map(|conversion| Round {
                    model: conversion.into_value(),
                    renames,
                })
                .map_err(|error| conversion_error(error.entries()))
        }
        Format::Bnet => {
            let conversion = bnet::from_logical(model, options)
                .map_err(|error| conversion_error(error.entries()))?;
            let renames = rename_pairs(conversion.report());
            let written = conversion.into_value();
            let text = written.to_string();
            let read = BnetModel::parse(&text)
                .map_err(|error| RoundError::other("parse", error.to_string()))?
                .into_value();
            bnet::to_logical(&read)
                .map(|conversion| Round {
                    model: conversion.into_value(),
                    renames,
                })
                .map_err(|error| conversion_error(error.entries()))
        }
        Format::Booleannet => {
            let conversion = booleannet::from_logical(model, options)
                .map_err(|error| conversion_error(error.entries()))?;
            let renames = rename_pairs(conversion.report());
            let written = conversion.into_value();
            let text = written.to_string();
            let read = BooleannetModel::parse(&text)
                .map_err(|error| RoundError::other("parse", error.to_string()))?
                .into_value();
            booleannet::to_logical(&read)
                .map(|conversion| Round {
                    model: conversion.into_value(),
                    renames,
                })
                .map_err(|error| conversion_error(error.entries()))
        }
        Format::TabularQual => {
            let conversion = tabular_qual::from_logical(model, options)
                .map_err(|error| conversion_error(error.entries()))?;
            let renames = rename_pairs(conversion.report());
            let written = conversion.into_value();
            // The sectioned text form of the spreadsheet directory: the parse/Display pair of
            // the crate, so `parse(m.to_string()) == m` and no file system is touched.
            let text = written.to_string();
            let read = TabularQualModel::parse(&text)
                .map_err(|error| RoundError::other("parse", error.to_string()))?
                .into_value();
            tabular_qual::to_logical(&read)
                .map(|conversion| Round {
                    model: conversion.into_value(),
                    renames,
                })
                .map_err(|error| conversion_error(error.entries()))
        }
        Format::Ginsim => {
            let conversion = ginsim::from_logical(model, options)
                .map_err(|error| conversion_error(error.entries()))?;
            let renames = rename_pairs(conversion.report());
            let written = conversion.into_value();
            let bytes = written.write_bytes();
            let read = GinsimModel::read_bytes(&bytes)
                .map_err(|error| RoundError::other("read", error.to_string()))?
                .into_value();
            ginsim::to_logical(&read)
                .map(|conversion| Round {
                    model: conversion.into_value(),
                    renames,
                })
                .map_err(|error| conversion_error(error.entries()))
        }
        Format::MaBoSS => {
            let conversion = maboss::from_logical(model, options)
                .map_err(|error| conversion_error(error.entries()))?;
            let renames = rename_pairs(conversion.report());
            let written = conversion.into_value();
            let parts = written.write_parts();
            let read = MaBoSSModel::read_parts(parts)
                .map_err(|error| RoundError::other("parse", error.to_string()))?
                .into_value();
            maboss::to_logical(&read)
                .map(|conversion| Round {
                    model: conversion.into_value(),
                    renames,
                })
                .map_err(|error| conversion_error(error.entries()))
        }
        Format::Sbml => {
            let conversion = sbml::from_logical(model, options)
                .map_err(|error| conversion_error(error.entries()))?;
            let renames = rename_pairs(conversion.report());
            let written = conversion.into_value();
            // The written document is serialized and read again; the matrix compares functions,
            // it does not validate the document (the SBML library's validation walk has a depth
            // guard the corpus's deepest models exceed — a library limit, not a document fault).
            let text = written
                .to_xml_string()
                .map_err(|error| RoundError::other("write", error.to_string()))?;
            let read = Sbml::read_str(&text)
                .map_err(|error| RoundError::other("read", error.to_string()))?;
            sbml::to_logical(&read)
                .map(|conversion| Round {
                    model: conversion.into_value(),
                    renames,
                })
                .map_err(|error| conversion_error(error.entries()))
        }
        Format::Bma => {
            let conversion = bma::from_logical(model, options)
                .map_err(|error| conversion_error(error.entries()))?;
            let renames = rename_pairs(conversion.report());
            let written = conversion.into_value();
            let text = written
                .to_json_string()
                .map_err(|error| RoundError::other("write", error.to_string()))?;
            let read = BmaModel::from_json_string(&text)
                .map_err(|error| RoundError::other("read", error.to_string()))?;
            bma::to_logical(&read)
                .map(|conversion| Round {
                    model: conversion.into_value(),
                    renames,
                })
                .map_err(|error| conversion_error(error.entries()))
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The comparison
// ---------------------------------------------------------------------------------------------

/// The outcome of comparing two models after a round: `Ok(())` when every update function
/// selects the same level wherever the comparison ranges, `Err` with the first difference.
fn compare_models(
    expected: &LogicalModel,
    result: &LogicalModel,
    renames: &[(String, String)],
    mode: ComparisonMode,
    context: &str,
) -> Result<(), String> {
    if expected.variables().len() != result.variables().len() {
        return Err(format!(
            "{context}: the round produced {} variables, the model it was written from has {}",
            result.variables().len(),
            expected.variables().len()
        ));
    }
    // The comparison matches variables by name, so the two models need the same names. When the
    // two name sets are equal there is nothing to align and the comparison matches by name
    // whatever the order of the two models. When a round trip rewrote a name, the report says
    // which name to which — the mapping the conversion applied, exact whatever the order — and
    // the expected model takes it by name. (A positional alignment is not an option: a round
    // trip through a format without a variable list — `.aeon` collects its variables in the
    // order they first appear — reorders them, and the positional mapping would then map the
    // wrong names to each other and rewrite the conditions through the wrong references.)
    let expected_names: BTreeSet<String> = expected
        .variables()
        .iter()
        .map(|variable| variable.identifier().to_string())
        .collect();
    let result_names: BTreeSet<String> = result
        .variables()
        .iter()
        .map(|variable| variable.identifier().to_string())
        .collect();
    let aligned = if expected_names == result_names {
        expected.clone()
    } else {
        rename_by_name_map(expected, renames)
    };
    for variable in aligned.variables() {
        let other = result
            .find_variable(variable.identifier())
            .expect("the aligned names are the result's names");
        if variable.max_level() != other.max_level() {
            return Err(format!(
                "{context}: `{}` has maximum level {} after the round and {} before it",
                variable.identifier(),
                other.max_level().value(),
                variable.max_level().value()
            ));
        }
    }

    let expected_multivalued = is_multivalued(expected);
    let result_multivalued = is_multivalued(result);
    match mode {
        ComparisonMode::BooleanBdd => {
            if expected_multivalued || result_multivalued {
                return Err(format!(
                    "{context}: the Boolean comparison was asked for multi-valued models"
                ));
            }
            match functions_equal_agreed_unknowns(&aligned, result) {
                Ok(None) => Ok(()),
                Ok(Some(variable)) => Err(format!(
                    "{context}: the update function of `{variable}` differs after the round"
                )),
                Err(error) => Err(format!(
                    "{context}: the models cannot be compared as BDDs: {}",
                    error.message()
                )),
            }
        }
        ComparisonMode::UnaryBdd => {
            if !expected_multivalued || !result_multivalued {
                return Err(format!(
                    "{context}: the unary-state comparison was asked for Boolean models"
                ));
            }
            functions_equal_unary(&aligned, result, context)
        }
        ComparisonMode::EnumerateStates => {
            if !expected_multivalued || !result_multivalued {
                return Err(format!(
                    "{context}: the state-enumeration comparison was asked for Boolean models"
                ));
            }
            enumerate_comparison(&aligned, result, context)
        }
    }
}

/// How the functions of two models are compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ComparisonMode {
    /// The BDD encoding over one state bit per Boolean variable; sound for Boolean models of
    /// any size.
    BooleanBdd,
    /// The BDD encoding restricted to the unary states; the exactness BMA guarantees.
    UnaryBdd,
    /// Every state of the variables each function mentions, enumerated; sound whatever the
    /// structure of the conditions.
    EnumerateStates,
}

/// True when some variable has a maximum level above 1.
fn is_multivalued(model: &LogicalModel) -> bool {
    model
        .variables()
        .iter()
        .any(|variable| variable.max_level().value() > 1)
}

/// The comparison mode a round through `format` needs, from the model the round was written
/// from and the model it produced.
fn comparison_mode(source: &LogicalModel, result: &LogicalModel, format: Format) -> ComparisonMode {
    if !is_multivalued(source) && !is_multivalued(result) {
        ComparisonMode::BooleanBdd
    } else if is_multivalued(source) && is_multivalued(result) && format == Format::Bma {
        ComparisonMode::UnaryBdd
    } else if is_multivalued(source) && is_multivalued(result) {
        ComparisonMode::EnumerateStates
    } else {
        // A multi-valued model cannot become Boolean without the encoding (the matrix applies
        // it, so the expected model is the encoding itself and this arm is unreachable); and a
        // Boolean model never becomes multi-valued.
        unreachable!(
            "a round changes the level structure only through the encoding, which the caller \
             applies to the expected model"
        )
    }
}

/// Applies a (source, target) mapping to a model by name: the names the mapping holds are the
/// ones to rewrite, and every other name stays. The predicate of
/// [`LogicalModel::rename_invalid_names`] says which names are valid, and valid names are kept,
/// so the predicate here is "the name is not in the mapping" and a proposal — a target, which is
/// no name of the mapping — passes it. The references inside the conditions and the regulations
/// follow the names.
fn rename_by_name_map(model: &LogicalModel, renames: &[(String, String)]) -> LogicalModel {
    let map: BTreeMap<String, String> = renames.iter().cloned().collect();
    let rewriting = model
        .rename_invalid_names(
            |name| !map.contains_key(name),
            |name| {
                map.get(name)
                    .cloned()
                    .unwrap_or_else(|| panic!("the rename mapping holds every name, not `{name}`"))
            },
        )
        .unwrap_or_else(|error| panic!("the name alignment failed: {error}"));
    rewriting.model().clone()
}

/// The BDD comparison of two multi-valued models under the unary-state constraint: the bits of
/// every variable form a prefix (bit `k` set implies bit `k−1` set), and within it the
/// "selected level ≥ k" BDDs of the two models agree. This is the exactness the BMA format
/// guarantees on its round trips (it moves one level per step).
fn functions_equal_unary(
    first: &LogicalModel,
    second: &LogicalModel,
    context: &str,
) -> Result<(), String> {
    let encoding = shared_level_bdds(first, second).map_err(|error| {
        format!(
            "{context}: the models cannot be compared as BDDs: {}",
            error.message()
        )
    })?;
    let mut constraint: Bdd = encoding.variables.mk_true();
    for bits in &encoding.bits {
        for pair in bits.windows(2) {
            let higher = encoding.variables.mk_literal(pair[1], true);
            let lower = encoding.variables.mk_literal(pair[0], true);
            constraint = constraint.and(&higher.imp(&lower));
        }
    }
    let false_bdd = encoding.variables.mk_false();
    for (index, variable) in first.variables().iter().enumerate() {
        for (level, (one, other)) in encoding.first[index]
            .iter()
            .zip(encoding.second[index].iter())
            .enumerate()
        {
            if constraint.and(&one.xor(other)) != false_bdd {
                return Err(format!(
                    "{context}: the update function of `{}` differs at selected level {} in a \
                     unary state",
                    variable.identifier(),
                    level + 1
                ));
            }
        }
    }
    Ok(())
}

/// The per-variable state enumeration: for every variable, every state of the variables its two
/// functions mention (the variable itself included), the level each function selects must be
/// the same. The counterpart of a variable is found by name, whatever the order of the two
/// models. A function that is unknown on both sides agrees — a GINsim node without a rule is
/// unknown on both sides of its round trip. An input (unknown with nothing referencing it) is
/// read as the identity function, the reading every comparison of this test uses; an unknown
/// function that is not an input on one side and a function on the other is a difference, not a
/// normalization.
fn enumerate_comparison(
    first: &LogicalModel,
    second: &LogicalModel,
    context: &str,
) -> Result<(), String> {
    for variable in first.variables() {
        let name = variable.identifier();
        let other = second
            .find_variable(name)
            .ok_or_else(|| format!("{context}: `{name}` is missing after the round"))?;
        let one = normalized_function(first, variable.update_function(), name)?;
        let two = normalized_function(second, other.update_function(), name)?;
        match (one, two) {
            // Both sides have no update function: they agree whatever the input status (the
            // doc comment of `Normalized` explains when the status itself may differ).
            (Normalized::Input | Normalized::Partial, Normalized::Input | Normalized::Partial) => {
                continue;
            }
            (Normalized::Function(one), Normalized::Function(two)) => {
                compare_function_states(first, second, name, &one, &two, context)?;
            }
            // An input against a function: the identity reading of the input.
            (Normalized::Input, Normalized::Function(two)) => {
                let identity = identity_function(first, name);
                compare_function_states(first, second, name, &identity, &two, context)?;
            }
            (Normalized::Function(one), Normalized::Input) => {
                let identity = identity_function(second, name);
                compare_function_states(first, second, name, &one, &identity, context)?;
            }
            // A function on one side and an unknown function that is not an input on the other:
            // the two sides disagree about whether the variable has dynamics at all.
            (Normalized::Partial, Normalized::Function(_))
            | (Normalized::Function(_), Normalized::Partial) => {
                return Err(format!(
                    "{context}: the update function of `{name}` is unknown and the variable is \
                     not an input on one side of the round, and a function on the other, so \
                     there is no function to compare"
                ));
            }
        }
    }
    Ok(())
}

/// The comparison of one variable's two functions over the states of the variables they mention.
fn compare_function_states(
    first: &LogicalModel,
    second: &LogicalModel,
    name: &VariableName,
    one: &UpdateFunction,
    two: &UpdateFunction,
    context: &str,
) -> Result<(), String> {
    let target = name.to_string();
    let (Some(terms), Some(default)) = (one.terms(), one.default_level()) else {
        return Err(format!("{context}: `{target}` has no function to compare"));
    };
    let other_terms = two
        .terms()
        .ok_or_else(|| format!("{context}: `{target}` lost its function after the round"))?;
    let other_default = two
        .default_level()
        .ok_or_else(|| format!("{context}: `{target}` lost its default after the round"))?;
    let states = mentioned_states(first, second, &target, one, other_terms)?;
    for state in &states {
        let level_one = select(terms, default, state);
        let level_two = select(other_terms, other_default, state);
        if level_one != level_two {
            let witness: Vec<String> = state
                .iter()
                .map(|(var, level)| format!("{var}={level}"))
                .collect();
            return Err(format!(
                "{context}: the update function of `{target}` selects level {level_one} in the \
                 state [{}] and level {level_two} after the round",
                witness.join(", ")
            ));
        }
    }
    Ok(())
}

/// The function of one variable as the comparison reads it. The three cases:
///
/// - [`Normalized::Function`] — a specified function, as it is;
/// - [`Normalized::Input`] — an unknown function with nothing regulating it. An input is read as
///   its identity function when the other side has one (a round that writes the identity —
///   `.bnet`, BooleanNet, BMA, MaBoSS under the identity handling — compares against a round
///   that keeps the input flag — GINsim, SBML-qual, TabularQual), and as "no function" when both
///   sides have none;
/// - [`Normalized::Partial`] — an unknown function with something regulating it: "no function".
///
/// Two sides without a function agree whatever their input status: the comparison checks the
/// update functions, and a variable whose function is unknown on both sides has no function to
/// differ. The status itself can differ between the sides — the SBML-qual converter drops a
/// regulation whose target has no transition (a species with no transition cannot carry a
/// regulation input — the format has no other place for it) and reports it, which turns a
/// partially specified variable into an input; the function is unknown on both sides either way.
enum Normalized {
    Input,
    Partial,
    Function(UpdateFunction),
}

fn normalized_function(
    model: &LogicalModel,
    function: &UpdateFunction,
    name: &VariableName,
) -> Result<Normalized, String> {
    match function {
        UpdateFunction::Specified { .. } => Ok(Normalized::Function(function.clone())),
        UpdateFunction::Unknown if model.is_input(name) => Ok(Normalized::Input),
        UpdateFunction::Unknown => Ok(Normalized::Partial),
    }
}

/// The identity function of an input: the level is kept — `x >= k` for every level `k`, default 0.
fn identity_function(model: &LogicalModel, name: &VariableName) -> UpdateFunction {
    let maximum = model
        .find_variable(name)
        .expect("the variable exists")
        .max_level()
        .value();
    let terms: Vec<Term> = (1..=maximum)
        .map(|level| {
            Term::new(
                Level::new(level),
                Condition::Comparison {
                    variable: name.clone(),
                    operator: ComparisonOperator::GreaterOrEqual,
                    level: Level::new(level),
                },
            )
        })
        .collect();
    UpdateFunction::Specified {
        terms,
        default_level: Level::new(0),
    }
}

/// Every state of the variables the two functions of one variable mention (the target included),
/// as level assignments. The mixed-radix enumeration of the GINsim corpus comparison.
fn mentioned_states(
    first: &LogicalModel,
    second: &LogicalModel,
    target: &str,
    first_function: &UpdateFunction,
    second_terms: &[Term],
) -> Result<Vec<BTreeMap<String, u32>>, String> {
    let mut mentioned: BTreeMap<String, ()> = BTreeMap::new();
    mentioned.insert(target.to_string(), ());
    collect_mentions(first_function, &mut mentioned);
    for term in second_terms {
        collect_mentions_function_terms(term, &mut mentioned);
    }
    let domain_of = |model: &LogicalModel, name: &str| -> Option<u32> {
        model
            .find_variable(&VariableName::new(name.to_string()).expect("a name"))
            .map(|variable| variable.max_level().value() + 1)
    };
    let names: Vec<&str> = mentioned.keys().map(String::as_str).collect();
    let mut domains: Vec<u32> = Vec::new();
    for name in &names {
        let domain = domain_of(first, name).or_else(|| domain_of(second, name));
        match domain {
            Some(domain) => domains.push(domain),
            None => {
                return Err(format!(
                    "the condition of `{target}` names `{name}`, which the \
                 models do not define"
                ));
            }
        }
    }
    let total: u64 = domains.iter().map(|domain| u64::from(*domain)).product();
    if total > MAX_ENUMERATED_STATES {
        return Err(format!(
            "the state space of `{target}` has {total} states, above the {MAX_ENUMERATED_STATES} \
             the enumeration compares"
        ));
    }
    let mut states = Vec::with_capacity(usize::try_from(total).expect("the states fit"));
    let mut counter = vec![0u32; names.len()];
    for _ in 0..total {
        let state: BTreeMap<String, u32> = names
            .iter()
            .zip(counter.iter())
            .map(|(name, value)| ((*name).to_string(), *value))
            .collect();
        states.push(state);
        let mut position = 0;
        while position < names.len() {
            counter[position] += 1;
            if counter[position] < domains[position] {
                break;
            }
            counter[position] = 0;
            position += 1;
        }
    }
    Ok(states)
}

fn collect_mentions(function: &UpdateFunction, out: &mut BTreeMap<String, ()>) {
    if let Some(terms) = function.terms() {
        for term in terms {
            collect_condition_mentions(term.condition(), out);
        }
    }
}

fn collect_mentions_function_terms(term: &Term, out: &mut BTreeMap<String, ()>) {
    collect_condition_mentions(term.condition(), out);
}

fn collect_condition_mentions(condition: &Condition, out: &mut BTreeMap<String, ()>) {
    match condition {
        Condition::Comparison { variable, .. } => {
            out.insert(variable.to_string(), ());
        }
        Condition::And(conditions) | Condition::Or(conditions) => {
            for condition in conditions {
                collect_condition_mentions(condition, out);
            }
        }
        Condition::Not(inner) => collect_condition_mentions(inner, out),
        Condition::True | Condition::False => {}
        Condition::Call { arguments, .. } => {
            for argument in arguments {
                collect_condition_mentions(argument, out);
            }
        }
    }
}

/// The level a function selects in a state: the first term whose condition holds wins, and the
/// default level when no term holds.
fn select(
    terms: &[Term],
    default: biodivine_lib_io_logical::Level,
    state: &BTreeMap<String, u32>,
) -> u32 {
    for term in terms {
        if evaluate_condition(term.condition(), state) {
            return term.level().value();
        }
    }
    default.value()
}

fn evaluate_condition(condition: &Condition, state: &BTreeMap<String, u32>) -> bool {
    match condition {
        Condition::True => true,
        Condition::False => false,
        Condition::Comparison {
            variable,
            operator,
            level,
        } => {
            let value = state
                .get(variable.as_str())
                .unwrap_or_else(|| panic!("the state holds every mentioned variable"));
            let bound = level.value();
            match operator {
                ComparisonOperator::Less => value < &bound,
                ComparisonOperator::LessOrEqual => value <= &bound,
                ComparisonOperator::Equal => value == &bound,
                ComparisonOperator::GreaterOrEqual => value >= &bound,
                ComparisonOperator::Greater => value > &bound,
            }
        }
        Condition::And(conditions) => conditions.iter().all(|c| evaluate_condition(c, state)),
        Condition::Or(conditions) => conditions.iter().any(|c| evaluate_condition(c, state)),
        Condition::Not(inner) => !evaluate_condition(inner, state),
        Condition::Call { .. } => {
            panic!("the cohorts hold no uninterpreted function calls")
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The cohorts
// ---------------------------------------------------------------------------------------------

/// One model of a cohort: its id, its starting common model and whether it is multi-valued.
struct CohortModel {
    id: String,
    model: LogicalModel,
    /// The largest number of terms of any update function of the model.
    max_terms: usize,
}

impl CohortModel {
    fn new(id: String, model: LogicalModel) -> Self {
        let max_terms = model
            .variables()
            .iter()
            .filter_map(|variable| variable.update_function().terms())
            .map(|terms| terms.len())
            .max()
            .unwrap_or(0);
        CohortModel {
            id,
            model,
            max_terms,
        }
    }
}

/// The largest number of terms a starting function of the matrix may hold. Two measured
/// behaviours of the corpus's merged GINsim functions — the level-wise maximum of the parameter
/// table and the expression rules — make the conversions of a model above the budget impossible
/// or impractical: the disjointness rewrite (the TabularQual, SBML-qual and BMA exports) and the
/// multi-valued-to-Boolean encoding build the masked condition of every term from the disjunction
/// of all the earlier ones, so their work and memory grow with the square of the number of terms
/// (a function of 5,172 terms allocates over 100 GB), and the encoded expressions of a function
/// of a few hundred terms with large conditions nest deeper than the Boolean formats' limit of
/// 1,000,000 groupings (measured: a 24 MB expression the formats refuse) while their MaBoSS
/// derivation exceeds the alias-expansion limit. Both are recorded in the run's notes as
/// properties of the converters and the formats, not of the matrix. Models above the budget are
/// excluded from the matrix and listed with their term count — `EXCLUDED_MODELS` below, asserted
/// in both directions so the list cannot go stale; their conversions are covered by the per-
/// format corpus suites, which round-trip every model of every format.
const MAX_START_TERMS: usize = 500;

/// The models the budget excludes, per cohort: the cohort name and the model ids, each holding a
/// function of more than [`MAX_START_TERMS`] terms. The test asserts that the exclusion list is
/// exactly this: a corpus model that grows above the budget (or one that shrinks below it) fails
/// the run until the list is updated with a reason.
const EXCLUDED_MODELS: &[(&str, &[&str])] = &[
    // The cell-cycle and signalling models of the GINsim corpus, whose merged functions (the
    // level-wise maximum of the parameter table and the expression rules) hold hundreds to
    // thousands of terms: 146 (`Sic1`, 5,172), 152 (`cROS`, 3,324), 159 (`Cdc6`, 5,172),
    // 089 (`p53`, 766) and 156 (`STAT3`, 1,011). The first three allocate over 100 GB under the
    // disjointness and encoding rewrites (quadratic in the number of terms); the last two write,
    // under the encoding, expressions whose nesting exceeds the Boolean formats' limit of
    // 1,000,000 groupings (measured: a 24 MB expression) and whose MaBoSS derivation exceeds the
    // alias-expansion limit — the formats refuse them, and the matrix asserts nothing about
    // them. The per-format corpus suites round-trip every one of these models.
    ("ginsim", &["089", "146", "152", "156", "159"]),
];

/// A named set of models the matrix walks.
struct Cohort {
    name: &'static str,
    models: Vec<CohortModel>,
    /// The models the term budget excluded, with their term count.
    excluded: Vec<(String, usize)>,
}

/// Splits a cohort's models at the term budget: the models at or below it run, the models above
/// it are excluded and reported.
fn split_by_budget(name: &'static str, models: Vec<CohortModel>) -> Cohort {
    let (mut kept, mut excluded) = (Vec::new(), Vec::new());
    for model in models {
        if model.max_terms > MAX_START_TERMS {
            excluded.push((model.id.clone(), model.max_terms));
        } else {
            kept.push(model);
        }
    }
    if !excluded.is_empty() {
        println!(
            "cohort `{name}`: {} models hold a function of more than {MAX_START_TERMS} terms \
             and are excluded (the disjointness and encoding rewrites are quadratic in the number \
             of terms):",
            excluded.len()
        );
        for (id, terms) in &excluded {
            println!("  {id}: {terms} terms");
        }
    }
    // The exclusion list is asserted against the documented one, in both directions — unless a
    // measurement filter has already narrowed the cohort, where the list says nothing.
    if measurement_filter().is_none() {
        assert_excluded_list(name, &excluded);
    }
    Cohort {
        name,
        models: kept,
        excluded,
    }
}

fn assert_excluded_list(name: &'static str, excluded: &[(String, usize)]) {
    let documented = EXCLUDED_MODELS
        .iter()
        .find(|(cohort, _)| *cohort == name)
        .map(|(_, ids)| *ids)
        .unwrap_or(&[]);
    let mut excluded_ids: Vec<&str> = excluded.iter().map(|(id, _)| id.as_str()).collect();
    excluded_ids.sort_unstable();
    let mut documented_ids: Vec<&str> = documented.to_vec();
    documented_ids.sort_unstable();
    assert_eq!(
        excluded_ids, documented_ids,
        "the models above the term budget of {MAX_START_TERMS} changed; update the documented \
         exclusion list with a reason"
    );
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

/// The models the measurement knob names, or `None` for the full cohort.
fn measurement_filter() -> Option<Vec<String>> {
    std::env::var("CONVERSION_MATRIX_MODELS").ok().map(|value| {
        value
            .split(',')
            .map(|id| id.trim().to_string())
            .filter(|id| !id.is_empty())
            .collect()
    })
}

/// The cohorts the measurement knob names, or all of them. `CONVERSION_MATRIX_MODELS` narrows
/// every cohort to the named model ids; `CONVERSION_MATRIX_COHORTS` narrows the run to the named
/// cohorts. Both exist for timing experiments; the default run uses every cohort in full.
fn measurement_cohorts() -> Option<Vec<String>> {
    std::env::var("CONVERSION_MATRIX_COHORTS")
        .ok()
        .map(|value| {
            value
                .split(',')
                .map(|name| name.trim().to_string())
                .filter(|name| !name.is_empty())
                .collect()
        })
}

fn keep_for_measurement(models: Vec<CohortModel>) -> Vec<CohortModel> {
    match measurement_filter() {
        None => models,
        Some(filter) => models
            .into_iter()
            .filter(|model| filter.iter().any(|id| model.id.contains(id.as_str())))
            .collect(),
    }
}

/// The Boolean cohort: the stratified subset of the corpus's Boolean models (see the module
/// documentation for why a subset and what it carries).
fn boolean_cohort(corpus: &Path) -> Cohort {
    // The subset, by corpus id. It carries every hard case of the corpus that a conversion
    // round can meet:
    //   079 146 159 248 251 253 254 255 256 261 263 285 — the twelve models whose expression
    //     chains nest deeper than the SBML library's validation guard (their SBML round trips
    //     read and convert, they are only unvalidatable);
    //   249 — the deepest single-line chain that is not one of the twelve;
    //   039 094 — the two models whose shipped `.bnet` lost an input nothing references;
    //   243 252 — the two largest models by variable count (853 and 695);
    //   001 — a mid-sized model with a dense regulation graph;
    //   002 003 004 005 006 007 008 009 010 011 012 013 — the smallest models, which exercise
    //     the paths a large model hides (empty functions, single inputs, dense renaming).
    const SUBSET: &[&str] = &[
        "001", "002", "003", "004", "005", "006", "007", "008", "009", "010", "011", "012", "013",
        "039", "079", "094", "146", "159", "243", "248", "249", "251", "252", "253", "254", "255",
        "256", "261", "263", "285",
    ];
    let mut models = Vec::new();
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(corpus)
        .expect("read the corpus root")
        .map(|entry| entry.expect("a corpus entry").path())
        .filter(|path| path.is_dir() && path.join("model.aeon").is_file())
        .collect();
    dirs.sort();
    assert_eq!(
        dirs.len(),
        285,
        "the corpus holds 285 models with a model.aeon, found {}",
        dirs.len()
    );
    for dir in dirs {
        let id = dir
            .file_name()
            .expect("a directory has a name")
            .to_string_lossy()
            .into_owned();
        if !SUBSET.contains(&id.as_str()) {
            continue;
        }
        let aeon_model = AeonModel::parse(&read(&dir.join("model.aeon")))
            .unwrap_or_else(|error| panic!("{id}: model.aeon does not parse: {error}"))
            .into_value();
        let logical = aeon::to_logical(&aeon_model)
            .unwrap_or_else(|error| panic!("{id}: aeon::to_logical failed: {error}"))
            .into_value();
        assert!(
            !is_multivalued(&logical),
            "{id}: the corpus holds Boolean models only"
        );
        models.push(CohortModel::new(id, logical));
    }
    assert_eq!(
        models.len(),
        SUBSET.len(),
        "every id of the subset is a corpus model"
    );
    split_by_budget("boolean", keep_for_measurement(models))
}

/// The multi-valued SBML cohort: all 51 multi-valued SBML-qual models of the corpus.
fn multivalued_cohort(corpus: &Path) -> Cohort {
    let directory = corpus.join("multivalued");
    let mut files: Vec<PathBuf> = std::fs::read_dir(&directory)
        .unwrap_or_else(|error| panic!("read {}: {error}", directory.display()))
        .map(|entry| entry.expect("an entry").path())
        .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("sbml"))
        .collect();
    files.sort();
    assert_eq!(
        files.len(),
        51,
        "the corpus holds 51 multi-valued SBML models, found {}",
        files.len()
    );
    let mut models = Vec::new();
    for file in files {
        let id = file
            .file_name()
            .expect("a file has a name")
            .to_string_lossy()
            .into_owned();
        let document = Sbml::read_str(&read(&file))
            .unwrap_or_else(|error| panic!("{id}: the SBML does not read: {error}"));
        let logical = sbml::to_logical(&document)
            .unwrap_or_else(|error| panic!("{id}: sbml::to_logical failed: {error}"))
            .into_value();
        assert!(
            is_multivalued(&logical),
            "{id}: the multi-valued cohort holds multi-valued models"
        );
        models.push(CohortModel::new(id, logical));
    }
    split_by_budget("multivalued-sbml", keep_for_measurement(models))
}

/// The GINsim cohort: all GINsim models of the corpus, each started from its archive.
fn ginsim_cohort(corpus: &Path) -> Cohort {
    let directory = corpus.join("ginsim");
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(&directory)
        .unwrap_or_else(|error| panic!("read {}: {error}", directory.display()))
        .map(|entry| entry.expect("an entry").path())
        .filter(|path| path.is_dir())
        .collect();
    dirs.sort();
    assert_eq!(
        dirs.len(),
        86,
        "the corpus holds 86 GINsim models, found {}",
        dirs.len()
    );
    let mut models = Vec::new();
    for dir in dirs {
        let id = dir
            .file_name()
            .expect("a directory has a name")
            .to_string_lossy()
            .into_owned();
        let archives: Vec<PathBuf> = std::fs::read_dir(&dir)
            .unwrap_or_else(|error| panic!("read {}: {error}", dir.display()))
            .map(|entry| entry.expect("an entry").path())
            .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("zginml"))
            .collect();
        assert_eq!(archives.len(), 1, "{id}: one .zginml archive per model");
        let archive = GinsimModel::read_path(&archives[0])
            .unwrap_or_else(|error| panic!("{id}: the archive does not read: {error}"))
            .into_value();
        let logical = ginsim::to_logical(&archive)
            .unwrap_or_else(|error| panic!("{id}: ginsim::to_logical failed: {error}"))
            .into_value();
        models.push(CohortModel::new(id, logical));
    }
    split_by_budget("ginsim", keep_for_measurement(models))
}

/// The MaBoSS cohort: the `.bnd` files of the reference tree that convert to a common model.
/// Of the 45 files, 24 convert; the other 21 give the specific import errors the MaBoSS
/// reference suite pins (a parameter without a value, an interpreted call, a file the reference
/// itself refuses, text that is not valid UTF-8) and cannot start a conversion.
fn maboss_cohort(reference: &Path) -> Cohort {
    let mut files = Vec::new();
    let mut stack = vec![reference.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.ends_with(".bnd"))
            {
                files.push(path);
            }
        }
    }
    files.sort();
    assert!(
        files.len() >= 45,
        "the reference tree holds at least 45 .bnd files, found {}",
        files.len()
    );
    let mut models = Vec::new();
    let mut skipped = Vec::new();
    for file in &files {
        let relative = file
            .strip_prefix(reference)
            .unwrap_or(file)
            .display()
            .to_string();
        let bytes =
            std::fs::read(file).unwrap_or_else(|error| panic!("cannot read {relative}: {error}"));
        let Ok(text) = String::from_utf8(bytes) else {
            skipped.push((relative, "not valid UTF-8".to_string()));
            continue;
        };
        let name = file
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("model.bnd")
            .to_owned();
        let mut parts = vec![(name, text)];
        if let Some((config_name, config)) = companion_config(file) {
            parts.push((config_name, config));
        }
        let model = match MaBoSSModel::read_parts(parts) {
            Ok(parsed) => parsed.into_value(),
            Err(error) => {
                skipped.push((relative, format!("the parts do not read: {error}")));
                continue;
            }
        };
        match maboss::to_logical(&model) {
            Ok(conversion) => models.push(CohortModel::new(relative, conversion.into_value())),
            Err(error) => {
                let message = error
                    .entries()
                    .first()
                    .map(|entry| entry.message().to_owned())
                    .unwrap_or_default();
                skipped.push((relative, message));
            }
        }
    }
    println!(
        "maboss cohort: {} of {} .bnd files convert; {} do not start a matrix:",
        models.len(),
        files.len(),
        skipped.len()
    );
    for (relative, reason) in &skipped {
        println!("  {relative}: {reason}");
    }
    assert_eq!(
        models.len(),
        24,
        "the MaBoSS reference tree converts exactly the 24 models the reference suite pins"
    );
    split_by_budget("maboss", keep_for_measurement(models))
}

fn companion_config(bnd: &Path) -> Option<(String, String)> {
    let stem = bnd.file_stem().and_then(|name| name.to_str())?;
    let dir = bnd.parent()?;
    for name in [
        format!("{stem}.cfg"),
        format!("{stem}_runcfg.cfg"),
        "runcfg.cfg".to_owned(),
    ] {
        let path = dir.join(&name);
        if path.is_file() {
            let text = std::fs::read_to_string(&path)
                .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()));
            return Some((name, text));
        }
    }
    None
}

// ---------------------------------------------------------------------------------------------
// The expected outcomes
// ---------------------------------------------------------------------------------------------

/// The error a round through `format` is expected to give for a model, or `None` when the round
/// must succeed. The matrix asserts every error it meets against this function: an error nobody
/// predicted fails the run.
///
/// - MaBoSS is Boolean by definition and does not apply the multi-valued-to-Boolean encoding: a
///   multi-valued model is the error `multi-level-variable` under every option.
/// - `.bnet`, BooleanNet, MaBoSS and BMA need one function per variable: a variable whose
///   function is unknown and that something references (a GINsim node without a rule, or a
///   partially specified variable) is the error `update-function-missing`.
/// - `.aeon` writes one regulation per ordered pair: a model that holds two regulations with the
///   same source and target — what a GINsim round trip produces for several edges between the
///   same nodes — is the error `duplicate-regulation`.
/// - BMA reads with the import limit's default: a model whose multi-valued function table is
///   larger than the limit is the error `function-table-too-large` (the prediction is
///   [`bma_table_bound`]).
fn expected_error(model: &LogicalModel, format: Format) -> Option<&'static str> {
    if format == Format::Bma && bma_table_bound(model) {
        return Some("function-table-too-large");
    }
    if format == Format::MaBoSS && is_multivalued(model) {
        return Some("multi-level-variable");
    }
    if format == Format::Aeon && !is_multivalued(model) && has_duplicate_regulations(model) {
        return Some("duplicate-regulation");
    }
    if matches!(
        format,
        Format::Bnet | Format::Booleannet | Format::MaBoSS | Format::Bma
    ) {
        // The multi-valued-to-Boolean encoding gives every unknown function a per-bit identity,
        // so a multi-valued model reaching a Boolean format has no unknown function left to
        // refuse; MaBoSS refuses the multi-valued model before this point.
        let encoding_applies = format.is_boolean() && is_multivalued(model);
        if !encoding_applies {
            for variable in model.variables() {
                if variable.update_function().is_unknown() && !model.is_input(variable.identifier())
                {
                    return Some("update-function-missing");
                }
            }
        }
    }
    None
}

/// True when the model holds a multi-valued variable whose update function mentions a set of
/// variables whose joint state space exceeds the BMA import limit's default: the reading of such
/// a formula enumerates the product of the ranges of the variables it mentions, and the error
/// names the size and the limit. The prediction follows the converter: the formula the export
/// writes mirrors the conditions of the function, so it mentions the same variables, and a
/// Boolean variable's formula is in the fragment the importer reads without enumerating (the
/// corpus evidence: all 285 Boolean models import within the default limit).
fn bma_table_bound(model: &LogicalModel) -> bool {
    for variable in model.variables() {
        if variable.max_level().value() <= 1 {
            continue;
        }
        let mut mentioned: BTreeMap<String, ()> = BTreeMap::new();
        if let Some(terms) = variable.update_function().terms() {
            for term in terms {
                collect_condition_mentions(term.condition(), &mut mentioned);
            }
        }
        let mut rows: u64 = 1;
        for name in mentioned.keys() {
            let span = model
                .find_variable(&VariableName::new(name.clone()).expect("a name"))
                .map(|variable| u64::from(variable.max_level().value()) + 1)
                .unwrap_or(1);
            rows = rows.saturating_mul(span);
            let limit = u64::try_from(bma::DEFAULT_TABLE_SIZE_LIMIT).unwrap_or(u64::MAX);
            if rows > limit {
                return true;
            }
        }
    }
    false
}

/// True when the model holds two regulations with the same source and target. A `.aeon` file
/// writes one regulation per ordered pair, so the `.aeon` export refuses such a model; a GINsim
/// round trip produces them when the graph holds several edges between the same nodes, or when a
/// regulation's source also appears in the target's condition (the conversion writes an edge for
/// the reference as well as the edge for the regulation).
fn has_duplicate_regulations(model: &LogicalModel) -> bool {
    let mut seen: std::collections::BTreeSet<(String, String)> = std::collections::BTreeSet::new();
    for regulation in model.regulations() {
        let pair = (
            regulation.source().to_string(),
            regulation.target().to_string(),
        );
        if !seen.insert(pair) {
            return true;
        }
    }
    false
}

// ---------------------------------------------------------------------------------------------
// The matrix run
// ---------------------------------------------------------------------------------------------

/// One cohort's tally: the 56 pairs in order, each with the outcome per model.
type Tally = Vec<((Format, Format), Vec<(String, PairOutcome)>)>;

/// The outcome of one pair over one model.
#[derive(Debug)]
enum PairOutcome {
    /// Both rounds succeeded and every comparison held.
    Passed,
    /// A round gave exactly the error the cohort documentation predicts.
    AssertedError { format: Format, code: String },
    /// Something the run does not accept.
    Failed(String),
}

/// The number of worker threads the models of one cohort run on. The models are independent —
/// the round trips and the comparisons of one model share nothing with another's, and the BDD
/// library keeps no state between them — and the run is heavy (the MaBoSS derivation of a
/// model of a score of variables enumerates its state space, and the comparison of a
/// multi-valued model after a BMA round walks a large condition), so the cohort runs on a few
/// threads at a time. Each worker runs on a large stack: the comparisons walk deep conditions.
const MATRIX_WORKERS: usize = 8;

/// The number of threads the pairs of one model run on. The pairs are independent — each reads
/// the round trips from the start and writes only its own outcome — and one heavy pair dominates
/// a model's time, so the pairs of a model run in parallel as well as the models of a cohort.
const PAIR_WORKERS: usize = 4;

/// The 56 pair outcomes of one model, in the order of the pairs.
fn run_model(
    cohort_name: &'static str,
    model: &CohortModel,
    options: &ConversionOptions,
    pairs: &[(Format, Format)],
) -> Vec<(usize, PairOutcome)> {
    let id = model.id.clone();
    let started = std::time::Instant::now();
    eprintln!("[matrix:{cohort_name}] {id}");
    // The round trips from the starting model, one per format, computed once: a pair whose
    // first round is through the same format reuses it. Every round actually runs — a
    // predicted error must come out of the converter, never be synthesized: the matrix
    // verifies that the converter gives the error it is documented to give.
    let mut from_start: Vec<(Format, Result<Round, RoundError>)> = Vec::new();
    for format in FORMATS {
        let round_started = std::time::Instant::now();
        let outcome = round_trip(format, &model.model, options);
        let elapsed = round_started.elapsed();
        if elapsed.as_millis() > 500 {
            eprintln!(
                "[matrix:{cohort_name}] {id}: the round trip from the start through {format} \
                 took {:.1}s",
                elapsed.as_secs_f64()
            );
        }
        from_start.push((format, outcome));
    }

    // The pairs of one model run on a few threads: they are independent of each other — each
    // reads the round trips from the start and writes only its own outcome — and one heavy pair
    // (a MaBoSS derivation of a model whose expressions hold a few hundred terms, measured at
    // 60–90 minutes) dominates the model's time. The outcomes are merged in the order of the
    // pairs, so the tally is deterministic whatever order the workers finish in.
    let next = std::sync::atomic::AtomicUsize::new(0);
    let next_ref = &next;
    let id_ref = &id;
    let from_start_ref = &from_start;
    let outcomes: Vec<(usize, PairOutcome)> = std::thread::scope(|scope| {
        let pair_workers = PAIR_WORKERS.min(pairs.len());
        let mut handles = Vec::new();
        for _ in 0..pair_workers {
            let handle = std::thread::Builder::new()
                .stack_size(1 << 30)
                .spawn_scoped(scope, move || {
                    let mut local = Vec::new();
                    loop {
                        let index = next_ref.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                        if index >= pairs.len() {
                            break;
                        }
                        let (a, b) = pairs[index];
                        let pair_started = std::time::Instant::now();
                        let outcome =
                            run_pair(id_ref, &model.model, a, b, options, from_start_ref);
                        if pair_started.elapsed().as_secs_f64() > 1.0 {
                            eprintln!(
                                "[matrix:{cohort_name}] {id_ref}: the pair ({a} → {b}) took                                  {:.1}s",
                                pair_started.elapsed().as_secs_f64()
                            );
                        }
                        local.push((index, outcome));
                    }
                    local
                })
                .expect("spawn a matrix pair worker");
            handles.push(handle);
        }
        let mut all = Vec::new();
        for handle in handles {
            all.extend(handle.join().expect("a matrix pair worker panicked"));
        }
        all.sort_by_key(|(index, _)| *index);
        all
    });
    eprintln!(
        "[matrix:{cohort_name}] {id}: done in {:.1}s",
        started.elapsed().as_secs_f64()
    );
    outcomes
}

fn run_cohort(cohort: &Cohort) -> Tally {
    let options = ConversionOptions::new()
        .with_renaming(Renaming::Allow)
        .with_dynamics(Dynamics::Allow);
    let pairs = Format::ordered_pairs();
    let models = &cohort.models;

    // The models run on a pool of worker threads: every worker takes the next model from a
    // shared counter, so a worker that drew a heavy model does not hold the run — the static
    // split did, on a cohort whose heavy models cluster (measured: one worker holding the tail
    // for hours). The outcomes are merged in the order of the models, so the tally is
    // deterministic whatever order the workers finish in.
    let workers = MATRIX_WORKERS.min(models.len().max(1));
    let options_ref: &ConversionOptions = &options;
    let pairs_ref: &[(Format, Format)] = &pairs;
    let next = std::sync::atomic::AtomicUsize::new(0);
    let next_ref = &next;
    let per_model: Vec<(usize, Vec<(usize, PairOutcome)>)> = std::thread::scope(|scope| {
        let mut handles = Vec::new();
        for _ in 0..workers {
            let name = cohort.name;
            let handle = std::thread::Builder::new()
                .stack_size(1 << 30)
                .spawn_scoped(scope, move || {
                    let mut outcomes = Vec::new();
                    loop {
                        let index = next_ref.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                        if index >= models.len() {
                            break;
                        }
                        outcomes.push((
                            index,
                            run_model(name, &models[index], options_ref, pairs_ref),
                        ));
                    }
                    outcomes
                })
                .expect("spawn a matrix worker");
            handles.push(handle);
        }
        let mut all = Vec::new();
        for handle in handles {
            all.extend(handle.join().expect("a matrix worker panicked"));
        }
        all.sort_by_key(|(index, _)| *index);
        all
    });

    let mut tally: Tally = pairs.iter().map(|pair| (*pair, Vec::new())).collect();
    for (model_index, outcomes) in per_model {
        for (pair_index, outcome) in outcomes {
            tally[pair_index]
                .1
                .push((models[model_index].id.clone(), outcome));
        }
    }
    tally
}

fn run_pair(
    id: &str,
    start: &LogicalModel,
    a: Format,
    b: Format,
    options: &ConversionOptions,
    from_start: &[(Format, Result<Round, RoundError>)],
) -> PairOutcome {
    // Round one: the starting model through format A.
    let (_, first) = from_start
        .iter()
        .find(|(format, _)| *format == a)
        .expect("one outcome per format");
    let (first_model, first_renames) = match first {
        Ok(round) => {
            if let Some(code) = expected_error(start, a) {
                return PairOutcome::Failed(format!(
                    "{id}: the round through {a} succeeded, but the matrix predicts `{code}`"
                ));
            }
            (round.model.clone(), round.renames.clone())
        }
        Err(error) => {
            return asserted_or_failed(id, a, error, expected_error(start, a));
        }
    };
    // The comparison of round one: the expected model is the starting one, except that a
    // Boolean format reached with `Dynamics::Allow` from a multi-valued model applies the
    // multi-valued-to-Boolean encoding, and the round trip must then reproduce the encoding.
    let expected_first = if is_multivalued(start) && a.is_boolean() && a != Format::MaBoSS {
        start.boolean_encoding()
    } else {
        start.clone()
    };
    let cmp_started = std::time::Instant::now();
    let cmp = compare_models(
        &expected_first,
        &first_model,
        &first_renames,
        comparison_mode(&expected_first, &first_model, a),
        &format!("{id}: the round through {a}"),
    );
    if cmp_started.elapsed().as_millis() > 500 {
        eprintln!(
            "{id}: the comparison of the round through {a} took {:.1}s",
            cmp_started.elapsed().as_secs_f64()
        );
    }
    if let Err(problem) = cmp {
        return PairOutcome::Failed(problem);
    }

    // Round two: the result of round one through format B. When round one gave back exactly the
    // starting model, the round through B is the cached one from the start.
    let second = if first_model == *start {
        from_start
            .iter()
            .find(|(format, _)| *format == b)
            .expect("one outcome per format")
            .1
            .clone()
    } else {
        let chained_started = std::time::Instant::now();
        let outcome = round_trip(b, &first_model, options);
        let elapsed = chained_started.elapsed();
        if elapsed.as_millis() > 500 {
            eprintln!(
                "{id}: the chained round trip through {b} (after a round that changed the \
                 model) took {:.1}s",
                elapsed.as_secs_f64()
            );
        }
        outcome
    };
    let (second_model, second_renames) = match second {
        Ok(round) => {
            if let Some(code) = expected_error(&first_model, b) {
                return PairOutcome::Failed(format!(
                    "{id}: the round through {b} succeeded, but the matrix predicts `{code}`"
                ));
            }
            (round.model, round.renames)
        }
        Err(error) => {
            return asserted_or_failed(id, b, &error, expected_error(&first_model, b));
        }
    };
    let expected_second = if is_multivalued(&first_model) && b.is_boolean() && b != Format::MaBoSS {
        first_model.boolean_encoding()
    } else {
        first_model.clone()
    };
    let cmp_started = std::time::Instant::now();
    let cmp = compare_models(
        &expected_second,
        &second_model,
        &second_renames,
        comparison_mode(&expected_second, &second_model, b),
        &format!("{id}: the round through {b} (after {a})"),
    );
    if cmp_started.elapsed().as_millis() > 500 {
        eprintln!(
            "{id}: the comparison of the round through {b} (after {a}) took {:.1}s",
            cmp_started.elapsed().as_secs_f64()
        );
    }
    if let Err(problem) = cmp {
        return PairOutcome::Failed(problem);
    }
    PairOutcome::Passed
}

fn asserted_or_failed(
    id: &str,
    format: Format,
    error: &RoundError,
    expected: Option<&'static str>,
) -> PairOutcome {
    match expected {
        None => PairOutcome::Failed(format!(
            "{id}: the round through {format} failed with an unpredicted error: {}",
            error.message
        )),
        Some(code) if error.codes.iter().any(|c| c == code) => PairOutcome::AssertedError {
            format,
            code: code.to_owned(),
        },
        Some(code) => PairOutcome::Failed(format!(
            "{id}: the round through {format} failed with {} instead of the predicted `{code}`: \
             {}",
            error.codes.join(", "),
            error.message
        )),
    }
}

/// Prints one tally line per pair and returns the totals.
fn print_tally(cohort: &str, tally: &Tally) -> (usize, usize, usize) {
    let mut passed = 0;
    let mut asserted = 0;
    let mut failed = 0;
    println!("--- the conversion matrix, cohort `{cohort}`");
    for ((a, b), outcomes) in tally {
        let mut pair_passed = 0;
        let mut pair_asserted: BTreeMap<String, usize> = BTreeMap::new();
        let mut pair_failed = 0;
        for (_, outcome) in outcomes {
            match outcome {
                PairOutcome::Passed => pair_passed += 1,
                PairOutcome::AssertedError { format, code } => {
                    *pair_asserted
                        .entry(format!("{format}: {code}"))
                        .or_default() += 1
                }
                PairOutcome::Failed(_) => pair_failed += 1,
            }
        }
        passed += pair_passed;
        asserted += pair_asserted.values().sum::<usize>();
        failed += pair_failed;
        let errors: Vec<String> = pair_asserted
            .iter()
            .map(|(what, count)| format!("{what} ×{count}"))
            .collect();
        println!(
            "pair ({a} → {b}): {pair_passed} passed, {} asserted-error{}{}",
            if errors.is_empty() {
                0
            } else {
                asserted_count(&pair_asserted)
            },
            if errors.is_empty() { "" } else { "s" },
            if errors.is_empty() {
                String::new()
            } else {
                format!(" ({})", errors.join("; "))
            },
        );
        if pair_failed > 0 {
            for (id, outcome) in outcomes {
                if let PairOutcome::Failed(problem) = outcome {
                    println!("  FAILED {id}: {problem}");
                }
            }
        }
    }
    (passed, asserted, failed)
}

fn asserted_count(counts: &BTreeMap<String, usize>) -> usize {
    counts.values().sum()
}

fn run(corpus: PathBuf, reference: PathBuf) {
    let only = measurement_cohorts();
    let all = vec![
        boolean_cohort(&corpus),
        multivalued_cohort(&corpus),
        ginsim_cohort(&corpus),
        maboss_cohort(&reference),
    ];
    let cohorts: Vec<Cohort> = match only {
        None => all,
        Some(names) => all
            .into_iter()
            .filter(|cohort| names.iter().any(|name| name == cohort.name))
            .collect(),
    };
    // The cohorts run on their own threads: they are independent — no model belongs to two
    // cohorts — and each is heavy enough that a sequential run is the sum of the four. The
    // tallies are printed in the order of the cohorts after all of them finish, so the log is
    // deterministic; the models inside a cohort run on their own worker threads.
    let tallies: Vec<Tally> = std::thread::scope(|scope| {
        let mut handles = Vec::new();
        for cohort in &cohorts {
            let handle = std::thread::Builder::new()
                .stack_size(1 << 26)
                .spawn_scoped(scope, move || run_cohort(cohort))
                .expect("spawn a cohort thread");
            handles.push(handle);
        }
        handles
            .into_iter()
            .map(|handle| handle.join().expect("a cohort thread panicked"))
            .collect()
    });

    let mut total_failed = 0;
    for (cohort, tally) in cohorts.iter().zip(tallies) {
        let (passed, asserted, failed) = print_tally(cohort.name, &tally);
        println!(
            "cohort `{}`: {} pairs-run over {} models ({} excluded above the term budget), \
             {passed} passed, {asserted} asserted-error, {failed} failed",
            cohort.name,
            cohort.models.len() * 56,
            cohort.models.len(),
            cohort.excluded.len()
        );
        total_failed += failed;
    }
    assert_eq!(
        total_failed, 0,
        "the matrix has unpredicted failures; see the FAILED lines above"
    );
    println!("the conversion matrix: every pair passes or gives its asserted error");
}

#[test]
fn the_conversion_matrix_of_every_ordered_pair() {
    let corpus = match std::env::var("BIODIVINE_CORPUS") {
        Ok(value) => Some(PathBuf::from(value)),
        Err(_) => {
            let message = "BIODIVINE_CORPUS is not set; skipping the conversion matrix";
            if std::env::var("CONVERSION_MATRIX_REQUIRE").is_ok() {
                panic!("{message}, and CONVERSION_MATRIX_REQUIRE is set");
            }
            eprintln!("{message}");
            return;
        }
    };
    let corpus = corpus.expect("the corpus is set");
    let reference = PathBuf::from(
        std::env::var("BIODIVINE_MABOSS").unwrap_or_else(|_| "/sandbox/reference/MaBoSS".into()),
    );
    if !reference.is_dir() {
        let message = format!(
            "the MaBoSS reference tree is not at {}; skipping the conversion matrix",
            reference.display()
        );
        if std::env::var("CONVERSION_MATRIX_REQUIRE").is_ok() {
            panic!("{message}, and CONVERSION_MATRIX_REQUIRE is set");
        }
        eprintln!("{message}");
        return;
    }
    // The comparisons walk deep conditions (a corpus line is a chain of a hundred thousand
    // operators), so the run happens on a thread with a large stack.
    std::thread::Builder::new()
        .stack_size(1 << 30)
        .spawn(move || run(corpus, reference))
        .expect("spawn the matrix thread")
        .join()
        .expect("the matrix thread did not panic");
}
