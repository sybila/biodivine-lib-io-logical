//! The comparison with the reference implementation of TabularQual (version 0.1.7, MIT
//! licence): every corpus model and every example of the crate goes through both
//! implementations, in both directions, and the two models are compared as function tables —
//! never as texts.
//!
//! The corpus direction starts from the `.aeon` model of a corpus model, converts it to a
//! TabularQual model with this workspace, and writes it as a CSV set. The reference reads
//! that set; the reference then writes the model as an XLSX workbook, and this workspace
//! reads the workbook, converts it back to a logical model, and compares the update
//! functions with the original — structurally, condition by condition (the test helper),
//! which is the function table of the model. The reference runs as a subprocess through
//! `../io-tabular-qual/test-inputs/reference_spreadsheet.py`, which imports the installed
//! `tabularqual` package.
//!
//! Two limits of the reference make a few corpus models take a different, asserted path
//! instead of the full loop (see `docs/tabular-qual-differences.md` of the
//! `biodivine-lib-io-tabular-qual` crate, which explains both with the specification as the
//! deciding source):
//!
//! - Python's `csv` module refuses fields above 131072 bytes and the reference does not
//!   raise the limit, so the reference's reader fails on rule cells above that size. The
//!   harness raises the limit so the comparison can proceed; the failure of the unmodified
//!   reference is a documented difference.
//! - Excel cells hold at most 32767 characters. The reference's writer truncates a longer
//!   rule to its first 32767 characters (openpyxl does this silently), which cuts the rule
//!   in half and leaves a model that cannot be read back. This crate's workbook writer
//!   refuses such a rule with an error instead. The test asserts both behaviours per
//!   model: the reference's workbook holds the truncated rule, this crate's reader
//!   refuses it, and this crate's workbook writer fails on it.
//!
//! # Run it in release mode
//!
//! The deepest corpus models take the reference implementation a minute per read (its CSV
//! reader is quadratic in the rule length); the whole run takes about twenty-five minutes in
//! a release build and considerably longer in a debug build. The comparison walks conditions
//! recursively and a corpus model can nest a hundred thousand operators, so the corpus run
//! happens on a thread with a one-gibibyte stack, as in the crate's other corpus tests. Run
//! it with
//!
//! ```text
//! BIODIVINE_CORPUS=/path/to/corpus cargo test -p biodivine-lib-io-logical --release \
//!     --features tabular-qual,xlsx --test tabular_qual_reference -- --nocapture
//! ```
//!
//! The test needs the `aeon`, `tabular-qual` and `xlsx` features, it self-skips when
//! `BIODIVINE_CORPUS` is unset, and it skips with a printed message when no interpreter
//! imports `tabularqual` — but `scripts/verify.sh` runs it with `TABULARQUAL_REQUIRE=1`,
//! which turns the interpreter skip into a failure, so the gate proves execution.

#![cfg(all(feature = "aeon", feature = "tabular-qual", feature = "xlsx"))]

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

use biodivine_lib_io_aeon::AeonModel;
use biodivine_lib_io_logical::{ConversionOptions, aeon, tabular_qual};
use biodivine_lib_io_tabular_qual::TabularQualModel;
use common::functions_equal;

/// The longest rule Excel can hold in one cell; the reference's writer truncates above it.
const EXCEL_CELL_LIMIT: usize = 32767;

// --- the reference, found and run ---------------------------------------------------------------

/// The path of the harness script that imports the reference package.
fn harness() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("io-tabular-qual")
        .join("test-inputs")
        .join("reference_spreadsheet.py")
}

/// An interpreter that can import `tabularqual`, or `None`.
fn python() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(from_env) = std::env::var("TABULARQUAL_PYTHON") {
        candidates.push(PathBuf::from(from_env));
    }
    candidates.push(PathBuf::from("/sandbox/notes/venv/bin/python3"));
    candidates.push(PathBuf::from("python3"));
    for candidate in candidates {
        let probe = Command::new(&candidate)
            .args(["-c", "import tabularqual"])
            .output();
        if let Ok(output) = probe
            && output.status.success()
        {
            return Some(candidate);
        }
    }
    None
}

