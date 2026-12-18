//! The acceptance test of the MaBoSS converter over the reference repository: every `.bnd`
//! file of the MaBoSS reference tree either converts to a common model or gives the specific
//! error this test pins for it — every file accounted for, nothing dropped silently.
//!
//! ```text
//! BIODIVINE_MABOSS=/path/to/MaBoSS MABOSS_REQUIRE=1 cargo test \
//!     -p biodivine-lib-io-logical --features maboss --release \
//!     --test maboss_reference -- --nocapture
//! ```
//!
//! The reference repository (MaBoSS 2.0, BSD-3-Clause, commit 375ffadb) lives outside this
//! workspace; the test reads it from `BIODIVINE_MABOSS` and skips with a printed message when
//! the variable is unset. A self-skipped acceptance test is not a passed test, so the run gate
//! sets `MABOSS_REQUIRE=1`: there the skip is a failure, and so is a tree that holds fewer
//! `.bnd` files than the reference has.
//!
//! The outcomes, pinned per file (the same accounting as the derivation test of the format
//! crate, one step further):
//!
//! - **24 convert**: the network reads with the configuration the tree holds beside it, and
//!     every node becomes a variable — the counts are asserted per file;
//! - **3 give `rate-call-not-expressible`**: the three copies of `cellcycle.bnd` whose `Rb`
//!     reads `log(1.0, 2)` in its `rate_up` — the reference interprets `log`, and the common
//!     model holds only uninterpreted calls;
//! - **11 give the error the derivation names**: ten parameters the configurations beside them
//!     do not assign (the `cell_fate` and `sizek` test configurations are templates that assign
//!     no parameter at all; `Four_cycle` ×2, `ex1`, `full_example`, `rateTr` and
//!     `example2_matlab` have no configuration), and one user function (`user_func/cellcycle.bnd`
//!     calls `test`, which the user links into the simulation at run time);
//! - **5 are refused as the reference refuses them**: the five `*-error.bnd` fixtures, whose
//!     `logic;` item or unclosed parenthesis the reference's own test suite asserts MaBoSS
//!     throws on;
//! - **2 are not valid UTF-8**: the two Latin-1 copies of `p53_Mdm2.bnd`, listed with their
//!     reason (a `0xC9` byte inside a `//` comment); the reference implementation reads bytes
//!     and does not mind, and the text API of the converter requires UTF-8.
//!
//! The pairing of a network with its configuration is the convention of the reference
//! repository: `<stem>.cfg`, `<stem>_runcfg.cfg` or `runcfg.cfg` in the same directory, in that
//! order.

#![cfg(feature = "maboss")]

use std::path::{Path, PathBuf};

use biodivine_lib_io_logical::maboss;
use biodivine_lib_io_maboss::{BndModel, Element, MaBoSSModel};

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

/// Every file below `root` whose name ends with `extension`, sorted.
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

/// The configuration the tree holds beside the `.bnd` file, by the convention of the reference
/// repository: `<stem>.cfg`, `<stem>_runcfg.cfg` or `runcfg.cfg` in the same directory.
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

/// Builds the model the conversion reads: the network and the configuration beside it.
fn read_model(bnd_path: &Path, bnd: &str) -> MaBoSSModel {
    let name = bnd_path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("model.bnd")
        .to_owned();
    let parts: Vec<(String, String)> = match companion_config(bnd_path) {
        Some((config_name, config)) => vec![(name, bnd.to_owned()), (config_name, config)],
        None => vec![(name, bnd.to_owned())],
    };
    MaBoSSModel::read_parts(parts)
        .unwrap_or_else(|error| panic!("{}: the parts do not read: {error}", bnd_path.display()))
        .into_value()
}

