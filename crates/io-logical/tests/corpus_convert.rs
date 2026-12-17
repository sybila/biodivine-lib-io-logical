//! The corpus round trips: every `.aeon` model converts to `.bnet` and to BooleanNet and back
//! with every update function preserved (compared as BDDs), and the formats the corpus ships —
//! `.bnet` and BooleanNet — equal their `.aeon` versions.
//!
//! The comparison walks conditions recursively (the test helper), and a corpus line can be a
//! chain of a hundred thousand operators, so the whole run happens on a thread with a large
//! stack. The converters themselves are iterative and need no such thread.
//!
//! # Run it in release mode
//!
//! A few corpus models are Booleanised models of several megabytes, and comparing their update
//! functions as BDDs is heavy: in a debug build the run takes tens of minutes, in release about
//! two. Run it with
//!
//! ```text
//! BIODIVINE_CORPUS=/path/to/corpus cargo test -p biodivine-lib-io-logical --release \
//!     --test corpus_convert -- --nocapture
//! ```
//!
//! This test needs all three Boolean format converters, so it compiles to nothing when any of
//! their features is off, and it self-skips when BIODIVINE_CORPUS is unset.

#![cfg(all(feature = "aeon", feature = "bnet", feature = "booleannet"))]

mod common;

use std::path::{Path, PathBuf};

use biodivine_lib_io_aeon::AeonModel;
use biodivine_lib_io_bnet::BnetModel;
use biodivine_lib_io_booleannet::BooleannetModel;
use biodivine_lib_io_logical::{ConversionOptions, ModelFormat, aeon, bnet, booleannet};
use common::functions_equal;

/// What the run found, one entry per model.
#[derive(Debug)]
struct ModelResult {
    id: String,
    /// The `.bnet` round trip preserved every function.
    bnet_round_trip: bool,
    /// The BooleanNet round trip preserved every function.
    booleannet_round_trip: bool,
    /// The shipped `.bnet` equals the `.aeon` model.
    bnet_original: bool,
    /// The shipped BooleanNet equals the `.aeon` model.
    booleannet_original: bool,
    /// A description of the first problem, if any.
    problem: Option<String>,
}