/// Runs the harness; `Ok` carries its standard output, `Err` its standard error.
fn run(python: &Path, args: &[&str]) -> Result<String, String> {
    let output = Command::new(python)
        .arg(harness())
        .args(args)
        .output()
        .map_err(|error| format!("cannot run {}: {error}", python.display()))?;
    if output.status.success() {
        String::from_utf8(output.stdout)
            .map_err(|error| format!("the summary is not UTF-8: {error}"))
    } else {
        Err(format!(
            "the reference failed on {:?}: {}",
            args,
            String::from_utf8_lossy(&output.stderr)
        ))
    }
}

/// The number of summary lines whose first field is `kind`.
fn count_lines(summary: &str, kind: &str) -> usize {
    summary
        .lines()
        .filter(|line| line.starts_with(&format!("{kind}\t")))
        .count()
}

/// The interpreter of the reference, or `None` when no interpreter imports `tabularqual`.
/// With `TABULARQUAL_REQUIRE` set, `None` is a failure instead of a skip.
fn require_python() -> Option<PathBuf> {
    match python() {
        Some(python) => Some(python),
        None => {
            let message = "the reference comparison needs an interpreter that imports \
                           `tabularqual` (set TABULARQUAL_PYTHON, or install the reference \
                           into a venv)";
            if std::env::var("TABULARQUAL_REQUIRE").is_ok() {
                panic!("{message}, and TABULARQUAL_REQUIRE is set");
            }
            println!("{message}; skipping");
            None
        }
    }
}

// --- the corpus loop ----------------------------------------------------------------------------

/// What the comparison of one corpus model found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    /// The full loop: the reference read our CSV, wrote a workbook, and we read the
    /// workbook back with every update function equal to the original.
    FullLoop,
    /// A rule is longer than Excel's cell limit: the reference truncated it in the
    /// workbook (asserted: the truncated cell, the refused read, and the error of our own
    /// workbook writer). Everything else of the loop ran: the reference read our CSV and
    /// our own round trip through it preserved every function.
    ExcelCellLimit,
}