#[test]
fn every_bnd_file_converts_or_gives_its_specific_error() {
    let Some(root) = reference_root() else { return };
    let files = files_with_extension(&root, ".bnd");
    // The reference tree holds 45 of them (MaBoSS 375ffadb); a tree with fewer is not the tree
    // this test was written against, and passing on it would be vacuous.
    assert!(
        files.len() >= 45,
        "the reference tree holds {} .bnd files, fewer than the 45 of MaBoSS 375ffadb",
        files.len()
    );

    let mut converted = 0usize;
    let mut not_utf8 = 0usize;
    let mut refused = 0usize;
    let mut interpreted_calls: Vec<(String, String)> = Vec::new();
    let mut problems: Vec<(String, Vec<String>, String)> = Vec::new();

    for path in &files {
        let relative = path
            .strip_prefix(&root)
            .unwrap_or(path)
            .display()
            .to_string();
        let bytes =
            std::fs::read(path).unwrap_or_else(|error| panic!("cannot read {relative}: {error}"));
        let Ok(text) = String::from_utf8(bytes) else {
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
            // suite asserts it; the parser here refuses them too.
            let error = BndModel::parse(&text).expect_err("the error fixture must be refused");
            assert!(
                !error.diagnostics().is_empty(),
                "{relative}: the refusal carries no diagnostic"
            );
            refused += 1;
            println!("{relative}: refused as the reference refuses it");
            continue;
        }

        let model = read_model(path, &text);
        match maboss::to_logical(&model) {
            Ok(conversion) => {
                // Every node of the network became a variable.
                let nodes = model
                    .network()
                    .elements()
                    .iter()
                    .filter(|element| matches!(element, Element::Node(_) | Element::Shorthand(_)))
                    .count();
                assert_eq!(
                    conversion.value().variables().len(),
                    nodes,
                    "{relative}: the conversion holds a variable per node"
                );
                converted += 1;
                println!("{relative}: converted {nodes} variables");
            }
            Err(error) => {
                let codes: Vec<String> = error
                    .entries()
                    .iter()
                    .map(|entry| entry.code().to_owned())
                    .collect();
                let message = error.entries()[0].message().to_owned();
                if codes.iter().all(|code| code == "rate-call-not-expressible") {
                    println!("{relative}: INTERPRETED CALL: {message}");
                    interpreted_calls.push((relative, message));
                } else {
                    println!("{relative}: NOT CONVERTED: {message}");
                    problems.push((relative, codes, message));
                }
            }
        }
    }

    println!(
        ".bnd files: {} converted, {} with an interpreted call, {} not converted (named problems), \
         {} refused as the reference refuses them, {} not valid UTF-8 (of {} found)",
        converted,
        interpreted_calls.len(),
        problems.len(),
        refused,
        not_utf8,
        files.len()
    );

    // The pinned accounting: every one of the 45 files, in one of the five classes.
    assert_eq!(
        converted, 24,
        "the converted files are exactly the pinned list"
    );
    assert_eq!(
        interpreted_calls.len(),
        3,
        "the interpreted calls are the three cellcycle copies"
    );
    assert_eq!(
        problems.len(),
        11,
        "the problems are exactly the pinned list"
    );
    assert_eq!(refused, 5, "the five error fixtures of the reference");
    assert_eq!(not_utf8, 2, "the two Latin-1 copies of p53_Mdm2.bnd");
    assert_eq!(
        converted + interpreted_calls.len() + problems.len() + refused + not_utf8,
        files.len(),
        "every file is accounted for"
    );

    // The three copies of cellcycle.bnd whose `Rb` reads `log(1.0, 2)` in its `rate_up`.
    let expected_calls: Vec<&str> = vec![
        "engine/tests/cmaboss/models/cellcycle/cellcycle.bnd",
        "engine/tests/maboss/cellcycle/cellcycle.bnd",
        "engine/tests/maboss/prngs/cellcycle.bnd",
    ];
    for (relative, message) in &interpreted_calls {
        assert!(
            expected_calls.contains(&relative.as_str()),
            "unexpected interpreted call: {relative}"
        );
        assert!(
            message.contains("Rb") && message.contains("log") && message.contains("rate_up"),
            "{relative}: the error names the node, the function and the rate: {message}"
        );
    }
    let converted_calls: Vec<&str> = interpreted_calls
        .iter()
        .map(|(relative, _)| relative.as_str())
        .collect();
    assert_eq!(converted_calls, expected_calls, "the three pinned copies");

    // The eleven named problems: the parameters the configurations do not assign and the user
    // function. Every error names its offender.
    let expected_problems: Vec<(&str, &str, &str)> = vec![
        (
            "engine/examples/Exact_matlab_test_ex2/example2_matlab.bnd",
            "missing-parameter",
            "RuB",
        ),
        (
            "engine/examples/Paper_examples/Four_cycle.bnd",
            "missing-parameter",
            "escape",
        ),
        (
            "engine/examples/ToyModel/Four_cycle.bnd",
            "missing-parameter",
            "escape",
        ),
        ("engine/examples/ex1.bnd", "missing-parameter", "var1"),
        (
            "engine/examples/full_example.bnd",
            "missing-parameter",
            "gene_B_rate_up_coef",
        ),
        (
            "engine/examples/rateTr/regulatorygraph_rateTr.bnd",
            "missing-parameter",
            "TrRate",
        ),
        (
            "engine/tests/cmaboss/models/sbml/cell_fate.bnd",
            "missing-parameter",
            "u_FASL",
        ),
        (
            "engine/tests/cmaboss/models/sizek/sizek.bnd",
            "missing-parameter",
            "u_GF",
        ),
        (
            "engine/tests/maboss/sbml/cell_fate.bnd",
            "missing-parameter",
            "u_FASL",
        ),
        (
            "engine/tests/maboss/sizek/sizek.bnd",
            "missing-parameter",
            "u_GF",
        ),
        (
            "engine/tests/maboss/user_func/cellcycle.bnd",
            "unknown-function",
            "test",
        ),
    ];
    for (relative, code, offender) in &expected_problems {
        let (_, codes, message) = problems
            .iter()
            .find(|(path, _, _)| path == relative)
            .unwrap_or_else(|| panic!("the pinned problem is missing: {relative}"));
        assert_eq!(
            codes.as_slice(),
            [code.to_owned()].as_slice(),
            "{relative}: the error is `{code}`"
        );
        assert!(
            message.contains(*offender),
            "{relative}: the error names `{offender}`: {message}"
        );
    }
    for (relative, _, _) in &problems {
        assert!(
            expected_problems
                .iter()
                .any(|(path, _, _)| path == relative),
            "unexpected problem: {relative}"
        );
    }
}
