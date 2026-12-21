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
//! # The two modes
//!
//! The test binary holds one test per cohort (`matrix_cohort_boolean`,
//! `matrix_cohort_multivalued_sbml`, `matrix_cohort_ginsim`, `matrix_cohort_maboss`), and the
//! run has two modes:
//!
//! - **Default mode** (no environment variable): the first round of every pair runs on every
//!   model of the cohort — the starting model is written to every format and read back, and the
//!   read-back model is compared — so every first-round conversion and every first-round
//!   comparison is checked. The second round (writing the result of round one to the second
//!   format and reading it back) runs on a *deterministic sample* of the pairs: for every model
//!   and every target format, the pair whose (model, source, target) hash is smallest gets its
//!   second round, so every format is a second-round target of every model and the sample is the
//!   same on every run. The models the measured run time excludes ([`DEFAULT_EXCLUDED`]) do not
//!   run at all in this mode. A pair whose first round already passed is reported
//!   *first-round-only* when its second round is sampled out; a pair whose first round gave an
//!   error carries that outcome whatever the sampling.
//! - **Full mode** (`CONVERSION_MATRIX_FULL=1`): every one of the 56 pairs of every model runs
//!   both rounds, and no model is excluded beyond the term budget. This is the mode the
//!   repository's full verification runs; the default mode is the mode the corpus verification
//!   runs, and it keeps the run within a practical time budget.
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
//! (add `CONVERSION_MATRIX_FULL=1` for the full mode). The tests need the corpus and, for the
//! MaBoSS cohort, the MaBoSS reference tree (`BIODIVINE_MABOSS`, default `/sandbox/reference/
//! MaBoSS`), and self-skip with a printed message when the data is absent;
//! `CONVERSION_MATRIX_REQUIRE=1` turns that skip into a failure, so a self-skipped acceptance
//! test is not a passed test. The measurement knob `CONVERSION_MATRIX_MODELS` (a comma-
//! separated list of model ids, applied to every cohort) exists for timing experiments and
//! narrows the run; a single cohort runs alone with the test name filter
//! (`cargo test --test conversion_matrix matrix_cohort_ginsim`).
//!
//! # How the run is scheduled
//!
//! One flat worker pool (a number of threads the machine offers, `available_parallelism`) runs
//! every job of every cohort: the jobs are the round trips and comparisons of the matrix, and
//! they share nothing — the results of the first-round conversions are cached per model and
//! format (the multi-valued-to-Boolean encoding of a starting model is computed once and shared
//! by every pair that needs it), and each job writes only its own outcome slot. The four cohort
//! tests run concurrently and submit their jobs to the one pool. The outcomes are merged in the
//! order of the models and of the pairs, and every cohort prints its tally as one block, so the
//! printed tallies are deterministic whatever order the workers finish in. The run needs memory
//! for the models of one cohort's cached first rounds plus the jobs in flight (tens of
//! gigabytes on the corpus's own models in the full mode).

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

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::Instant;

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
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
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
    /// The models the default mode's measured-time budget excluded (filled in by
    /// `apply_default_exclusions`; the full mode leaves it empty).
    default_excluded: Vec<String>,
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
        default_excluded: Vec::new(),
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

// ---------------------------------------------------------------------------------------------
// The two modes: the full matrix, and the default mode's sampled pairs and measured exclusions
// ---------------------------------------------------------------------------------------------

/// True when the run is the full mode: every one of the 56 pairs of every model runs both
/// rounds, and no model is excluded beyond the term budget. Set by `CONVERSION_MATRIX_FULL`.
fn full_mode() -> bool {
    std::env::var("CONVERSION_MATRIX_FULL").is_ok()
}