/// One corpus model through both implementations. Returns the outcome, or the reason the
/// comparison could not be completed (a failure of the test).
fn compare_corpus_model(python: &Path, dir: &Path, work: &Path) -> Result<Outcome, String> {
    let id = dir
        .file_name()
        .expect("a directory has a name")
        .to_string_lossy()
        .into_owned();
    let fail = |problem: String| format!("{id}: {problem}");

    // The .aeon model is the reference model.
    let aeon_model = AeonModel::parse(
        &std::fs::read_to_string(dir.join("model.aeon"))
            .map_err(|error| format!("{id}: cannot read model.aeon: {error}"))?,
    )
    .map_err(|error| fail(format!("model.aeon does not parse: {error}")))?
    .into_value();
    let original = aeon::to_logical(&aeon_model)
        .map_err(|error| fail(format!(".aeon to_logical failed: {error}")))?
        .into_value();

    // This workspace writes it as a TabularQual CSV set.
    let conversion = tabular_qual::from_logical(&original, &ConversionOptions::default())
        .map_err(|error| fail(format!(".aeon to TabularQual failed: {error}")))?;
    let written = conversion.value();
    let csv_dir = work.join(format!("csv-{id}"));
    let _ = std::fs::remove_dir_all(&csv_dir);
    written
        .write_path(&csv_dir)
        .map_err(|error| fail(format!("cannot write the CSV set: {error}")))?;

    // The row counts of our CSV set, as the sheets of the written model hold them.
    let our_species = written.species_sheet().map_or(0, |sheet| sheet.len());
    let our_transitions = written.transitions_sheet().map_or(0, |sheet| sheet.len());
    let our_interactions = written.interactions_sheet().map_or(0, |sheet| sheet.len());

    // Rules above Excel's cell limit take the asserted path.
    let overflow = run(python, &["check-overflow", &csv_dir.display().to_string()])
        .map_err(|error| fail(format!("check-overflow failed: {error}")))?;
    let overflow: Vec<usize> = overflow
        .lines()
        .filter_map(|line| line.split('\t').nth(3))
        .filter_map(|length| length.parse::<usize>().ok())
        .filter(|length| *length > EXCEL_CELL_LIMIT)
        .collect();
    if !overflow.is_empty() {
        return compare_overflow_model(python, &csv_dir, work, &overflow, &original);
    }

    // The reference reads our CSV set; it sees the same model.
    let summary = run(python, &["read-csv", &csv_dir.display().to_string()])
        .map_err(|error| fail(format!("the reference refuses our CSV set: {error}")))?;
    for (kind, ours) in [
        ("SPECIES", our_species),
        ("TRANSITION", our_transitions),
        ("INTERACTION", our_interactions),
    ] {
        let theirs = count_lines(&summary, kind);
        if theirs != ours {
            return Err(fail(format!(
                "the reference reads {theirs} {kind} rows, our CSV set has {ours}"
            )));
        }
    }

    // Our own round trip through the CSV set preserves every function (isolates our side).
    let ours = TabularQualModel::read_path(&csv_dir)
        .map_err(|error| fail(format!("we cannot read back our own CSV set: {error}")))?
        .into_value();
    let ours_back = tabular_qual::to_logical(&ours)
        .map_err(|error| fail(format!("to_logical on our CSV set failed: {error}")))?;
    functions_equal(&original, ours_back.value())
        .map_err(|error| fail(format!("our CSV round trip is incomparable: {error}")))?
        .map_or(Ok(()), |variable| {
            Err(fail(format!("our CSV round trip differs at `{variable}`")))
        })?;

    // Our own workbook: the reference reads it and sees the same model.
    let workbook = work.join(format!("ours-{id}.xlsx"));
    let _ = std::fs::remove_file(&workbook);
    written
        .write_workbook_path(&workbook)
        .map_err(|error| fail(format!("our workbook writer refuses the model: {error}")))?;
    let our_workbook_view = run(python, &["read-xlsx", &workbook.display().to_string()])
        .map_err(|error| fail(format!("the reference refuses our workbook: {error}")))?;
    let theirs = count_lines(&our_workbook_view, "SPECIES");
    if theirs != our_species {
        return Err(fail(format!(
            "the reference reads {theirs} species from our workbook, the sheet has {our_species}"
        )));
    }

    // The reference writes the model as a workbook; we read it back, and every update
    // function equals the original.
    let reference_workbook = work.join(format!("reference-{id}.xlsx"));
    let _ = std::fs::remove_file(&reference_workbook);
    run(
        python,
        &[
            "write-xlsx",
            &csv_dir.display().to_string(),
            &reference_workbook.display().to_string(),
        ],
    )
    .map_err(|error| fail(format!("the reference cannot write a workbook: {error}")))?;
    let read = TabularQualModel::read_workbook_path(&reference_workbook)
        .map_err(|error| fail(format!("we cannot read the reference workbook: {error}")))?;
    let back = tabular_qual::to_logical(&read.into_value()).map_err(|error| {
        fail(format!(
            "to_logical on the reference workbook failed: {error}"
        ))
    })?;
    functions_equal(&original, back.value())
        .map_err(|error| {
            fail(format!(
                "the reference workbook round trip is incomparable: {error}"
            ))
        })?
        .map_or(Ok(()), |variable| {
            Err(fail(format!(
                "the reference workbook round trip differs at `{variable}`"
            )))
        })?;
    Ok(Outcome::FullLoop)
}

