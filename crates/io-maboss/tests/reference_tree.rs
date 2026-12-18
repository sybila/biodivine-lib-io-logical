//! The acceptance test of the crate: every `.bnd` and every `.cfg` file of the MaBoSS reference
//! repository parses and satisfies the round trip, or is one of the files this test lists with
//! its exact reason.
//!
//! ```text
//! BIODIVINE_MABOSS=/path/to/MaBoSS MABOSS_REQUIRE=1 cargo test \
//!     -p biodivine-lib-io-maboss --test reference_tree -- --nocapture
//! ```
//!
//! The reference repository (MaBoSS 2.0, BSD-3-Clause, commit 375ffadb) lives outside this
//! workspace; the test reads it from `BIODIVINE_MABOSS` and skips with a printed message when
//! the variable is unset. A self-skipped acceptance test is not a passed test, so the run
//! gate sets `MABOSS_REQUIRE=1`: there the skip is a failure, and so is a tree that holds fewer
//! `.bnd` or `.cfg` files than the reference has.
//!
//! The files that cannot satisfy the round trip, and why, are exactly three kinds, and the test
//! asserts each one — nothing is dropped silently:
//!
//! - the files that are not valid UTF-8: two copies of `p53_Mdm2.bnd` hold a Latin-1 byte
//!   (0xC9) inside a `//` comment; the reference implementation reads files as bytes and does
//!   not mind, and the text API of this crate requires UTF-8;
//! - the files named `*-error.bnd`: five files the reference repository keeps as error
//!   fixtures — its own test suite asserts that MaBoSS refuses them (`logic;` without a value,
//!   a parenthesis that is never closed); this test asserts that the parser here refuses them
//!   too;
//! - the configuration files of the population models: `ICD_phenomenological_TDC_ratio.cfg`
//!   (three copies) writes `pop_istate`, `custom_pop_output` and `#cell(…)`; the test asserts
//!   that the parser rejects them with the `population-model` diagnostic.

use std::path::{Path, PathBuf};

use biodivine_lib_io_maboss::{
    BndModel, DerivationError, DerivationOptions, ParameterValues, RunConfigModel, dialect,
};

/// The root of the reference tree, or a message that says how to set it. With `MABOSS_REQUIRE`
/// set, the skip is a failure: a self-skipped acceptance test is not a passed test.
fn reference_root() -> Option<PathBuf> {
    match std::env::var("BIODIVINE_MABOSS") {
        Ok(value) => Some(PathBuf::from(value)),
        Err(_) => {
            let message = "BIODIVINE_MABOSS is not set; skipping the MaBoSS reference tree test";
            if std::env::var("MABOSS_REQUIRE").is_ok() {
                panic!("{message}, and MABOSS_REQUIRE is set");
            }
            eprintln!("{message}");
            None
        }
    }
}