/// The models the *default* mode leaves out of the pairwise run, per cohort. Unlike the term
/// budget above — which excludes models whose conversions are impractical under any budget —
/// these models convert, but their measured per-model work time (the full-mode run of this test,
/// which prints one `model <id>: <seconds>s of work` line per model; the measurement is recorded
/// in the run's notes) puts them above the default mode's time budget. They stay covered by the
/// per-format corpus suites, which round-trip every model of every format, and by the full mode
/// of this test, which runs every pair of every model.
///
/// The list is asserted in both directions like the term budget's: an id that the cohort does
/// not hold fails the run (a stale list), and the set of models the default mode actually leaves
/// out equals the documented set intersected with the cohort (an undocumented exclusion fails
/// the run). A measurement filter (`CONVERSION_MATRIX_MODELS`) narrows the cohort and the list
/// says nothing, as with the term budget.
const DEFAULT_EXCLUDED: &[(&str, &[&str])] = &[
    // Measured in the full-mode run of the matrix (every pair, both rounds; the per-model work
    // times it prints are the measurement, recorded in the run's notes):
    //   248 and 253 (boolean): the two corpus models whose second-round work dominates the
    //     cohort — 6,731 s and 7,086 s of work each, the 9.7 MB model 253 alone running its
    //     heaviest pairs for up to an hour; their first rounds are minutes each.
    //   146 (multivalued-sbml, `146_BUDDING-YEAST-FAURE-2009.sbml`): 610 s of work, its
    //     multi-valued second rounds the heaviest of the cohort.
    //   026, 090, 091, 096, 147 (ginsim): the MaBoSS derivations of their models — 147 alone
    //     13,773 s of work (one pair, the derivation of its encoded model, ran 3,893 s), and
    //     026/090/096 each near 5,000 s. A sampled pair that reaches MaBoSS from an encoded
    //     model costs as much as the heaviest full-mode pair of the model.
    // The rest of the matrix stays under a couple of minutes a model in the default mode; the
    // excluded models keep their full coverage in the full mode and in the per-format corpus
    // suites, which round-trip every model of every format.
    ("boolean", &["248", "253"]),
    ("multivalued-sbml", &["146_BUDDING-YEAST-FAURE-2009.sbml"]),
    ("ginsim", &["026", "090", "091", "096", "147"]),
];

/// Removes the default-mode exclusions from a cohort. In the full mode every model stays. The
/// documented list is checked against the cohort in both directions, as the term budget's list
/// is.
fn apply_default_exclusions(mut cohort: Cohort) -> Cohort {
    let documented: Vec<&str> = DEFAULT_EXCLUDED
        .iter()
        .find(|(name, _)| *name == cohort.name)
        .map(|(_, ids)| ids.to_vec())
        .unwrap_or_default();
    let present: BTreeSet<String> = cohort.models.iter().map(|model| model.id.clone()).collect();
    // An id the cohort does not hold is a stale list entry: it must fail, in both modes.
    for id in &documented {
        assert!(
            present.contains(*id),
            "the default-mode exclusion list of cohort `{}` names `{id}`, which the cohort does \
             not hold; update the list with a reason",
            cohort.name
        );
    }
    if full_mode() || measurement_filter().is_some() {
        return cohort;
    }
    let (kept, skipped_models): (Vec<CohortModel>, Vec<CohortModel>) = cohort
        .models
        .into_iter()
        .partition(|model| !documented.contains(&model.id.as_str()));
    let skipped: Vec<String> = skipped_models.into_iter().map(|model| model.id).collect();
    // The exclusion is asserted in both directions: what the run skipped is exactly the
    // documented set intersected with the cohort.
    let mut skipped_ids: Vec<&str> = skipped.iter().map(String::as_str).collect();
    skipped_ids.sort_unstable();
    let mut expected_ids: Vec<&str> = documented
        .iter()
        .copied()
        .filter(|id| present.contains(*id))
        .collect();
    expected_ids.sort_unstable();
    assert_eq!(
        skipped_ids, expected_ids,
        "the default-mode exclusions of cohort `{}` changed; update the documented list with a \
         reason",
        cohort.name
    );
    if !skipped.is_empty() {
        println!(
            "cohort `{}`: {} models are left out of the default pairwise run (measured work \
             time above the budget; the full mode and the per-format corpus suites cover them):",
            cohort.name,
            skipped.len()
        );
        for id in &skipped {
            println!("  {id}");
        }
    }
    cohort.models = kept;
    cohort.default_excluded = skipped;
    cohort
}