/// A model with a rule above Excel's cell limit: everything the reference can still do
/// with it runs, and the three truncation behaviours are asserted.
fn compare_overflow_model(
    python: &Path,
    csv_dir: &Path,
    work: &Path,
    overflow: &[usize],
    original: &biodivine_lib_io_logical::LogicalModel,
) -> Result<Outcome, String> {
    let id = csv_dir
        .file_name()
        .expect("a directory has a name")
        .to_string_lossy()
        .into_owned()
        .strip_prefix("csv-")
        .expect("named after the model")
        .to_string();
    let fail = |problem: String| format!("{id}: {problem}");

    // The reference reads our CSV set (the harness raised Python's field-size limit for
    // this; the unmodified reference refuses cells above 131072 bytes).
    run(python, &["read-csv", &csv_dir.display().to_string()])
        .map_err(|error| fail(format!("the reference refuses our CSV set: {error}")))?;

    // Our own round trip through the CSV set preserves every function.
    let ours = TabularQualModel::read_path(csv_dir)
        .map_err(|error| fail(format!("we cannot read back our own CSV set: {error}")))?
        .into_value();
    let ours_back = tabular_qual::to_logical(&ours)
        .map_err(|error| fail(format!("to_logical on our CSV set failed: {error}")))?;
    functions_equal(original, ours_back.value())
        .map_err(|error| fail(format!("our CSV round trip is incomparable: {error}")))?
        .map_or(Ok(()), |variable| {
            Err(fail(format!("our CSV round trip differs at `{variable}`")))
        })?;

    // Our own workbook writer refuses the model instead of truncating a rule.
    let workbook = work.join(format!("ours-{id}.xlsx"));
    let _ = std::fs::remove_file(&workbook);
    match ours.write_workbook_path(&workbook) {
        Ok(()) => {
            return Err(fail(
                "our workbook writer wrote a rule above Excel's cell limit".to_string(),
            ));
        }
        Err(error) => {
            // The expected refusal; the error says why.
            if !error.to_string().contains("32,767") {
                return Err(fail(format!(
                    "our workbook writer refused the model for another reason: {error}"
                )));
            }
        }
    }

    // The reference writes a workbook: it truncates the rule to the first 32767
    // characters, and the truncated rule cannot be read back.
    let reference_workbook = work.join(format!("reference-{id}.xlsx"));
    let _ = std::fs::remove_file(&reference_workbook);
    run(
        python,
        &[
            "write-xlsx",
            &csv_dir.display().to_string(),
            &reference_workbook.display().to_string(),
        ],
    )
    .map_err(|error| fail(format!("the reference cannot write a workbook: {error}")))?;
    // The reference's writer truncated every rule above the limit to its first 32767
    // characters. The check reads the cells with openpyxl directly, because the reference's
    // own reader refuses the truncated rules (its reader validates the species references of
    // a rule and the truncation cuts one in half — for ten of the twelve models the
    // reference cannot even read back the workbook it just wrote).
    let truncation = run(
        python,
        &[
            "check-truncation",
            &csv_dir.display().to_string(),
            &reference_workbook.display().to_string(),
        ],
    )
    .map_err(|error| fail(format!("check-truncation failed: {error}")))?;
    if truncation.lines().any(|line| line.starts_with("ROWCOUNT")) {
        return Err(fail(
            "the reference's workbook holds a different number of rows than our CSV set"
                .to_string(),
        ));
    }
    let truncated: Vec<&str> = truncation
        .lines()
        .filter(|line| line.starts_with("TRUNCATED"))
        .collect();
    if truncated.len() != overflow.len() {
        return Err(fail(format!(
            "check-overflow reported {} rules above the cell limit, check-truncation \
             reported {}",
            overflow.len(),
            truncated.len()
        )));
    }
    for line in &truncated {
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() != 5
            || fields[2]
                .parse::<usize>()
                .map_or(true, |l| l <= EXCEL_CELL_LIMIT)
            || fields[3] != EXCEL_CELL_LIMIT.to_string()
            || fields[4] != "True"
        {
            return Err(fail(format!(
                "the reference did not truncate the rule to the first {EXCEL_CELL_LIMIT} \
                 characters: {line}"
            )));
        }
    }
    // The truncated workbook cannot be read back: the truncated rule is broken.
    if TabularQualModel::read_workbook_path(&reference_workbook).is_ok() {
        return Err(fail(
            "the truncated workbook reads back, although a truncated rule is broken".to_string(),
        ));
    }
    Ok(Outcome::ExcelCellLimit)
}