/// Every file below `root` whose name ends with `extension`, sorted, as paths relative to
/// `root`.
fn files_with_extension(root: &Path, extension: &str) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = Vec::new();
    let mut stack = vec![root.to_path_buf()];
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
                .is_some_and(|name| name.ends_with(extension))
            {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

/// One `.bnd` file of the tree: what the test does with it.
#[test]
fn every_bnd_file_parses_and_round_trips() {
    let Some(root) = reference_root() else { return };
    let files = files_with_extension(&root, ".bnd");
    // The reference tree holds 45 of them (MaBoSS 375ffadb); a tree with fewer is not the tree
    // this test was written against, and passing on it would be vacuous.
    assert!(
        files.len() >= 45,
        "the reference tree holds {} .bnd files, fewer than the 45 of MaBoSS 375ffadb",
        files.len()
    );

    let mut parsed = 0usize;
    let mut not_utf8 = 0usize;
    let mut refused = 0usize;
    for path in &files {
        let relative = path
            .strip_prefix(&root)
            .unwrap_or(path)
            .display()
            .to_string();
        let bytes =
            std::fs::read(path).unwrap_or_else(|error| panic!("cannot read {relative}: {error}"));
        let Ok(text) = String::from_utf8(bytes.clone()) else {
            // The two copies of p53_Mdm2.bnd hold a Latin-1 byte inside a comment; the test
            // documents them, it does not pretend to read them.
            not_utf8 += 1;
            println!("{relative}: not valid UTF-8 (documented exception)");
            continue;
        };
        if path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.ends_with("-error.bnd"))
        {
            // The error fixtures of the reference repository: MaBoSS refuses them and its test
            // suite asserts it; this parser refuses them too.
            let error = BndModel::parse(&text).expect_err("the error fixture must be refused");
            assert!(
                !error.diagnostics().is_empty(),
                "{relative}: the refusal carries no diagnostic"
            );
            refused += 1;
            println!(
                "{relative}: refused with {} diagnostic(s), as the reference refuses it",
                error.diagnostics().len()
            );
            continue;
        }
        let model = BndModel::parse(&text).unwrap_or_else(|error| panic!("{relative}: {error}"));
        assert!(
            model.warnings().is_empty(),
            "{relative}: the parse carries warnings"
        );
        round_trip_bnd(&model.into_value(), &relative);
        parsed += 1;
    }
    println!(
        ".bnd files: {} parsed and round-tripped, {} refused as the reference refuses them, \
         {} not valid UTF-8 (of {} found)",
        parsed,
        refused,
        not_utf8,
        files.len()
    );
    assert_eq!(
        parsed + refused + not_utf8,
        files.len(),
        "every .bnd file is accounted for"
    );
}

/// One `.cfg` file of the tree: what the test does with it.
#[test]
fn every_cfg_file_parses_and_round_trips() {
    let Some(root) = reference_root() else { return };
    let files = files_with_extension(&root, ".cfg");
    assert!(
        files.len() >= 76,
        "the reference tree holds {} .cfg files, fewer than the 76 of MaBoSS 375ffadb",
        files.len()
    );

    let mut parsed = 0usize;
    let mut population = 0usize;
    for path in &files {
        let relative = path
            .strip_prefix(&root)
            .unwrap_or(path)
            .display()
            .to_string();
        let bytes =
            std::fs::read(path).unwrap_or_else(|error| panic!("cannot read {relative}: {error}"));
        let text = String::from_utf8(bytes)
            .unwrap_or_else(|_| panic!("{relative}: the reference .cfg files are all UTF-8"));
        match RunConfigModel::parse(&text) {
            Ok(model) => {
                assert!(
                    model.warnings().is_empty(),
                    "{relative}: the parse carries warnings"
                );
                round_trip_cfg(&model.into_value(), &relative);
                parsed += 1;
            }
            Err(error) => {
                // The configuration files of the population models: the only refusal the
                // reference tree holds, and it is the population-model diagnostic.
                assert!(
                    error
                        .diagnostics()
                        .iter()
                        .all(|diagnostic| diagnostic.code() == "population-model"),
                    "{relative}: refused with a diagnostic that is not population-model: {error}"
                );
                population += 1;
                println!("{relative}: refused as a population model, as it is one");
            }
        }
    }
    println!(
        ".cfg files: {} parsed and round-tripped, {} refused as population models (of {} found)",
        parsed,
        population,
        files.len()
    );
    assert_eq!(
        parsed + population,
        files.len(),
        "every .cfg file is accounted for"
    );
}

/// `parse(print(parse(text)))` equals `parse(text)`: the round trip of the format.
fn round_trip_bnd(model: &BndModel, relative: &str) {
    let written = model.to_string();
    let again = BndModel::parse(&written)
        .unwrap_or_else(|error| panic!("{relative}: the writing does not parse back: {error}"));
    assert_eq!(
        *again.value(),
        *model,
        "{relative}: the round trip changes the model"
    );
    // And the second writing is stable: printing is a function of the model.
    assert_eq!(again.value().to_string(), written);
}