/// A stable 64-bit hash (FNV-1a) of the bytes, so the sampled pairs are the same on every run
/// and on every machine.
fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// The pairs of one model whose second round runs in the default mode: for every target format,
/// the pair `(source, target)` with the smallest hash of `(model id, source, target)`. Every
/// format is thus a second-round target of every model, and the sample is deterministic. The
/// full mode samples nothing.
fn sampled_pairs(model_id: &str) -> Vec<(Format, Format)> {
    if full_mode() {
        return Format::ordered_pairs();
    }
    let mut sampled = Vec::new();
    for target in FORMATS {
        let mut best: Option<(u64, Format)> = None;
        for source in FORMATS {
            if source == target {
                continue;
            }
            let mut key = model_id.as_bytes().to_vec();
            key.push(b'|');
            key.extend_from_slice(source.name().as_bytes());
            key.push(b'|');
            key.extend_from_slice(target.name().as_bytes());
            let hash = fnv1a(&key);
            if best.is_none_or(|(best_hash, _)| hash < best_hash) {
                best = Some((hash, source));
            }
        }
        let (_, source) = best.expect("every format has seven partners");
        sampled.push((source, target));
    }
    sampled.sort();
    sampled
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
// The matrix run: one flat worker pool, batches per cohort, cached first rounds
// ---------------------------------------------------------------------------------------------

/// The 56 ordered pairs, in order, shared by every cohort and every job.
fn ordered_pairs_shared() -> &'static [(Format, Format)] {
    static PAIRS: OnceLock<Vec<(Format, Format)>> = OnceLock::new();
    PAIRS.get_or_init(Format::ordered_pairs)
}

/// The position of a format in [`FORMATS`].
fn fmt_index(format: Format) -> usize {
    FORMATS
        .iter()
        .position(|entry| *entry == format)
        .expect("every format is in the list")
}

/// One cohort's tally: the 56 pairs in order, each with the outcome per model.
type Tally = Vec<((Format, Format), Vec<(String, PairOutcome)>)>;

/// The outcome of one pair over one model.
#[derive(Debug, Clone)]
enum PairOutcome {
    /// Both rounds ran and every comparison held.
    Passed,
    /// A round gave exactly the error the cohort documentation predicts.
    AssertedError { format: Format, code: String },
    /// The first round ran and held; the default mode sampled the second round out. The full
    /// mode never produces this outcome, and the test asserts that.
    FirstRoundOnly,
    /// Something the run does not accept.
    Failed(String),
}

/// The outcome of the first round of one model through one format: the round trip from the
/// start, the predicted-error check and the comparison of the read-back model. Every pair that
/// starts through this format shares the outcome, and it is computed once.
enum Round1 {
    Failed(String),
    Asserted {
        code: String,
    },
    Ok {
        model: Arc<LogicalModel>,
        renames: Vec<(String, String)>,
        /// The multi-valued-to-Boolean encoding of `model`, computed once: every pair whose
        /// second round writes to a Boolean format needs it as the expected model. `None` when
        /// the read-back model is Boolean.
        encoding: Option<Arc<LogicalModel>>,
    },
}

// ---------------------------------------------------------------------------------------------
// The worker pool
// ---------------------------------------------------------------------------------------------

/// The one flat worker pool of the matrix: every job of every cohort runs here, on a number of
/// threads the machine offers (`available_parallelism`). A job shares nothing but the cohort
/// context (an `Arc`, with every write to a slot under that slot's lock), and a job never waits
/// for another job: a cohort submits its batches in dependency order — the encodings, then the
/// first rounds, then the second rounds — and waits for each batch before submitting the next.
/// The pool outlives every cohort (the test process ends when the last test returns), so its
/// storage is leaked once; the worker threads run on large stacks, because the comparisons walk
/// deep conditions.
struct Pool {
    state: Mutex<PoolState>,
    cv: Condvar,
}

struct PoolState {
    queue: VecDeque<Box<dyn FnOnce() + Send>>,
}

/// The number of jobs of one batch that have not finished.
struct Batch {
    remaining: AtomicUsize,
}

static POOL: OnceLock<&'static Pool> = OnceLock::new();

fn pool() -> &'static Pool {
    POOL.get_or_init(|| {
        let pool: &'static Pool = Box::leak(Box::new(Pool {
            state: Mutex::new(PoolState {
                queue: VecDeque::new(),
            }),
            cv: Condvar::new(),
        }));
        let workers = std::thread::available_parallelism()
            .map_or(4, |count| count.get())
            .max(1);
        for _ in 0..workers {
            std::thread::Builder::new()
                .stack_size(1 << 30)
                .spawn(move || worker_loop(pool))
                .expect("spawn a matrix pool worker");
        }
        pool
    })
}

/// One pool worker: takes the next job from the shared queue and runs it.
fn worker_loop(pool: &'static Pool) {
    loop {
        let job = {
            let mut state = pool
                .state
                .lock()
                .unwrap_or_else(|error| panic!("the matrix pool lock: {error}"));
            loop {
                if let Some(job) = state.queue.pop_front() {
                    break job;
                }
                state = pool
                    .cv
                    .wait(state)
                    .unwrap_or_else(|error| panic!("the matrix pool condvar: {error}"));
            }
        };
        job();
    }
}