/// The corpus test: every model of the corpus through both implementations.
#[test]
fn corpus_models_round_trip_through_the_reference_implementation() {
    let Some(python) = require_python() else {
        return;
    };
    let corpus = match std::env::var("BIODIVINE_CORPUS") {
        Ok(corpus) => PathBuf::from(corpus),
        Err(_) => {
            println!(
                "BIODIVINE_CORPUS is not set; skipping the reference comparison over the corpus"
            );
            return;
        }
    };
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(&corpus)
        .unwrap_or_else(|error| panic!("cannot read the corpus {}: {error}", corpus.display()))
        .map(|entry| entry.expect("a corpus entry").path())
        .filter(|path| {
            path.is_dir()
                && path.join("model.aeon").is_file()
                && path
                    .file_name()
                    .map(|name| {
                        name.len() == 3
                            && name.to_string_lossy().bytes().all(|b| b.is_ascii_digit())
                    })
                    .unwrap_or(false)
        })
        .collect();
    dirs.sort();
    assert!(
        !dirs.is_empty(),
        "the corpus {} holds no model directories",
        corpus.display()
    );

    let work = std::env::temp_dir().join("biodivine-tq-reference-comparison");
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).expect("the work directory is created");

    // The condition walk of the comparison is recursive, and a corpus model can nest a
    // hundred thousand operators, so the run happens on a thread with a large stack (the
    // same reason the corpus round-trip test of this crate does it).
    let cleanup = work.clone();
    let (total, full, limited, problems) = std::thread::Builder::new()
        .stack_size(1 << 30)
        .spawn(move || {
            let (full, limited, problems) = run_corpus_comparison(&python, &dirs, &work);
            (dirs.len(), full, limited, problems)
        })
        .expect("spawn the comparison thread")
        .join()
        .expect("the comparison thread did not panic");
    let _ = std::fs::remove_dir_all(&cleanup);
    println!(
        "corpus comparison: {total} models, {full} through the full loop, \
         {limited} above Excel's cell limit (asserted path), {} problems",
        problems.len()
    );
    for problem in &problems {
        println!("  PROBLEM {problem}");
    }
    assert!(
        problems.is_empty(),
        "{} of {total} corpus models did not survive the comparison with the reference",
        problems.len()
    );
}

/// The loop over the corpus directories; returns the counts and the problems.
fn run_corpus_comparison(
    python: &Path,
    dirs: &[PathBuf],
    work: &Path,
) -> (usize, usize, Vec<String>) {
    let mut full = 0;
    let mut limited = 0;
    let mut problems = Vec::new();
    for dir in dirs {
        match compare_corpus_model(python, dir, work) {
            Ok(Outcome::FullLoop) => full += 1,
            Ok(Outcome::ExcelCellLimit) => limited += 1,
            Err(problem) => problems.push(problem),
        }
    }
    (full, limited, problems)
}

// --- the examples -------------------------------------------------------------------------------

/// The CSV examples of the crate, in `test-inputs` of `biodivine-lib-io-tabular-qual`.
fn csv_examples() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("io-tabular-qual")
        .join("test-inputs");
    [
        "toy_example",
        "faure2006",
        "multivalued",
        "quoted_names",
        "unknown_content",
        "constants",
        "interactions",
    ]
    .iter()
    .map(|name| root.join(name))
    .collect()
}

