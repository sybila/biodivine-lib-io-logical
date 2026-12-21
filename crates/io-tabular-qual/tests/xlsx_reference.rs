//! Interoperation with the reference implementation of TabularQual (version 0.1.7, MIT licence):
//! the reference reads a workbook this crate wrote, over every CSV fixture of the crate, and a
//! workbook the reference wrote is read by this crate.
//!
//! The reference runs as a subprocess: `test-inputs/reference_spreadsheet.py` imports the
//! installed `tabularqual` package and prints a deterministic summary of what it reads. The
//! comparison is the reference's own view of two files — the workbook we wrote and the CSV set —
//! so that every quirk of the reference cancels out and a difference is a difference of the
//! files, not of the reader paths.
//!
//! The interpreter is found in this order: `$TABULARQUAL_PYTHON`, then
//! `/sandbox/notes/venv/bin/python3` (the environment this run's `notes/setup.sh` builds), then
//! `python3` on the PATH; each candidate must import `tabularqual`. Without one, the tests skip
//! with a printed message — a skip is never a pass: `scripts/verify.sh` runs this suite with
//! `TABULARQUAL_REQUIRE=1`, which turns the skip into a failure, so the gate proves execution.

#![cfg(feature = "xlsx")]

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn harness() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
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

/// Runs the harness; a failure of the harness is a test failure with its message.
fn run(python: &Path, args: &[&str]) -> String {
    let output = Command::new(python)
        .arg(harness())
        .args(args)
        .output()
        .unwrap_or_else(|error| panic!("cannot run {}: {error}", python.display()));
    assert!(
        output.status.success(),
        "the reference failed on {:?}: {}",
        args,
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).expect("the summary is UTF-8")
}

/// The reference reads our workbook and the CSV set to the same model, for every fixture.
#[test]
fn the_reference_reads_a_workbook_we_wrote() {
    let Some(python) = python() else {
        let message = "skipping the reference comparison: no interpreter imports `tabularqual` \
                       (set TABULARQUAL_PYTHON, or install the reference into a venv)";
        if std::env::var("TABULARQUAL_REQUIRE").is_ok() {
            panic!("{message}, and TABULARQUAL_REQUIRE is set");
        }
        println!("{message}");
        return;
    };
    let fixtures = [
        "toy_example",
        "faure2006",
        "multivalued",
        "quoted_names",
        "unknown_content",
        "constants",
        "interactions",
    ];
    let dir = std::env::temp_dir().join("biodivine-tabular-qual-xlsx-reference");
    std::fs::create_dir_all(&dir).expect("a temporary directory");
    let mut compared = 0;
    for name in fixtures {
        let model = common::fixture(name);
        let workbook = dir.join(format!("{name}.xlsx"));
        let file = std::fs::File::create(&workbook).expect("a writable temporary file");
        model
            .write_workbook(std::io::BufWriter::new(file))
            .unwrap_or_else(|error| panic!("the fixture `{name}` does not write: {error}"));
        let from_our_workbook = run(&python, &["read-xlsx", &workbook.to_string_lossy()]);
        let from_csv = run(
            &python,
            &[
                "read-csv",
                &Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("test-inputs")
                    .join(name)
                    .to_string_lossy(),
            ],
        );
        // The comparison is not vacuous: the fixture must hold species and rules.
        assert!(
            from_our_workbook.contains("SPECIES\t"),
            "the reference read no species from our workbook of `{name}`"
        );
        assert!(
            from_our_workbook.contains("TRANSITION\t"),
            "the reference read no transitions from our workbook of `{name}`"
        );
        assert_eq!(
            from_our_workbook, from_csv,
            "the reference reads a different model from our workbook of `{name}` than from \
             its CSV set"
        );
        compared += 1;
    }
    // The suite compared something; a zero here means the fixtures moved.
    assert_eq!(compared, fixtures.len());
}

/// A workbook the reference wrote (its own writer, over one of our CSV sets) is read by this
/// crate. The reference's writer rewrites species ids to names and rules to reference them, so
/// the model is not equal to the CSV one; what this test checks is that our reader takes the
/// reference's output, and that the result is stable through our own writer and reader.
#[test]
fn a_workbook_the_reference_wrote_is_read_by_us() {
    let Some(python) = python() else {
        let message = "skipping the reference comparison: no interpreter imports `tabularqual` \
                       (set TABULARQUAL_PYTHON, or install the reference into a venv)";
        if std::env::var("TABULARQUAL_REQUIRE").is_ok() {
            panic!("{message}, and TABULARQUAL_REQUIRE is set");
        }
        println!("{message}");
        return;
    };
    let dir = std::env::temp_dir().join("biodivine-tabular-qual-xlsx-reference");
    std::fs::create_dir_all(&dir).expect("a temporary directory");
    let csv = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("test-inputs")
        .join("toy_example");
    let workbook = dir.join("reference-wrote.xlsx");
    run(
        &python,
        &[
            "write-xlsx",
            &csv.to_string_lossy(),
            &workbook.to_string_lossy(),
        ],
    );
    let parsed = biodivine_lib_io_tabular_qual::TabularQualModel::read_workbook_path(&workbook)
        .unwrap_or_else(|error| {
            panic!(
                "the workbook the reference wrote does not read: {error} (at {})",
                workbook.display()
            )
        });
    let model = parsed.into_value();
    // The toy model: five species and five rules, as the reference read them from the CSV set.
    assert_eq!(model.species_sheet().expect("sheet").len(), 5);
    assert_eq!(model.transitions_sheet().expect("sheet").len(), 5);
    // The model survives our own writer and reader unchanged.
    let mut again = Vec::new();
    model.write_workbook(&mut again).expect("writes");
    let read_again = biodivine_lib_io_tabular_qual::TabularQualModel::read_workbook_bytes(&again)
        .expect("reads")
        .into_value();
    assert_eq!(read_again, model);
}