impl Pool {
    /// Queues `jobs` and returns once every one of them has run. The jobs of one batch are
    /// independent of each other; a batch that depends on another is submitted after the
    /// first has finished, so no job ever waits inside the pool.
    fn submit(&'static self, jobs: Vec<Box<dyn FnOnce() + Send>>) {
        let batch = Arc::new(Batch {
            remaining: AtomicUsize::new(jobs.len()),
        });
        {
            let mut state = self
                .state
                .lock()
                .unwrap_or_else(|error| panic!("the matrix pool lock: {error}"));
            for job in jobs {
                let batch = Arc::clone(&batch);
                state.queue.push_back(Box::new(move || {
                    job();
                    // The count and the notify are under the queue's lock, so a waiter that
                    // has read a non-zero count cannot miss the wakeup: it holds the lock
                    // until it waits, and the notify needs that lock.
                    let guard = self
                        .state
                        .lock()
                        .unwrap_or_else(|error| panic!("the matrix pool lock: {error}"));
                    batch.remaining.fetch_sub(1, Ordering::SeqCst);
                    self.cv.notify_all();
                    drop(guard);
                }));
            }
            self.cv.notify_all();
        }
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|error| panic!("the matrix pool lock: {error}"));
        while batch.remaining.load(Ordering::SeqCst) > 0 {
            state = self
                .cv
                .wait(state)
                .unwrap_or_else(|error| panic!("the matrix pool condvar: {error}"));
        }
    }
}

// ---------------------------------------------------------------------------------------------
// One cohort's run
// ---------------------------------------------------------------------------------------------

/// One cohort's run context, shared by its jobs behind an `Arc`.
struct CohortRun {
    name: &'static str,
    models: Vec<Arc<CohortModel>>,
    options: ConversionOptions,
    /// The multi-valued-to-Boolean encoding of each starting model, computed once per
    /// multi-valued model.
    start_encoding: Mutex<Vec<Option<Arc<LogicalModel>>>>,
    /// The first-round outcome of each model through each format (indexed by [`fmt_index`]).
    phase_a: Vec<Vec<Mutex<Option<Arc<Round1>>>>>,
    /// The outcome of each model and pair (indexed `model * 56 + pair`).
    outcomes: Mutex<Vec<Option<PairOutcome>>>,
    /// The measured work seconds of each model: the first-round phase, then the second-round
    /// phase. One line per model, in the order of the models, so the measurement behind the
    /// default mode's exclusion list is in every log.
    work: Mutex<Vec<(f64, f64)>>,
}

/// Adds `seconds` to one phase of one model's measured work.
fn record_work(run: &CohortRun, model_index: usize, first_round: bool, seconds: f64) {
    let mut work = run
        .work
        .lock()
        .unwrap_or_else(|error| panic!("the matrix work lock: {error}"));
    if first_round {
        work[model_index].0 += seconds;
    } else {
        work[model_index].1 += seconds;
    }
}

/// The first round of one model through one format, computed once for every pair that starts
/// through it: the round trip from the start, the predicted-error check, and the comparison of
/// the read-back model against the start (or, for a Boolean format reached from a multi-valued
/// model, against the multi-valued-to-Boolean encoding of the start).
fn compute_round1(run: &CohortRun, model_index: usize, format: Format) -> Round1 {
    let cohort_model = &run.models[model_index];
    let context = format!("{}: the round through {format}", cohort_model.id);
    let start = &cohort_model.model;
    let round = round_trip(format, start, &run.options);
    let round = match round {
        Err(error) => {
            return match expected_error(start, format) {
                None => Round1::Failed(format!(
                    "{context} failed with an unpredicted error: {}",
                    error.message
                )),
                Some(code) if error.codes.iter().any(|entry| entry == code) => Round1::Asserted {
                    code: code.to_owned(),
                },
                Some(code) => Round1::Failed(format!(
                    "{context} failed with {} instead of the predicted `{code}`: {}",
                    error.codes.join(", "),
                    error.message
                )),
            };
        }
        Ok(round) => round,
    };
    if let Some(code) = expected_error(start, format) {
        return Round1::Failed(format!(
            "{context} succeeded, but the matrix predicts `{code}`"
        ));
    }
    // The expected model: the start, except that a Boolean format reached with
    // `Dynamics::Allow` from a multi-valued model applies the multi-valued-to-Boolean encoding,
    // and the round trip must then reproduce the encoding (computed once, above).
    let start_encoding: Option<Arc<LogicalModel>> =
        if is_multivalued(start) && format.is_boolean() && format != Format::MaBoSS {
            Some(
                run.start_encoding
                    .lock()
                    .unwrap_or_else(|error| panic!("the matrix encoding lock: {error}"))
                    [model_index]
                    .clone()
                    .expect("the encoding of a multi-valued start is computed first"),
            )
        } else {
            None
        };
    let expected: &LogicalModel = start_encoding.as_deref().unwrap_or(start);
    let comparison = compare_models(
        expected,
        &round.model,
        &round.renames,
        comparison_mode(expected, &round.model, format),
        &context,
    );
    match comparison {
        Err(problem) => Round1::Failed(problem),
        Ok(()) => {
            let model = Arc::new(round.model);
            let encoding = if is_multivalued(&model) {
                Some(Arc::new(model.boolean_encoding()))
            } else {
                None
            };
            Round1::Ok {
                model,
                renames: round.renames,
                encoding,
            }
        }
    }
}