fn model_dirs(corpus: &Path) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(corpus)
        .expect("read the corpus root")
        .map(|entry| entry.expect("a corpus entry").path())
        .filter(|path| path.is_dir() && path.join("model.aeon").is_file())
        .collect();
    dirs.sort();
    dirs
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn run(corpus: PathBuf) -> Vec<ModelResult> {
    let options = ConversionOptions::default();
    let mut results = Vec::new();
    for dir in model_dirs(&corpus) {
        let id = dir
            .file_name()
            .expect("a directory has a name")
            .to_string_lossy()
            .into_owned();
        let started = std::time::Instant::now();
        let mut problem = None;
        let record = |problem: &mut Option<String>, text: String| {
            if problem.is_none() {
                *problem = Some(text);
            }
        };

        // The .aeon model is the reference.
        let aeon_model = AeonModel::parse(&read(&dir.join("model.aeon")))
            .unwrap_or_else(|error| panic!("{id}: model.aeon does not parse: {error}"))
            .into_value();
        let reference = aeon::to_logical(&aeon_model)
            .unwrap_or_else(|error| panic!("{id}: .aeon to_logical failed: {error}"))
            .into_value();

        // .aeon → .bnet → logical, and on to a fresh .aeon.
        let bnet_model = bnet::from_logical(&reference, &options)
            .unwrap_or_else(|error| panic!("{id}: .bnet from_logical failed: {error}"))
            .into_value();
        let bnet_round = bnet::to_logical(&bnet_model)
            .unwrap_or_else(|error| panic!("{id}: .bnet to_logical failed: {error}"))
            .into_value();
        let bnet_round_trip = match functions_equal(&reference, &bnet_round) {
            Ok(None) => true,
            Ok(Some(variable)) => {
                record(
                    &mut problem,
                    format!(".bnet round trip differs at `{variable}`"),
                );
                false
            }
            Err(error) => {
                record(
                    &mut problem,
                    format!(".bnet round trip is incomparable: {error}"),
                );
                false
            }
        };
        let aeon_back = aeon::from_logical(&bnet_round, &options)
            .unwrap_or_else(|error| panic!("{id}: .aeon from_logical (from .bnet) failed: {error}"))
            .into_value();
        let aeon_back_round = aeon::to_logical(&aeon_back)
            .unwrap_or_else(|error| panic!("{id}: .aeon to_logical (from .bnet) failed: {error}"))
            .into_value();
        if functions_equal(&reference, &aeon_back_round)
            .is_ok_and(|difference| difference.is_some())
        {
            record(
                &mut problem,
                format!(
                    ".aeon round trip through .bnet differs at `{}`",
                    functions_equal(&reference, &aeon_back_round)
                        .ok()
                        .flatten()
                        .expect("just checked")
                ),
            );
        }

        // .aeon → BooleanNet → logical, and on to a fresh .aeon.
        let boolnet_model = booleannet::from_logical(&reference, &options)
            .unwrap_or_else(|error| panic!("{id}: BooleanNet from_logical failed: {error}"))
            .into_value();
        let boolnet_round = booleannet::to_logical(&boolnet_model)
            .unwrap_or_else(|error| panic!("{id}: BooleanNet to_logical failed: {error}"))
            .into_value();
        let booleannet_round_trip = match functions_equal(&reference, &boolnet_round) {
            Ok(None) => true,
            Ok(Some(variable)) => {
                record(
                    &mut problem,
                    format!("BooleanNet round trip differs at `{variable}`"),
                );
                false
            }
            Err(error) => {
                record(
                    &mut problem,
                    format!("BooleanNet round trip is incomparable: {error}"),
                );
                false
            }
        };
        let boolnet_aeon_back = aeon::from_logical(&boolnet_round, &options)
            .unwrap_or_else(|error| {
                panic!("{id}: .aeon from_logical (from BooleanNet) failed: {error}")
            })
            .into_value();
        let boolnet_aeon_round = aeon::to_logical(&boolnet_aeon_back)
            .unwrap_or_else(|error| {
                panic!("{id}: .aeon to_logical (from BooleanNet) failed: {error}")
            })
            .into_value();
        if functions_equal(&reference, &boolnet_aeon_round)
            .is_ok_and(|difference| difference.is_some())
        {
            record(
                &mut problem,
                format!(
                    ".aeon round trip through BooleanNet differs at `{}`",
                    functions_equal(&reference, &boolnet_aeon_round)
                        .ok()
                        .flatten()
                        .expect("just checked")
                ),
            );
        }

        // The shipped .bnet and BooleanNet against the .aeon reference.
        let bnet_original = BnetModel::parse(&read(&dir.join("model.bnet")))
            .unwrap_or_else(|error| panic!("{id}: model.bnet does not parse: {error}"))
            .into_value();
        let bnet_original_logical = bnet::to_logical(&bnet_original)
            .unwrap_or_else(|error| panic!("{id}: shipped .bnet to_logical failed: {error}"))
            .into_value();
        let bnet_original = functions_equal(&reference, &bnet_original_logical).is_ok_and(|same| {
            // `Some(variable)` means a difference; only `None` (equal) counts.
            same.is_none()
        });

        let boolnet_original = BooleannetModel::parse(&read(&dir.join("model.booleannet.txt")))
            .unwrap_or_else(|error| panic!("{id}: model.booleannet.txt does not parse: {error}"))
            .into_value();
        let boolnet_original_logical = booleannet::to_logical(&boolnet_original)
            .unwrap_or_else(|error| panic!("{id}: shipped BooleanNet to_logical failed: {error}"))
            .into_value();
        let boolnet_original =
            functions_equal(&reference, &boolnet_original_logical).is_ok_and(|same| same.is_none());

        eprintln!("  {id}: done in {:?}", started.elapsed());
        results.push(ModelResult {
            id,
            bnet_round_trip,
            booleannet_round_trip,
            bnet_original,
            booleannet_original: boolnet_original,
            problem,
        });
    }
    results
}