/// The workbooks the reference wrote, copied into `test-inputs` of the format crate.
fn reference_workbooks() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("io-tabular-qual")
        .join("test-inputs")
        .join("reference_xlsx");
    let mut paths: Vec<PathBuf> = std::fs::read_dir(&root)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", root.display()))
        .map(|entry| entry.expect("an entry").path())
        .filter(|path| {
            path.extension()
                .map(|e| e.eq_ignore_ascii_case("xlsx"))
                .unwrap_or(false)
        })
        .collect();
    paths.sort();
    paths
}

/// The function tables of two models are preserved: the same variables with the same maximum
/// levels, and for every variable either the same update function or no update function in
/// both models.
///
/// This is [`functions_equal`] with one relaxation, for the examples of the crate: the
/// `interactions` example holds a species that has a regulation and no rules, which is a
/// partially specified update function — the model says what the species does not do, and the
/// comparison of a round trip is that the round trip preserved what the model says. A function
/// the round trip turned unknown, or one that appears unknown in only one of the two models, is
/// a difference. The corpus comparison uses the strict helper, because a corpus model never has
/// a partially specified species.
fn functions_preserved(
    first: &biodivine_lib_io_logical::LogicalModel,
    second: &biodivine_lib_io_logical::LogicalModel,
) -> Result<Option<String>, String> {
    use biodivine_lib_io_logical::{Condition, UpdateFunction};

    fn conditions_equal(a: &Condition, b: &Condition) -> bool {
        match (a, b) {
            (
                Condition::Comparison {
                    variable: x,
                    operator: op,
                    level: k,
                },
                Condition::Comparison {
                    variable: y,
                    operator: op2,
                    level: k2,
                },
            ) => x == y && op == op2 && k == k2,
            (Condition::True, Condition::True) | (Condition::False, Condition::False) => true,
            (Condition::Not(x), Condition::Not(y)) => conditions_equal(x, y),
            (Condition::And(xs), Condition::And(ys)) | (Condition::Or(xs), Condition::Or(ys)) => {
                xs.len() == ys.len() && xs.iter().zip(ys).all(|(x, y)| conditions_equal(x, y))
            }
            _ => false,
        }
    }

    for variable in first.variables() {
        let Some(other) = second.find_variable(variable.identifier()) else {
            return Ok(Some(format!(
                "the second model has no `{}`",
                variable.identifier()
            )));
        };
        if variable.max_level() != other.max_level() {
            return Ok(Some(format!(
                "the maximum level of `{}` differs",
                variable.identifier()
            )));
        }
        match (variable.update_function(), other.update_function()) {
            (UpdateFunction::Unknown, UpdateFunction::Unknown) => {}
            (
                UpdateFunction::Specified {
                    terms: before,
                    default_level: d1,
                },
                UpdateFunction::Specified {
                    terms: after,
                    default_level: d2,
                },
            ) => {
                if before.len() != after.len() || d1 != d2 {
                    return Ok(Some(format!(
                        "the update function of `{}` has {} terms and default {d1} in the first \
                         model, {} terms and default {d2} in the second",
                        variable.identifier(),
                        before.len(),
                        after.len()
                    )));
                }
                for (x, y) in before.iter().zip(after) {
                    if x.level() != y.level() || !conditions_equal(x.condition(), y.condition()) {
                        return Ok(Some(format!(
                            "a term of `{}` differs: level {} with {:?} in the first model, level \
                             {} with {:?} in the second",
                            variable.identifier(),
                            x.level(),
                            x.condition(),
                            y.level(),
                            y.condition()
                        )));
                    }
                }
            }
            (a, b) => {
                return Ok(Some(format!(
                    "the update function of `{}` is unknown in one model and not in the other \
                     (unknown: {}, unknown: {})",
                    variable.identifier(),
                    a.is_unknown(),
                    b.is_unknown()
                )));
            }
        }
    }
    for variable in second.variables() {
        if first.find_variable(variable.identifier()).is_none() {
            return Ok(Some(format!(
                "the first model has no `{}`",
                variable.identifier()
            )));
        }
    }
    Ok(None)
}

