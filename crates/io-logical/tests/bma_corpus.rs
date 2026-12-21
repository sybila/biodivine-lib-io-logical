//! The corpus test of the BMA converter: every `model.bma.json` of the corpus converts to a
//! common model whose update functions equal the ones of its `model.aeon` version.
//!
//! # The comparison
//!
//! The corpus holds Boolean models only, so the comparison is the BDD one of the test utility:
//! the two models must hold the same variables by name and the same maximum levels, and every
//! "selected level >= k" BDD of every variable must agree. The comparison holds for models of
//! any size, which the corpus needs: its models have up to a few hundred variables, and the
//! state space of a single variable can reach eighty regulators. The BMA side of each pair is
//! the reading of `model.bma.json` — the function table of the model, evaluated within the
//! limits of the converter — and the `.aeon` side is the reading of `model.aeon`.
//!
//! The corpus models encode their inputs with the identity formula (`x` updates to `x`), the
//! encoding the BMA tools use, while the `.aeon` files leave the inputs without a function; the
//! comparison encodes an input as the identity function, so the two sides agree.
//!
//! # Run it in release mode
//!
//! The corpus holds models of several megabytes — model 248 holds a formula of 1.6 megabytes
//! nesting ten thousand groups — and the comparison walks deep condition trees: in a debug build
//! the run takes tens of minutes, in release a few. Run it with
//!
//! ```text
//! BIODIVINE_CORPUS=/path/to/corpus BMA_REQUIRE=1 cargo test \
//!     -p biodivine-lib-io-logical --features bma,aeon --release \
//!     --test bma_corpus -- --nocapture
//! ```
//!
//! The test needs the corpus at `<BIODIVINE_CORPUS>/` and self-skips with a printed message
//! when `BIODIVINE_CORPUS` is unset; `BMA_REQUIRE=1` turns that skip into a failure, so a
//! self-skipped acceptance test is not a passed test.

#![cfg(all(feature = "bma", feature = "aeon"))]

mod common;

use std::path::{Path, PathBuf};

use biodivine_lib_io_aeon::AeonModel;
use biodivine_lib_io_bma::BmaModel;
use biodivine_lib_io_logical::{LogicalModel, aeon, bma};
use common::functions_equal;

/// The corpus root, or a message that says how to set it. With `BMA_REQUIRE` set, the skip is a
/// failure: a self-skipped acceptance test is not a passed test.
fn corpus_root() -> Option<PathBuf> {
    match std::env::var("BIODIVINE_CORPUS") {
        Ok(value) => Some(PathBuf::from(value)),
        Err(_) => {
            let message = "BIODIVINE_CORPUS is not set; skipping the BMA converter corpus test";
            if std::env::var("BMA_REQUIRE").is_ok() {
                panic!("{message}, and BMA_REQUIRE is set");
            }
            eprintln!("{message}");
            None
        }
    }
}

/// One model of the corpus: the outcome of the comparison.
#[derive(Debug)]
struct ModelResult {
    id: String,
    /// Every update function agrees, as BDDs.
    equal: bool,
    /// The first problem, if any.
    problem: Option<String>,
}

fn model_dirs(corpus: &Path) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(corpus)
        .expect("read the corpus root")
        .map(|entry| entry.expect("a corpus entry").path())
        .filter(|path| {
            path.is_dir()
                && path.join("model.aeon").is_file()
                && path.join("model.bma.json").is_file()
        })
        .collect();
    dirs.sort();
    dirs
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

/// The comparison of one model: `Ok` outcome, with the first problem when the functions differ.
fn compare(dir: &Path) -> ModelResult {
    let id = dir
        .file_name()
        .expect("a corpus directory has a name")
        .to_string_lossy()
        .into_owned();

    let outcome = (|| {
        let bma_text = read(&dir.join("model.bma.json"));
        let bma_model = BmaModel::from_json_string(&bma_text)
            .map_err(|error| format!("the BMA JSON does not read: {error}"))?;
        let bma_logical = bma::to_logical(&bma_model)
            .map_err(|error| format!("the BMA model does not convert: {error}"))?;
        let aeon_text = read(&dir.join("model.aeon"));
        let aeon_model = AeonModel::parse(&aeon_text)
            .map_err(|error| format!("the .aeon model does not parse: {error}"))?
            .into_value();
        let aeon_logical = aeon::to_logical(&aeon_model)
            .map_err(|error| format!("the .aeon model does not convert: {error}"))?;
        compare_functions(&bma_logical.into_value(), &aeon_logical.into_value())
    })();

    match outcome {
        Ok(()) => ModelResult {
            id,
            equal: true,
            problem: None,
        },
        Err(problem) => ModelResult {
            id,
            equal: false,
            problem: Some(problem),
        },
    }
}

/// The two models must hold the same variables and the same functions, as BDDs.
fn compare_functions(bma: &LogicalModel, aeon: &LogicalModel) -> Result<(), String> {
    match functions_equal(bma, aeon) {
        Ok(None) => Ok(()),
        Ok(Some(variable)) => Err(format!(
            "the update function of `{variable}` differs from its .aeon version"
        )),
        Err(error) => Err(format!("the models cannot be compared: {error}")),
    }
}

fn run(corpus: PathBuf) -> Vec<ModelResult> {
    model_dirs(&corpus)
        .into_iter()
        .map(|dir| compare(&dir))
        .collect()
}

#[test]
fn every_corpus_bma_model_equals_its_aeon_version() {
    let Some(corpus) = corpus_root() else { return };

    // The JSON reader builds and drops the formula trees, and the comparison walks deep
    // condition trees, so the run happens on a thread with a large stack.
    let results = std::thread::Builder::new()
        .stack_size(1 << 30)
        .spawn(move || run(corpus))
        .expect("spawn the comparison thread")
        .join()
        .expect("the comparison thread did not panic");

    assert!(
        results.len() >= 285,
        "the corpus holds {} models with both a BMA and an .aeon file, fewer than the 285 of \
         the run",
        results.len()
    );
    let total = results.len();

    let failed: Vec<&ModelResult> = results.iter().filter(|result| !result.equal).collect();
    assert!(
        failed.is_empty(),
        "the BMA reading differs from the .aeon version for: {:?}",
        failed
            .iter()
            .map(|result| (result.id.as_str(), result.problem.as_deref()))
            .collect::<Vec<_>>()
    );

    eprintln!(
        "corpus models: {total}\n\
         BMA -> LogicalModel equals the .aeon version (BDDs): {}/{}",
        total - failed.len(),
        total,
    );
}
