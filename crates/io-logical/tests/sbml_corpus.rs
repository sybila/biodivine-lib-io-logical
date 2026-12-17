//! The corpus tests of the SBML-qual converter: every corpus `model.sbml` equals its `.aeon`
//! version, every export validates, and every multi-valued model survives the round trip.
//!
//! # Run it in release mode
//!
//! The comparison walks conditions and encodes update functions as BDDs over corpus models whose
//! expression lines reach a megabyte; in a debug build the run takes tens of minutes, in release
//! a few. Run it with
//!
//! ```text
//! BIODIVINE_CORPUS=/path/to/corpus cargo test -p biodivine-lib-io-logical --release \
//!     --test sbml_corpus -- --nocapture
//! ```
//!
//! The test needs the `sbml` feature and self-skips when `BIODIVINE_CORPUS` is unset.

#![cfg(all(feature = "sbml", feature = "aeon"))]

mod common;

use std::path::{Path, PathBuf};

use biodivine_lib_io_aeon::AeonModel;
use biodivine_lib_io_logical::{ConversionOptions, aeon, sbml};
use biodivine_lib_sbml::{Sbml, SbmlIssueSeverity};
use common::functions_equal;

/// The corpus root, or a message that says how to set it.
fn corpus_root() -> Option<PathBuf> {
    match std::env::var("BIODIVINE_CORPUS") {
        Ok(value) => Some(PathBuf::from(value)),
        Err(_) => {
            eprintln!("BIODIVINE_CORPUS is not set; skipping the SBML corpus test");
            None
        }
    }
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn model_dirs(corpus: &Path) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(corpus)
        .expect("read the corpus root")
        .map(|entry| entry.expect("a corpus entry").path())
        .filter(|path| path.is_dir() && path.join("model.sbml").is_file())
        .collect();
    dirs.sort();
    dirs
}

/// The models whose `.aeon` export nests deeper than `biodivine-lib-sbml` validates: its
/// `validate` refuses any document nested deeper than [`biodivine_lib_sbml::MAX_DOCUMENT_DEPTH`]
/// elements, and these twelve models have expression chains deeper than that. The written
/// documents are within the format (the corpus ships equally deep ones); only the library's
/// validation walk stops. The round trip is still checked for them by reading and comparing.
/// The set is asserted to match exactly.
const DEPTH_LIMITED_MODELS: [&str; 12] = [
    "079", "146", "159", "248", "251", "253", "254", "255", "256", "261", "263", "285",
];

/// Every corpus `model.sbml` converts to a model whose update functions equal its `.aeon`
/// version, and the conversion of the `.aeon` version back to SBML validates without an error
/// (except where the library refuses to validate at all — see [`DEPTH_LIMITED_MODELS`]).
#[test]
fn corpus_sbml_models_equal_their_aeon_versions() {
    let Some(corpus) = corpus_root() else {
        return;
    };
    let dirs = model_dirs(&corpus);
    assert!(
        dirs.len() >= 285,
        "the corpus should hold at least 285 models, found {}",
        dirs.len()
    );

    // The comparison walks conditions recursively, and a corpus line can nest a hundred thousand
    // operators, so the run happens on a thread with a large stack.
    std::thread::Builder::new()
        .stack_size(1024 * 1024 * 1024)
        .spawn(move || {
            let mut failures = Vec::new();
            let mut depth_limited: Vec<String> = Vec::new();
            for dir in &dirs {
                let id = dir
                    .file_name()
                    .expect("a directory has a name")
                    .to_string_lossy()
                    .into_owned();

                // The `.aeon` model is the reference.
                let aeon_model = AeonModel::parse(&read(&dir.join("model.aeon")))
                    .unwrap_or_else(|error| panic!("{id}: model.aeon does not parse: {error}"))
                    .into_value();
                let reference = aeon::to_logical(&aeon_model)
                    .unwrap_or_else(|error| panic!("{id}: .aeon to_logical failed: {error}"))
                    .into_value();

                // The shipped SBML against it.
                let document = Sbml::read_str(&read(&dir.join("model.sbml")))
                    .unwrap_or_else(|error| panic!("{id}: model.sbml does not read: {error}"));
                let from_sbml = sbml::to_logical(&document)
                    .unwrap_or_else(|error| panic!("{id}: model.sbml to_logical failed: {error}"))
                    .into_value();
                match functions_equal(&from_sbml, &reference) {
                    Ok(None) => {}
                    Ok(Some(variable)) => {
                        failures.push(format!("{id}: differs at `{variable}`"));
                    }
                    Err(error) => {
                        failures.push(format!("{id}: incomparable: {error}"));
                    }
                }

                // The conversion of the `.aeon` model back to SBML, and the round trip through
                // it: the document validates without an error, and what it says reads back as
                // the model the corpus ships.
                let exported = sbml::from_logical(&reference, &ConversionOptions::default())
                    .unwrap_or_else(|error| {
                        panic!("{id}: .aeon to SBML from_logical failed: {error}")
                    })
                    .into_value();
                match exported.validate() {
                    Ok(issues) => {
                        let errors: Vec<String> = issues
                            .iter()
                            .filter(|issue| matches!(issue.severity(), SbmlIssueSeverity::Error))
                            .map(|issue| format!("{}: {}", issue.rule(), issue.message()))
                            .collect();
                        if !errors.is_empty() {
                            failures.push(format!(
                                "{id}: the exported document has {} validation errors, \
                                 first: {}",
                                errors.len(),
                                errors[0]
                            ));
                            continue;
                        }
                    }
                    Err(error) => {
                        // The library refuses to validate documents nested deeper than
                        // `MAX_DOCUMENT_DEPTH`; that is its guard, not a fault of the document.
                        let message = error.to_string();
                        if message.contains("depth") {
                            depth_limited.push(id.clone());
                        } else {
                            failures.push(format!("{id}: validate failed: {message}"));
                            continue;
                        }
                    }
                }
                let re_read = Sbml::read_str(&exported.to_xml_string().expect("serialize"))
                    .unwrap_or_else(|error| panic!("{id}: the export does not read: {error}"));
                let round = sbml::to_logical(&re_read)
                    .unwrap_or_else(|error| panic!("{id}: the export to_logical failed: {error}"))
                    .into_value();
                match functions_equal(&round, &reference) {
                    Ok(None) => {}
                    Ok(Some(variable)) => {
                        failures.push(format!("{id}: the SBML round trip differs at `{variable}`"));
                    }
                    Err(error) => {
                        failures.push(format!(
                            "{id}: the SBML round trip is incomparable: {error}"
                        ));
                    }
                }
            }
            // The depth-limited set must match the documented list exactly: a model that is
            // silently skipped or fails without a documented reason is a failure.
            let mut depth_limited = depth_limited;
            depth_limited.sort();
            let mut expected: Vec<String> = DEPTH_LIMITED_MODELS
                .iter()
                .map(|s| (*s).to_owned())
                .collect();
            expected.sort();
            if depth_limited != expected {
                failures.push(format!(
                    "the depth-limited set differs from the documented one:\n  found:    \
                     {depth_limited:?}\n  documented: {expected:?}"
                ));
            }
            if !failures.is_empty() {
                panic!(
                    "{} of {} models failed:\n{}",
                    failures.len(),
                    dirs.len(),
                    failures.join("\n")
                );
            }
            eprintln!(
                "all {} corpus SBML models equal their .aeon versions ({} of them deeper than \
                 the library validates: {depth_limited:?})",
                dirs.len(),
                depth_limited.len()
            );
        })
        .expect("spawn the worker thread")
        .join()
        .expect("the worker thread panics carry the failure message");
}