/// The outcome of one pair of one model: the first round's outcome, then — when the pair runs
/// its second round — the round from the first round's read-back through the second format and
/// its comparison.
fn compute_pair(run: &CohortRun, model_index: usize, pair_index: usize) -> PairOutcome {
    let (format_a, format_b) = ordered_pairs_shared()[pair_index];
    let cohort_model = &run.models[model_index];
    let round1 = run.phase_a[model_index][fmt_index(format_a)]
        .lock()
        .unwrap_or_else(|error| panic!("the matrix first-round lock: {error}"))
        .clone()
        .expect("the first round of every format is computed before the pairs");
    let (first_model, first_encoding) = match &*round1 {
        Round1::Failed(problem) => return PairOutcome::Failed(problem.clone()),
        Round1::Asserted { code } => {
            return PairOutcome::AssertedError {
                format: format_a,
                code: code.clone(),
            };
        }
        Round1::Ok {
            model, encoding, ..
        } => (model, encoding),
    };
    // Round two: the read-back of round one through the second format. When round one gave
    // back exactly the starting model, the round through the second format is the cached first
    // round of that format — its comparison against the start (or the encoding of the start)
    // is the one this pair's second round would run, so it is not run twice.
    let (second_model, second_renames) = if **first_model == cohort_model.model {
        let cached = run.phase_a[model_index][fmt_index(format_b)]
            .lock()
            .unwrap_or_else(|error| panic!("the matrix first-round lock: {error}"))
            .clone()
            .expect("the first round of every format is computed before the pairs");
        match &*cached {
            Round1::Ok { model, renames, .. } => (Arc::clone(model), renames.clone()),
            Round1::Asserted { code } => {
                return PairOutcome::AssertedError {
                    format: format_b,
                    code: code.clone(),
                };
            }
            Round1::Failed(problem) => return PairOutcome::Failed(problem.clone()),
        }
    } else {
        let round = round_trip(format_b, first_model, &run.options);
        match round {
            Err(error) => {
                return asserted_or_failed(
                    &cohort_model.id,
                    format_b,
                    &error,
                    expected_error(first_model, format_b),
                );
            }
            Ok(round) => {
                if let Some(code) = expected_error(first_model, format_b) {
                    return PairOutcome::Failed(format!(
                        "{}: the round through {format_b} succeeded, but the matrix predicts \
                         `{code}`",
                        cohort_model.id
                    ));
                }
                (Arc::new(round.model), round.renames)
            }
        }
    };
    // The comparison of round two: the expected model is the read-back of round one, except
    // that a Boolean format reached with `Dynamics::Allow` from a multi-valued model applies
    // the multi-valued-to-Boolean encoding, and the round trip must then reproduce the
    // encoding (computed once with the first round and cached).
    let expected: &LogicalModel = if format_b.is_boolean() && format_b != Format::MaBoSS {
        first_encoding.as_deref().unwrap_or(first_model)
    } else {
        first_model
    };
    let context = format!(
        "{}: the round through {format_b} (after {format_a})",
        cohort_model.id
    );
    match compare_models(
        expected,
        &second_model,
        &second_renames,
        comparison_mode(expected, &second_model, format_b),
        &context,
    ) {
        Err(problem) => PairOutcome::Failed(problem),
        Ok(()) => PairOutcome::Passed,
    }
}