/// One logical model through both implementations, from a TabularQual model we wrote
/// ourselves: the reference reads the CSV set and writes a workbook, we read the workbook
/// back, and the update functions must equal the original ones.
fn example_loop(
    python: &Path,
    name: &str,
    written: &TabularQualModel,
    original: &biodivine_lib_io_logical::LogicalModel,
    work: &Path,
) -> Result<(), String> {
    let fail = |problem: String| format!("{name}: {problem}");
    let csv_dir = work.join(format!("csv-{name}"));
    let _ = std::fs::remove_dir_all(&csv_dir);
    written
        .write_path(&csv_dir)
        .map_err(|error| fail(format!("cannot write the CSV set: {error}")))?;

    let summary = run(python, &["read-csv", &csv_dir.display().to_string()])
        .map_err(|error| fail(format!("the reference refuses our CSV set: {error}")))?;
    let our_species = written.species_sheet().map_or(0, |sheet| sheet.len());
    let our_transitions = written.transitions_sheet().map_or(0, |sheet| sheet.len());
    for (kind, ours) in [("SPECIES", our_species), ("TRANSITION", our_transitions)] {
        let theirs = count_lines(&summary, kind);
        if theirs != ours {
            return Err(fail(format!(
                "the reference reads {theirs} {kind} rows, our CSV set has {ours}"
            )));
        }
    }

    let reference_workbook = work.join(format!("reference-{name}.xlsx"));
    let _ = std::fs::remove_file(&reference_workbook);
    run(
        python,
        &[
            "write-xlsx",
            &csv_dir.display().to_string(),
            &reference_workbook.display().to_string(),
        ],
    )
    .map_err(|error| fail(format!("the reference cannot write a workbook: {error}")))?;
    let read = TabularQualModel::read_workbook_path(&reference_workbook)
        .map_err(|error| fail(format!("we cannot read the reference workbook: {error}")))?;
    let back = tabular_qual::to_logical(&read.into_value()).map_err(|error| {
        fail(format!(
            "to_logical on the reference workbook failed: {error}"
        ))
    })?;
    functions_preserved(original, back.value()).map_err(fail)?;
    Ok(())
}

/// Every CSV example of the crate: this workspace writes it, the reference reads the
/// result and writes it back, and the function tables of the two ends are equal.
#[test]
fn the_examples_round_trip_through_the_reference_implementation() {
    let Some(python) = require_python() else {
        return;
    };
    let work = std::env::temp_dir().join("biodivine-tq-reference-examples");
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).expect("the work directory is created");

    let mut problems = Vec::new();
    let mut compared = 0;
    for dir in csv_examples() {
        let name = dir
            .file_name()
            .expect("a directory has a name")
            .to_string_lossy()
            .into_owned();
        let result = (|| -> Result<(), String> {
            let written = TabularQualModel::read_path(&dir)
                .map_err(|error| format!("we cannot read the example: {error}"))?
                .into_value();
            let original = tabular_qual::to_logical(&written)
                .map_err(|error| format!("to_logical on the example failed: {error}"))?
                .into_value();
            let rewritten = tabular_qual::from_logical(&original, &ConversionOptions::default())
                .map_err(|error| format!("from_logical on the example failed: {error}"))?
                .into_value();
            example_loop(&python, &name, &rewritten, &original, &work)
        })();
        match result {
            Ok(()) => compared += 1,
            Err(problem) => problems.push(problem),
        }
    }
    let _ = std::fs::remove_dir_all(&work);
    println!(
        "example comparison: {compared} of {} CSV examples through the full loop",
        csv_examples().len()
    );
    for problem in &problems {
        println!("  PROBLEM {problem}");
    }
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(
        compared,
        csv_examples().len(),
        "every CSV example must be compared"
    );
}

