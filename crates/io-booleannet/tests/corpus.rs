//! The corpus test: every `model.booleannet.txt` of the corpus parses with zero errors and zero
//! warnings and satisfies the round-trip guarantee `parse(m.to_string()) == m`.
//!
//! The corpus directory is read from the environment variable `BIODIVINE_CORPUS`; when it is
//! unset the test reports itself as skipped. A skipped run is not a passed run: run it with
//! `BIODIVINE_CORPUS=/sandbox/reference/corpus cargo test`.

use std::path::Path;

use biodivine_lib_io_booleannet::BooleannetModel;

#[test]
fn corpus_booleannet_files_parse_and_round_trip() {
    let Ok(corpus) = std::env::var("BIODIVINE_CORPUS") else {
        eprintln!(
            "skipping the corpus test: set BIODIVINE_CORPUS to the corpus directory \
             (e.g. /sandbox/reference/corpus)"
        );
        return;
    };
    let root = Path::new(&corpus);
    assert!(
        root.is_dir(),
        "BIODIVINE_CORPUS={corpus} is not a directory"
    );

    let mut checked = 0;
    let mut failures: Vec<String> = Vec::new();
    let mut entries: Vec<_> = std::fs::read_dir(root)
        .expect("the corpus directory is readable")
        .map(|entry| entry.expect("a directory entry").path())
        .collect();
    entries.sort(); // deterministic order, independently of the file system
    for dir in entries {
        let path = dir.join("model.booleannet.txt");
        if !path.is_file() {
            continue;
        }
        let id = dir
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.display().to_string());
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) => {
                failures.push(format!("{id}: cannot read: {error}"));
                continue;
            }
        };
        match BooleannetModel::parse(&text) {
            Err(error) => {
                failures.push(format!("{id}: parse error: {}", error.first()));
            }
            Ok(parsed) => {
                if !parsed.warnings().is_empty() {
                    failures.push(format!(
                        "{id}: unexpected warnings: {}",
                        parsed.warnings()[0].code()
                    ));
                    continue;
                }
                let model = parsed.into_value();
                let printed = model.to_string();
                match BooleannetModel::parse(&printed) {
                    Err(error) => {
                        failures.push(format!("{id}: re-parse failed: {}", error.first()))
                    }
                    Ok(again) if again.value() == &model => checked += 1,
                    Ok(again) => {
                        // Find the first differing rule, to make the failure diagnosable.
                        let difference = model
                            .rules()
                            .zip(again.value().rules())
                            .position(|(a, b)| a != b)
                            .map(|position| format!("first differing rule at position {position}"));
                        failures.push(format!(
                            "{id}: the round trip changed the model{}",
                            difference.map_or_else(
                                || " (not localised)".to_owned(),
                                |d| format!(": {d}")
                            )
                        ));
                    }
                }
            }
        }
    }
    assert!(
        checked + failures.len() > 0,
        "no model.booleannet.txt found under {corpus}"
    );
    assert!(
        failures.is_empty(),
        "{} of {} corpus files failed:\n{}",
        failures.len(),
        checked + failures.len(),
        failures.join("\n")
    );
    eprintln!("{checked} corpus files parse and round-trip");
}