#[test]
fn corpus_round_trips_preserve_every_update_function() {
    let corpus = match std::env::var("BIODIVINE_CORPUS") {
        Ok(value) => PathBuf::from(value),
        Err(_) => {
            eprintln!("BIODIVINE_CORPUS is not set; skipping the corpus round-trip test");
            return;
        }
    };

    // The condition walk of the comparison is recursive, and a corpus line can nest a hundred
    // thousand operators, so the run happens on a thread with a large stack.
    let results = std::thread::Builder::new()
        .stack_size(1 << 30)
        .spawn(move || run(corpus))
        .expect("spawn the comparison thread")
        .join()
        .expect("the comparison thread did not panic");

    assert!(!results.is_empty(), "the corpus holds no models");
    let total = results.len();

    let bnet_round_trip: Vec<_> = results
        .iter()
        .filter(|r| r.bnet_round_trip)
        .map(|r| r.id.as_str())
        .collect();
    let booleannet_round_trip: Vec<_> = results
        .iter()
        .filter(|r| r.booleannet_round_trip)
        .map(|r| r.id.as_str())
        .collect();
    let bnet_original: Vec<_> = results
        .iter()
        .filter(|r| r.bnet_original)
        .map(|r| r.id.as_str())
        .collect();
    let boolnet_original: Vec<_> = results
        .iter()
        .filter(|r| r.booleannet_original)
        .map(|r| r.id.as_str())
        .collect();

    eprintln!(
        "corpus models: {total}\n\
         .aeon -> .bnet -> .aeon preserves every function: {}/{}\n\
         .aeon -> BooleanNet -> .aeon preserves every function: {}/{}\n\
         shipped .bnet equals .aeon: {}/{}\n\
         shipped BooleanNet equals .aeon: {}/{}",
        bnet_round_trip.len(),
        total,
        booleannet_round_trip.len(),
        total,
        bnet_original.len(),
        total,
        boolnet_original.len(),
        total,
    );
    for result in &results {
        if let Some(problem) = &result.problem {
            eprintln!("  {}: {problem}", result.id);
        }
    }

    // The round trips preserve every update function on every model: the converters write an
    // input that nothing references as an identity, so no variable is lost on the way.
    assert_eq!(
        bnet_round_trip.len(),
        total,
        "every .aeon model must survive the .bnet round trip"
    );
    assert_eq!(
        booleannet_round_trip.len(),
        total,
        "every .aeon model must survive the BooleanNet round trip"
    );

    // The shipped BooleanNet equals the .aeon model everywhere: it writes an input as `x* = x`,
    // so no variable is lost.
    assert_eq!(
        boolnet_original.len(),
        total,
        "the shipped BooleanNet must equal .aeon on every model"
    );

    // The shipped .bnet equals the .aeon model on all but the two models whose .bnet lost an
    // input that nothing references (the defect this work resolves on export): 039 and 094.
    let bnet_short: Vec<_> = results
        .iter()
        .filter(|r| !r.bnet_original)
        .map(|r| r.id.as_str())
        .collect();
    assert!(
        bnet_original.len() + bnet_short.len() == total,
        "the .bnet comparison must account for every model"
    );
    assert!(
        bnet_original.len() >= 283,
        "the shipped .bnet must equal .aeon on at least 283 models, got {}",
        bnet_original.len()
    );
    assert!(
        bnet_short.iter().all(|id| matches!(*id, "039" | "094")),
        "the only .bnet models that may differ from .aeon are the two known ones, got {bnet_short:?}"
    );
}

/// The corpus files are recognised from their content alone, whatever the extension says: every
/// `model.aeon`, `model.bnet` and `model.booleannet.txt` is detected correctly when the path has
/// a wrong extension or none at all (defect D21: the format must not be picked from the extension
/// alone).
#[test]
fn corpus_detection_from_content() {
    let corpus = match std::env::var("BIODIVINE_CORPUS") {
        Ok(value) => PathBuf::from(value),
        Err(_) => {
            eprintln!("BIODIVINE_CORPUS is not set; skipping the corpus detection test");
            return;
        }
    };
    let dirs = model_dirs(&corpus);
    assert!(!dirs.is_empty(), "the corpus holds no models");

    // A path whose extension names no format, and no path at all.
    let wrong = Path::new("model.mystery");
    let mut checked = 0;
    for dir in &dirs {
        for (file, expected) in [
            ("model.aeon", ModelFormat::Aeon),
            ("model.bnet", ModelFormat::Bnet),
            ("model.booleannet.txt", ModelFormat::Booleannet),
        ] {
            let path = dir.join(file);
            if !path.is_file() {
                continue;
            }
            let text = read(&path);
            assert_eq!(
                ModelFormat::detect(Some(wrong), &text),
                Some(expected),
                "{}: content detection with a wrong extension",
                path.display()
            );
            assert_eq!(
                ModelFormat::detect(None, &text),
                Some(expected),
                "{}: content detection with no extension",
                path.display()
            );
            checked += 1;
        }
    }
    eprintln!("corpus detection: {checked} files recognised from content alone");
    assert!(
        checked >= 3,
        "expected at least the three formats, checked {checked}"
    );
}
