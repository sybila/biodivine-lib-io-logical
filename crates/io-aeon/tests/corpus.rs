//! The corpus test: every `model.aeon` of the corpus parses with zero errors and zero warnings
//! and satisfies the round-trip guarantee `parse(m.to_string()) == m`.
//!
//! The corpus directory is read from the environment variable `BIODIVINE_CORPUS`; when it is
//! unset the test reports itself as skipped. A skipped run is not a passed run: run it with
//! `BIODIVINE_CORPUS=/sandbox/reference/corpus cargo test`.

use std::path::Path;

use biodivine_lib_io_aeon::AeonModel;

#[test]
fn corpus_aeon_files_parse_and_round_trip() {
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
        let path = dir.join("model.aeon");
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
        match AeonModel::parse(&text) {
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
                match AeonModel::parse(&printed) {
                    Err(error) => {
                        failures.push(format!("{id}: re-parse failed: {}", error.first()))
                    }
                    Ok(again) if again.value() == &model => checked += 1,
                    Ok(again) => {
                        // Find the first differing element, to make the failure diagnosable.
                        let again = again.value();
                        let difference = model
                            .regulations()
                            .zip(again.regulations())
                            .find(|(a, b)| a != b)
                            .map(|(a, b)| format!("regulation: {a} vs {b}"))
                            .or_else(|| {
                                model
                                    .update_functions()
                                    .zip(again.update_functions())
                                    .find(|(a, b)| a != b)
                                    .map(|(a, b)| format!("update function: {a} vs {b}"))
                            })
                            .or_else(|| {
                                model
                                    .comments()
                                    .zip(again.comments())
                                    .find(|(a, b)| a != b)
                                    .map(|(a, b)| format!("comment: {a:?} vs {b:?}"))
                            })
                            .or_else(|| {
                                model
                                    .annotations()
                                    .zip(again.annotations())
                                    .find(|(a, b)| a != b)
                                    .map(|(a, b)| format!("annotation: {a} vs {b}"))
                            })
                            .unwrap_or_else(|| "the element counts differ".to_owned());
                        failures.push(format!("{id}: round trip differs: {difference}"));
                    }
                }
            }
        }
    }

    assert!(
        checked > 0,
        "no model.aeon found under {corpus}; the corpus test would silently pass"
    );
    if !failures.is_empty() {
        panic!(
            "{} of {} corpus models failed:\n{}",
            failures.len(),
            failures.len() + checked,
            failures.join("\n")
        );
    }
    println!("corpus test: {checked} models parsed and round-tripped");
}