/// Every workbook the reference wrote: the reference reads it and writes it back, we read
/// both ends, and the function tables are equal; then our own export of the same model
/// goes through the reference and comes back equal.
#[test]
fn the_reference_workbooks_round_trip_through_our_crate_and_back() {
    let Some(python) = require_python() else {
        return;
    };
    let work = std::env::temp_dir().join("biodivine-tq-reference-workbooks");
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).expect("the work directory is created");

    let mut problems = Vec::new();
    let mut compared = 0;
    let mut inconsistent = 0;
    for workbook in reference_workbooks() {
        let name = workbook
            .file_stem()
            .expect("a file has a stem")
            .to_string_lossy()
            .into_owned();
        let result = (|| -> Result<(), String> {
            // reference → us
            let read = TabularQualModel::read_workbook_path(&workbook)
                .map_err(|error| format!("we cannot read {}: {error}", workbook.display()))?
                .into_value();

            // The reference's own multivalued example is internally inconsistent: its Species
            // sheet gives every species `MaxLevel` 1, while its Transitions sheet has rules at
            // levels 2 and 3 (the example was made from the Boolean one and the maximum levels
            // were never raised). Our converter refuses it, which is the correct behaviour —
            // the workbook breaks the format's own rule that a rule level lies within the
            // maximum level of its species. The refusal is asserted here instead of comparing
            // functions, and the difference is explained in
            // `docs/tabular-qual-differences.md`.
            if name == "ToyExample_multivalue" {
                let error = tabular_qual::to_logical(&read)
                    .err()
                    .map(|error| error.to_string())
                    .ok_or(format!(
                        "{name}: our converter accepts an inconsistent workbook"
                    ))?;
                if !error.contains("level-out-of-range") {
                    return Err(format!(
                        "{name}: our converter refuses the inconsistent workbook for another \
                         reason: {error}"
                    ));
                }
                println!(
                    "{name}: the reference's own example is inconsistent (rules above the \
                     maximum level); our converter refuses it — asserted, not compared"
                );
                return Ok(());
            }

            let original = tabular_qual::to_logical(&read)
                .map_err(|error| format!("to_logical on {name} failed: {error}"))?
                .into_value();

            // reference → reference → us: the reference rewrites its own workbook, and the
            // function tables of the two ends are equal.
            let rewritten = work.join(format!("reference-{name}.xlsx"));
            let _ = std::fs::remove_file(&rewritten);
            run(
                &python,
                &[
                    "write-xlsx-from-xlsx",
                    &workbook.display().to_string(),
                    &rewritten.display().to_string(),
                ],
            )
            .map_err(|error| format!("write-xlsx-from-xlsx failed: {error}"))?;
            let read = TabularQualModel::read_workbook_path(&rewritten)
                .map_err(|error| format!("we cannot read the rewritten {name}: {error}"))?
                .into_value();
            let back = tabular_qual::to_logical(&read)
                .map_err(|error| format!("to_logical on the rewritten {name} failed: {error}"))?;
            functions_preserved(&original, back.value())
                .map_err(|problem| format!("{name}: the rewritten workbook differs: {problem}"))?;

            // us → reference → us: our export of the same model survives the reference.
            let written = tabular_qual::from_logical(&original, &ConversionOptions::default())
                .map_err(|error| format!("from_logical on {name} failed: {error}"))?
                .into_value();
            example_loop(&python, &name, &written, &original, &work)
        })();
        match result {
            Ok(()) => {
                if name == "ToyExample_multivalue" {
                    inconsistent += 1;
                } else {
                    compared += 1;
                }
            }
            Err(problem) => problems.push(problem),
        }
    }
    let _ = std::fs::remove_dir_all(&work);
    println!(
        "workbook comparison: {compared} reference workbooks through both loops, \
         {inconsistent} inconsistent in the reference and refused by us"
    );
    for problem in &problems {
        println!("  PROBLEM {problem}");
    }
    assert!(problems.is_empty(), "{problems:?}");
    let workbooks = reference_workbooks();
    assert!(
        !workbooks.is_empty(),
        "no reference workbook found in test-inputs"
    );
    assert_eq!(
        compared + inconsistent,
        workbooks.len(),
        "every reference workbook must be handled"
    );
}