/// Every multi-valued model survives the round trip SBML → model → SBML → model: the re-read
/// model equals the disjointed first one in every variable — the export makes the terms
/// disjoint (which preserves the level every state selects) and writes everything else the
/// common model holds, so what comes back is exactly that rewrite — and the document validates
/// without an error.
#[test]
fn multivalued_round_trip_preserves_function_tables() {
    let Some(corpus) = corpus_root() else {
        return;
    };
    let directory = corpus.join("multivalued");
    let mut files: Vec<PathBuf> = std::fs::read_dir(&directory)
        .unwrap_or_else(|error| panic!("read {}: {error}", directory.display()))
        .map(|entry| entry.expect("an entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "sbml"))
        .collect();
    files.sort();
    assert!(
        files.len() >= 51,
        "the multivalued corpus should hold at least 51 models, found {}",
        files.len()
    );

    let mut failures = Vec::new();
    for file in &files {
        let name = file
            .file_name()
            .expect("a file has a name")
            .to_string_lossy()
            .into_owned();
        let document = Sbml::read_str(&read(file))
            .unwrap_or_else(|error| panic!("{name}: does not read: {error}"));
        let first = sbml::to_logical(&document)
            .unwrap_or_else(|error| panic!("{name}: to_logical failed: {error}"))
            .into_value();
        let exported = sbml::from_logical(&first, &ConversionOptions::default())
            .unwrap_or_else(|error| panic!("{name}: from_logical failed: {error}"))
            .into_value();
        let issues = exported
            .validate()
            .unwrap_or_else(|error| panic!("{name}: validate failed: {error}"));
        let errors: Vec<String> = issues
            .iter()
            .filter(|issue| matches!(issue.severity(), SbmlIssueSeverity::Error))
            .map(|issue| format!("{}: {}", issue.rule(), issue.message()))
            .collect();
        if !errors.is_empty() {
            failures.push(format!(
                "{name}: the exported document has {} validation errors, first: {}",
                errors.len(),
                errors[0]
            ));
            continue;
        }
        let re_read = Sbml::read_str(&exported.to_xml_string().expect("serialize"))
            .unwrap_or_else(|error| panic!("{name}: the export does not read: {error}"));
        let second = sbml::to_logical(&re_read)
            .unwrap_or_else(|error| panic!("{name}: to_logical failed: {error}"))
            .into_value();

        // The re-read model must equal the disjointed first one, variable by variable and in
        // order: the export rewrites nothing else, and the disjoint rewrite is the only change
        // the round trip is allowed to make.
        let expected = first.disjoint_update_functions();
        if expected.variables().len() != second.variables().len() {
            failures.push(format!(
                "{name}: the re-read model has {} variables, the first model {}",
                second.variables().len(),
                expected.variables().len()
            ));
            continue;
        }
        for (before, after) in expected.variables().iter().zip(second.variables()) {
            if before != after {
                failures.push(format!(
                    "{name}: `{}` differs after the round trip\n  first:  {before:?}\n  second: {after:?}",
                    before.identifier()
                ));
                break;
            }
        }
    }
    if !failures.is_empty() {
        panic!(
            "{} of {} models failed:\n{}",
            failures.len(),
            files.len(),
            failures.join("\n")
        );
    }
    eprintln!(
        "all {} multi-valued models survive the SBML round trip",
        files.len()
    );
}