/// The outcome of a pair whose second round did not run: the first round's outcome, carried
/// through. A pair whose first round failed or gave its asserted error carries that outcome
/// whatever the sampling — only a pair whose first round held becomes *first-round-only*.
fn project_round1(run: &CohortRun, model_index: usize, format: Format) -> PairOutcome {
    let round1 = run.phase_a[model_index][fmt_index(format)]
        .lock()
        .unwrap_or_else(|error| panic!("the matrix first-round lock: {error}"))
        .clone()
        .expect("the first round of every format is computed before the pairs");
    match &*round1 {
        Round1::Failed(problem) => PairOutcome::Failed(problem.clone()),
        Round1::Asserted { code } => PairOutcome::AssertedError {
            format,
            code: code.clone(),
        },
        Round1::Ok { .. } => PairOutcome::FirstRoundOnly,
    }
}

/// Runs one cohort: the encodings of the multi-valued starts, the first rounds, then the
/// second rounds — each phase a batch of jobs on the one pool — and then assembles the tally in
/// the order of the models and of the pairs and prints it as one block, so the log is
/// deterministic whatever order the workers finished in.
fn run_cohort(cohort: Cohort) {
    let pool = pool();
    let model_count = cohort.models.len();
    let pair_count = ordered_pairs_shared().len();
    let term_excluded = cohort.excluded.len();
    let default_excluded = cohort.default_excluded.len();
    let mut phase_a = Vec::with_capacity(model_count);
    for _ in 0..model_count {
        let mut row = Vec::with_capacity(FORMATS.len());
        for _ in 0..FORMATS.len() {
            row.push(Mutex::new(None));
        }
        phase_a.push(row);
    }
    let run = Arc::new(CohortRun {
        name: cohort.name,
        models: cohort.models.into_iter().map(Arc::new).collect(),
        options: ConversionOptions::new()
            .with_renaming(Renaming::Allow)
            .with_dynamics(Dynamics::Allow),
        start_encoding: Mutex::new((0..model_count).map(|_| None).collect()),
        phase_a,
        outcomes: Mutex::new((0..model_count * pair_count).map(|_| None).collect()),
        work: Mutex::new((0..model_count).map(|_| (0.0, 0.0)).collect()),
    });
    println!(
        "[matrix:{}] {} models, mode: {}",
        run.name,
        model_count,
        if full_mode() {
            "full (every pair runs both rounds)"
        } else {
            "default (the second round runs on a deterministic sample of the pairs)"
        }
    );

    // Phase one: the encoding of every multi-valued starting model, computed once.
    let mut jobs: Vec<Box<dyn FnOnce() + Send>> = Vec::new();
    for (model_index, cohort_model) in run.models.iter().enumerate() {
        if !is_multivalued(&cohort_model.model) {
            continue;
        }
        let run = Arc::clone(&run);
        jobs.push(Box::new(move || {
            let started = Instant::now();
            let encoding = Arc::new(run.models[model_index].model.boolean_encoding());
            run.start_encoding
                .lock()
                .unwrap_or_else(|error| panic!("the matrix encoding lock: {error}"))[model_index] =
                Some(encoding);
            record_work(&run, model_index, true, started.elapsed().as_secs_f64());
        }));
    }
    pool.submit(jobs);

    // Phase two: the first round of every model through every format.
    let mut jobs: Vec<Box<dyn FnOnce() + Send>> = Vec::new();
    for (model_index, cohort_model) in run.models.iter().enumerate() {
        for format in FORMATS {
            let run = Arc::clone(&run);
            let id = cohort_model.id.clone();
            jobs.push(Box::new(move || {
                let started = Instant::now();
                let round1 = compute_round1(&run, model_index, format);
                let elapsed = started.elapsed().as_secs_f64();
                if elapsed > 1.0 {
                    eprintln!(
                        "[matrix:{}] {id}: the first round through {format} took {:.1}s",
                        run.name, elapsed
                    );
                }
                record_work(&run, model_index, true, elapsed);
                *run.phase_a[model_index][fmt_index(format)]
                    .lock()
                    .unwrap_or_else(|error| panic!("the matrix first-round lock: {error}")) =
                    Some(Arc::new(round1));
            }));
        }
    }
    pool.submit(jobs);

    // Phase three: the second rounds. A pair runs its second round when the first round held
    // and — in the default mode — when the pair is in the model's deterministic sample. A pair
    // whose first round did not hold needs no second round: its outcome is the first round's.
    let mut jobs: Vec<Box<dyn FnOnce() + Send>> = Vec::new();
    for (model_index, cohort_model) in run.models.iter().enumerate() {
        let samples: BTreeSet<(Format, Format)> =
            sampled_pairs(&cohort_model.id).into_iter().collect();
        for (pair_index, &(format_a, format_b)) in ordered_pairs_shared().iter().enumerate() {
            let held = run.phase_a[model_index][fmt_index(format_a)]
                .lock()
                .unwrap_or_else(|error| panic!("the matrix first-round lock: {error}"))
                .as_ref()
                .is_some_and(|round1| matches!(&**round1, Round1::Ok { .. }));
            if !held {
                continue;
            }
            if !full_mode() && !samples.contains(&(format_a, format_b)) {
                continue;
            }
            let run = Arc::clone(&run);
            let id = cohort_model.id.clone();
            jobs.push(Box::new(move || {
                let started = Instant::now();
                let outcome = compute_pair(&run, model_index, pair_index);
                let elapsed = started.elapsed().as_secs_f64();
                if elapsed > 1.0 {
                    eprintln!(
                        "[matrix:{}] {id}: the pair ({format_a} -> {format_b}) took {:.1}s",
                        run.name, elapsed
                    );
                }
                record_work(&run, model_index, false, elapsed);
                run.outcomes
                    .lock()
                    .unwrap_or_else(|error| panic!("the matrix outcome lock: {error}"))
                    [model_index * pair_count + pair_index] = Some(outcome);
            }));
        }
    }
    pool.submit(jobs);

    // The tally, in the order of the models and of the pairs.
    let pairs = ordered_pairs_shared();
    let mut tally: Tally = pairs.iter().map(|pair| (*pair, Vec::new())).collect();
    let mut passed = 0;
    let mut asserted = 0;
    let mut first_round_only = 0;
    let mut failed = 0;
    let outcomes = run
        .outcomes
        .lock()
        .unwrap_or_else(|error| panic!("the matrix outcome lock: {error}"));
    for (model_index, cohort_model) in run.models.iter().enumerate() {
        for (pair_index, (pair, per_pair)) in tally.iter_mut().enumerate() {
            // A slot without an outcome is a pair whose second round did not run: the first
            // round's outcome, carried through.
            let outcome = outcomes[model_index * pair_count + pair_index]
                .clone()
                .unwrap_or_else(|| project_round1(&run, model_index, pair.0));
            match outcome {
                PairOutcome::Passed => passed += 1,
                PairOutcome::AssertedError { .. } => asserted += 1,
                PairOutcome::FirstRoundOnly => first_round_only += 1,
                PairOutcome::Failed(_) => failed += 1,
            }
            per_pair.push((cohort_model.id.clone(), outcome));
        }
    }
    drop(outcomes);
    assert_eq!(
        failed, 0,
        "the matrix has unpredicted failures; see the FAILED lines below"
    );
    if full_mode() {
        assert_eq!(
            first_round_only, 0,
            "the full mode runs the second round of every pair"
        );
    }

    // The report: one block per cohort, so the four cohorts' lines never interleave.
    let mut report = String::new();
    report.push_str(&format!(
        "--- the conversion matrix, cohort `{}` ({})",
        run.name,
        if full_mode() {
            "full mode"
        } else {
            "default mode"
        }
    ));
    report.push('\n');
    for (model_index, cohort_model) in run.models.iter().enumerate() {
        let (first_seconds, second_seconds) = run.work.lock().unwrap()[model_index];
        report.push_str(&format!(
            "model {}: {:.1}s of work ({:.1}s first round, {:.1}s second round)\n",
            cohort_model.id,
            first_seconds + second_seconds,
            first_seconds,
            second_seconds
        ));
    }
    for ((a, b), per_pair) in &tally {
        let mut pair_passed = 0;
        let mut pair_asserted: BTreeMap<String, usize> = BTreeMap::new();
        let mut pair_first_round_only = 0;
        let mut pair_failed = 0;
        for (_, outcome) in per_pair {
            match outcome {
                PairOutcome::Passed => pair_passed += 1,
                PairOutcome::AssertedError { format, code } => {
                    *pair_asserted
                        .entry(format!("{format}: {code}"))
                        .or_default() += 1
                }
                PairOutcome::FirstRoundOnly => pair_first_round_only += 1,
                PairOutcome::Failed(_) => pair_failed += 1,
            }
        }
        let errors: Vec<String> = pair_asserted
            .iter()
            .map(|(what, count)| format!("{what} x{count}"))
            .collect();
        report.push_str(&format!(
            "pair ({a} -> {b}): {pair_passed} passed, {} asserted-error{}{}{}{}\n",
            pair_asserted.values().sum::<usize>(),
            if pair_asserted.is_empty() { "" } else { "s" },
            if errors.is_empty() {
                String::new()
            } else {
                format!(" ({})", errors.join("; "))
            },
            if pair_first_round_only == 0 {
                String::new()
            } else {
                format!(", {pair_first_round_only} first-round-only")
            },
            if pair_failed == 0 {
                String::new()
            } else {
                format!(", {pair_failed} FAILED")
            },
        ));
        if pair_failed > 0 {
            for (id, outcome) in per_pair {
                if let PairOutcome::Failed(problem) = outcome {
                    report.push_str(&format!("  FAILED {id}: {problem}\n"));
                }
            }
        }
    }
    report.push_str(&format!(
        "cohort `{}`: {} pairs over {} models ({term_excluded} excluded above the term budget, \
         {default_excluded} excluded from the default run), {passed} passed, {asserted} \
         asserted-error, {first_round_only} first-round-only, {failed} failed",
        run.name,
        model_count * pair_count,
        model_count,
    ));
    println!("{report}");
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
        Some(code) if error.codes.iter().any(|entry| entry == code) => PairOutcome::AssertedError {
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

// ---------------------------------------------------------------------------------------------
// The tests: one per cohort
// ---------------------------------------------------------------------------------------------

/// The corpus root, or the skip: with `CONVERSION_MATRIX_REQUIRE` set, the skip is a failure,
/// so a self-skipped acceptance test is not a passed test.
fn corpus_or_skip() -> Option<PathBuf> {
    match std::env::var("BIODIVINE_CORPUS") {
        Ok(value) => Some(PathBuf::from(value)),
        Err(_) => {
            let message = "BIODIVINE_CORPUS is not set; skipping the conversion matrix";
            if std::env::var("CONVERSION_MATRIX_REQUIRE").is_ok() {
                panic!("{message}, and CONVERSION_MATRIX_REQUIRE is set");
            }
            eprintln!("{message}");
            None
        }
    }
}

/// The MaBoSS reference tree, or the skip, as [`corpus_or_skip`].
fn reference_or_skip() -> Option<PathBuf> {
    let reference = PathBuf::from(
        std::env::var("BIODIVINE_MABOSS").unwrap_or_else(|_| "/sandbox/reference/MaBoSS".into()),
    );
    if reference.is_dir() {
        return Some(reference);
    }
    let message = format!(
        "the MaBoSS reference tree is not at {}; skipping the conversion matrix",
        reference.display()
    );
    if std::env::var("CONVERSION_MATRIX_REQUIRE").is_ok() {
        panic!("{message}, and CONVERSION_MATRIX_REQUIRE is set");
    }
    eprintln!("{message}");
    None
}

/// Runs `work` on a thread with a large stack: the cohort builds walk deep conditions, and the
/// comparisons do too.
fn on_big_stack(work: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new()
        .stack_size(1 << 30)
        .spawn(work)
        .expect("spawn a matrix thread")
        .join()
        .expect("the matrix thread did not panic");
}

#[test]
fn matrix_cohort_boolean() {
    let Some(corpus) = corpus_or_skip() else {
        return;
    };
    on_big_stack(move || {
        let cohort = apply_default_exclusions(boolean_cohort(&corpus));
        run_cohort(cohort);
    });
}

#[test]
fn matrix_cohort_multivalued_sbml() {
    let Some(corpus) = corpus_or_skip() else {
        return;
    };
    on_big_stack(move || {
        let cohort = apply_default_exclusions(multivalued_cohort(&corpus));
        run_cohort(cohort);
    });
}

#[test]
fn matrix_cohort_ginsim() {
    let Some(corpus) = corpus_or_skip() else {
        return;
    };
    on_big_stack(move || {
        let cohort = apply_default_exclusions(ginsim_cohort(&corpus));
        run_cohort(cohort);
    });
}

#[test]
fn matrix_cohort_maboss() {
    let Some(reference) = reference_or_skip() else {
        return;
    };
    on_big_stack(move || {
        let cohort = apply_default_exclusions(maboss_cohort(&reference));
        run_cohort(cohort);
    });
}