/// The round trip of a configuration file.
fn round_trip_cfg(model: &RunConfigModel, relative: &str) {
    let written = model.to_string();
    let again = RunConfigModel::parse(&written)
        .unwrap_or_else(|error| panic!("{relative}: the writing does not parse back: {error}"));
    assert_eq!(
        *again.value(),
        *model,
        "{relative}: the round trip changes the model"
    );
    assert_eq!(again.value().to_string(), written);
}

// ---------------------------------------------------------------------------
// The derivation of the rates (G6.2): every .bnd file whose parameter values the tree
// supplies derives, or is listed with its exact reason.
// ---------------------------------------------------------------------------

/// Derives the Boolean function of every node of every `.bnd` file of the tree, with the
/// parameter values of the run configuration the tree holds beside it.
///
/// The pairing is the convention of the reference repository: a configuration whose name is
/// the stem of the network — `<stem>.cfg`, `<stem>_runcfg.cfg` or `runcfg.cfg`, in that order —
/// in the same directory. A network without one, or with a configuration that does not assign
/// every parameter its rates read, is derived with the values the tree holds; the derivation
/// then names the parameter it lacks (the reference implementation throws `symbol … is not
/// defined` at run time).
///
/// The outcome of every file is asserted — 27 derived, 7 skipped, 11 named problems — so a
/// change in the derivation that moves a file from one class to another fails here.
#[test]
fn every_derivable_bnd_file_derives() {
    let Some(root) = reference_root() else { return };
    let files = files_with_extension(&root, ".bnd");
    assert!(
        files.len() >= 45,
        "the tree holds fewer .bnd files than MaBoSS 375ffadb"
    );

    let mut derived = 0usize;
    let mut skipped = 0usize;
    let mut problems: Vec<(String, DerivationError)> = Vec::new();
    for path in &files {
        let relative = path
            .strip_prefix(&root)
            .unwrap_or(path)
            .display()
            .to_string();
        let Ok(text) = std::fs::read_to_string(path) else {
            skipped += 1; // the two copies of p53_Mdm2.bnd: not valid UTF-8
            continue;
        };
        if relative.ends_with("-error.bnd") {
            skipped += 1; // the five error fixtures of the reference
            continue;
        }
        let model = BndModel::parse(&text)
            .unwrap_or_else(|error| panic!("{relative}: the file parses: {error}"))
            .into_value();
        let values = companion_values(&root, path);
        match model.derive_functions(&values, &DerivationOptions::new()) {
            Ok(derivation) => {
                // The derived functions hold the operators of the format; printing them is a
                // smoke test that the trees are well-formed.
                for node in derivation.nodes() {
                    let _ = dialect().print_expression(node.function());
                }
                derived += 1;
                println!(
                    "{relative}: derived {} function(s)",
                    derivation.nodes().len()
                );
            }
            Err(error) => {
                println!("{relative}: NOT DERIVED: {error}");
                problems.push((relative, error));
            }
        }
    }
    println!(
        ".bnd files: {} derived, {} skipped (not valid UTF-8 or error fixtures), {} not derived (of {} found)",
        derived,
        skipped,
        problems.len(),
        files.len()
    );
    assert_eq!(derived, 27, "the derived files are exactly the pinned list");
    assert_eq!(
        skipped, 7,
        "the skipped files are the two Latin-1 copies and the five errors"
    );
    assert_eq!(
        problems.len(),
        11,
        "the problems are exactly the pinned list"
    );

    // Every problem is one the reference itself would meet: a parameter its configurations do
    // not assign (the reference throws `symbol … is not defined` at run time), or a call of a
    // function the user links into the simulation — neither is one of the two built-ins
    // (`engine/src/BuiltinFunctions.cc` builds only `log` and `exp`).
    let expected: Vec<(&str, DerivationError)> = vec![
        (
            "engine/examples/Exact_matlab_test_ex2/example2_matlab.bnd",
            DerivationError::MissingParameter {
                node: "B".to_owned(),
                attribute: "rate_up".to_owned(),
                parameter: "RuB".to_owned(),
            },
        ),
        (
            "engine/examples/Paper_examples/Four_cycle.bnd",
            DerivationError::MissingParameter {
                node: "T".to_owned(),
                attribute: "rate_down".to_owned(),
                parameter: "escape".to_owned(),
            },
        ),
        (
            "engine/examples/ToyModel/Four_cycle.bnd",
            DerivationError::MissingParameter {
                node: "T".to_owned(),
                attribute: "rate_down".to_owned(),
                parameter: "escape".to_owned(),
            },
        ),
        (
            "engine/examples/ex1.bnd",
            DerivationError::MissingParameter {
                node: "node_test2".to_owned(),
                attribute: "rate_down".to_owned(),
                parameter: "var1".to_owned(),
            },
        ),
        (
            "engine/examples/full_example.bnd",
            DerivationError::MissingParameter {
                node: "gene_B".to_owned(),
                attribute: "rate_up".to_owned(),
                parameter: "gene_B_rate_up_coef".to_owned(),
            },
        ),
        (
            "engine/examples/rateTr/regulatorygraph_rateTr.bnd",
            DerivationError::MissingParameter {
                node: "mMDM2".to_owned(),
                attribute: "rate_up".to_owned(),
                parameter: "TrRate".to_owned(),
            },
        ),
        (
            "engine/tests/cmaboss/models/sbml/cell_fate.bnd",
            DerivationError::MissingParameter {
                node: "FASL".to_owned(),
                attribute: "rate_up".to_owned(),
                parameter: "u_FASL".to_owned(),
            },
        ),
        (
            "engine/tests/cmaboss/models/sizek/sizek.bnd",
            DerivationError::MissingParameter {
                node: "GF".to_owned(),
                attribute: "rate_up".to_owned(),
                parameter: "u_GF".to_owned(),
            },
        ),
        (
            "engine/tests/maboss/sbml/cell_fate.bnd",
            DerivationError::MissingParameter {
                node: "FASL".to_owned(),
                attribute: "rate_up".to_owned(),
                parameter: "u_FASL".to_owned(),
            },
        ),
        (
            "engine/tests/maboss/sizek/sizek.bnd",
            DerivationError::MissingParameter {
                node: "GF".to_owned(),
                attribute: "rate_up".to_owned(),
                parameter: "u_GF".to_owned(),
            },
        ),
        (
            "engine/tests/maboss/user_func/cellcycle.bnd",
            DerivationError::UnknownFunction {
                node: "Rb".to_owned(),
                attribute: "rate_up".to_owned(),
                function: "test".to_owned(),
            },
        ),
    ];
    let expected: std::collections::HashMap<&str, DerivationError> = expected.into_iter().collect();
    assert_eq!(
        problems.len(),
        expected.len(),
        "the problems are exactly the pinned list"
    );
    for (path, error) in &problems {
        let want = expected
            .get(path.as_str())
            .unwrap_or_else(|| panic!("unexpected problem: {path}: {error}"));
        assert_eq!(error, want, "the problem of {path}");
    }
}

/// The parameter values of the configuration the tree holds beside the `.bnd` file, by the
/// convention of the reference repository; no values when there is none the derivation can
/// read.
fn companion_values(root: &std::path::Path, bnd: &std::path::Path) -> ParameterValues {
    let stem = bnd.file_stem().and_then(|name| name.to_str()).unwrap_or("");
    let dir = bnd.parent().unwrap_or(root);
    for name in [
        format!("{stem}.cfg"),
        format!("{stem}_runcfg.cfg"),
        "runcfg.cfg".to_owned(),
    ] {
        let candidate = dir.join(name);
        if let Ok(text) = std::fs::read_to_string(&candidate)
            && let Ok(config) = RunConfigModel::parse(&text)
            && let Ok(values) = ParameterValues::from_config(config.value())
        {
            return values;
        }
    }
    ParameterValues::new()
}
