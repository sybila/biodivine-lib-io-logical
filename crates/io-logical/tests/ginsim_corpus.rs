//! The corpus tests of the GINsim converter: every GINsim model of the corpus converts and
//! round trips; the 49 models with GINsim's own SBML export agree with it as function tables
//! (or differ where the semantics document records a difference); and the Boolean encoding of
//! the models equals GINsim's own booleanisation under the unary-state constraint.
//!
//! # Run it in release mode
//!
//! ```text
//! BIODIVINE_CORPUS=/path/to/corpus GINSIM_REQUIRE=1 cargo test \
//!     -p biodivine-lib-io-logical --features ginsim,sbml --release \
//!     --test ginsim_corpus -- --nocapture
//! ```
//!
//! The tests need the corpus at `<BIODIVINE_CORPUS>/ginsim/` and self-skip with a printed
//! message when `BIODIVINE_CORPUS` is unset; `scripts/verify.sh` runs them with
//! `GINSIM_REQUIRE=1`, which turns that skip into a failure, so the gate proves execution.

#![cfg(all(feature = "ginsim", feature = "sbml"))]

mod common;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use biodivine_lib_io_ginsim::GinsimModel;
use biodivine_lib_io_logical::{
    ComparisonOperator, Condition, ConversionOptions, Level, LogicalModel, Term, UpdateFunction,
    VariableName, ginsim, sbml,
};
use biodivine_lib_sbml::Sbml;
use common::{functions_equal_agreed_unknowns, shared_level_bdds};

/// The corpus root, or a message that says how to set it. With `GINSIM_REQUIRE` set, the skip
/// is a failure: a self-skipped acceptance test is not a passed test.
fn corpus_root() -> Option<PathBuf> {
    match std::env::var("BIODIVINE_CORPUS") {
        Ok(value) => Some(PathBuf::from(value).join("ginsim")),
        Err(_) => {
            let message = "BIODIVINE_CORPUS is not set; skipping the GINsim converter corpus test";
            if std::env::var("GINSIM_REQUIRE").is_ok() {
                panic!("{message}, and GINSIM_REQUIRE is set");
            }
            eprintln!("{message}");
            None
        }
    }
}

/// One model directory of the corpus: the id and the paths the tests read.
#[derive(Clone)]
struct ModelDirectory {
    id: String,
    archive: PathBuf,
    multivalued_export: Option<PathBuf>,
    booleanized_export: Option<PathBuf>,
}

fn model_directories(corpus: &Path) -> Vec<ModelDirectory> {
    let mut directories: Vec<ModelDirectory> = std::fs::read_dir(corpus)
        .expect("the corpus directory reads")
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            path.is_dir()
                && path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.len() == 3 && name.bytes().all(|b| b.is_ascii_digit()))
        })
        .map(|path| {
            let id = path
                .file_name()
                .expect("a directory has a name")
                .to_string_lossy()
                .into_owned();
            let archives: Vec<PathBuf> = std::fs::read_dir(&path)
                .expect("the model directory reads")
                .filter_map(|entry| entry.ok().map(|entry| entry.path()))
                .filter(|entry| entry.extension().and_then(|ext| ext.to_str()) == Some("zginml"))
                .collect();
            assert_eq!(archives.len(), 1, "model {id} holds one archive");
            let export = |name: &str| {
                let path = path.join(name);
                path.is_file().then_some(path)
            };
            ModelDirectory {
                id,
                archive: archives[0].clone(),
                multivalued_export: export("source.multivalued.sbml"),
                booleanized_export: export("source.booleanized.sbml"),
            }
        })
        .collect();
    directories.sort_by(|a, b| a.id.cmp(&b.id));
    directories
}

fn read_model(directory: &ModelDirectory) -> GinsimModel {
    GinsimModel::read_path(&directory.archive)
        .unwrap_or_else(|error| panic!("model {}: {error:?}", directory.id))
        .into_value()
}

fn read_sbml(path: &Path, id: &str) -> LogicalModel {
    let text = std::fs::read_to_string(path).unwrap_or_else(|error| panic!("model {id}: {error}"));
    let document = Sbml::read_str(&text)
        .unwrap_or_else(|error| panic!("model {id}: the export does not read: {error}"));
    sbml::to_logical(&document)
        .unwrap_or_else(|error| panic!("model {id}: the export does not convert: {error}"))
        .into_value()
}

// -------------------------------------------------------------------------------------------------
// The export's spelling rules for species ids.
// -------------------------------------------------------------------------------------------------

/// The export's spelling rules for species ids, derived from the corpus files:
///
/// - every character an SBML identifier does not allow becomes an underscore. The corpus holds
///   hyphens in 17 variable ids, and every one of them is exported with the hyphen replaced
///   (`Bub2-Bfa1` becomes `Bub2_Bfa1`);
/// - a species whose id ends in `_out`, and whose prefix without the suffix is also a species
///   id, is exported with `_output` instead of `_out`. GINsim names each species' transition
///   `tr_<species>` and its output element `tr_<species>_out`, so the transition of `CTLA4_out`
///   would carry exactly the id of the output element of `CTLA4`'s transition, and element ids
///   must be unique. Model 195 holds both `CTLA4` and `CTLA4_out` (and `PDCD1` and `PDCD1_out`),
///   and the export renames the two `_out` species; the semantics test of the format crate
///   hand-checked the result against the files (the export's transitions of `CTLA4_output` and
///   `PDCD1_output` carry exactly the rules the graph holds).
///
/// The mapping is injective on every model of the corpus, and its image is exactly the set of
/// species ids the exports hold: the tests assert both, over all 49 models, and a variable the
/// mapping does not explain is a failure to investigate, never a skipped model.
fn export_species_ids(ids: &[String]) -> BTreeMap<String, String> {
    let sanitize = |id: &str| -> String {
        id.chars()
            .map(|character| {
                if character.is_ascii_alphanumeric() || character == '_' {
                    character
                } else {
                    '_'
                }
            })
            .collect()
    };
    let mut sanitized: HashMap<String, String> = HashMap::new();
    for id in ids {
        let clean = sanitize(id);
        assert!(
            sanitized.insert(clean.clone(), id.clone()).is_none(),
            "the sanitised ids must be unique: `{id}` and another id both give `{clean}`"
        );
    }
    let mut mapping: BTreeMap<String, String> = BTreeMap::new();
    for id in ids {
        let mut exported = sanitize(id);
        if let Some(prefix) = exported.strip_suffix("_out")
            && sanitized.contains_key(prefix)
        {
            exported = format!("{prefix}_output");
        }
        mapping.insert(id.clone(), exported);
    }
    // The image is unique.
    let mut images: HashMap<String, String> = HashMap::new();
    for (original, exported) in &mapping {
        assert!(
            !images.contains_key(exported),
            "two ids map to the same species id: `{}` and `{}` both give `{exported}`",
            images.get(exported).unwrap_or(original),
            original
        );
        images.insert(exported.clone(), original.clone());
    }
    mapping
}

// -------------------------------------------------------------------------------------------------
// The conversions over the whole corpus.
// -------------------------------------------------------------------------------------------------

/// Every GINsim model of the corpus converts, and the model the conversion writes reads back as
/// itself and carries the same function tables (variables the graph gives no rule are unknown on
/// both sides and agree by definition). The non-model archive entries are reported, one entry
/// per entry, each naming the entry it is about, and the initial levels follow the shape of the
/// initial state entry.
#[test]
fn every_corpus_model_converts_and_round_trips() {
    let Some(corpus) = corpus_root() else {
        return;
    };
    let directories = model_directories(&corpus);
    assert!(
        directories.len() >= 86,
        "the corpus should hold at least 86 GINsim models, found {}",
        directories.len()
    );

    // The condition walks are recursive; the run happens on a thread with a large stack, the way
    // the other corpus walks do.
    std::thread::Builder::new()
        .stack_size(1024 * 1024 * 1024)
        .spawn(move || {
            let mut failures = Vec::new();
            let mut non_model_entries = 0usize;
            let mut single_state_models = 0usize;
            for directory in &directories {
                let id = &directory.id;
                let model = read_model(directory);
                let conversion = match ginsim::to_logical(&model) {
                    Ok(conversion) => conversion,
                    Err(error) => {
                        failures.push(format!("{id}: to_logical failed: {error}"));
                        continue;
                    }
                };
                let logical = conversion.value().clone();

                // The non-model archive entries are reported, one entry per entry, each naming
                // the entry it is about.
                let ignored: Vec<String> = model
                    .ignored_entries()
                    .map(|entry| entry.name().to_string())
                    .collect();
                let reported = conversion
                    .report()
                    .entries()
                    .iter()
                    .filter(|entry| entry.code() == "non-model-archive-entry")
                    .filter(|entry| {
                        ignored
                            .iter()
                            .any(|name| entry.message().contains(&format!("`{name}`")))
                    })
                    .count();
                if reported != ignored.len() {
                    failures.push(format!(
                        "{id}: the archive holds {} entries the model does not read, the report \
                         names {reported}",
                        ignored.len(),
                    ));
                }
                non_model_entries += ignored.len();

                // The initial levels follow the shape of the entry: a single state (and a single
                // input condition) sets them; several named states set none and are reported.
                if let Some(conditions) = model.initial_conditions() {
                    let states = conditions.states();
                    let inputs = conditions.inputs();
                    if states.len() == 1 || (states.is_empty() && inputs.len() == 1) {
                        single_state_models += 1;
                        // The levels the conversion sets: the single state, then the single
                        // input condition (the input values win where they name the same
                        // variable, the way the conversion reads the entry).
                        let mut expected: BTreeMap<String, u32> = BTreeMap::new();
                        if let Some(state) = states.first() {
                            for assignment in state.assignments() {
                                expected
                                    .insert(assignment.variable().to_string(), assignment.level());
                            }
                        }
                        if inputs.len() == 1
                            && let Some(input) = inputs.first()
                        {
                            for assignment in input.assignments() {
                                expected
                                    .insert(assignment.variable().to_string(), assignment.level());
                            }
                        }
                        for (name, level) in expected {
                            let Some(variable) = logical
                                .find_variable(&VariableName::new(name.clone()).expect("a name"))
                            else {
                                continue;
                            };
                            if level <= variable.max_level().value() {
                                assert_eq!(
                                    variable.initial_level().map(|l| l.value()),
                                    Some(level),
                                    "{id}: the initial level of `{name}`"
                                );
                            }
                        }
                    } else if states.len() > 1 {
                        assert!(
                            conversion
                                .report()
                                .entries()
                                .iter()
                                .any(|entry| entry.code() == "initial-states-not-representable"),
                            "{id}: several initial states are not reported"
                        );
                        // Several states set no initial level; a single input condition still
                        // sets the levels of the variables it names.
                        let expected: BTreeMap<String, u32> = if inputs.len() == 1 {
                            inputs[0]
                                .assignments()
                                .iter()
                                .map(|assignment| {
                                    (assignment.variable().to_string(), assignment.level())
                                })
                                .collect()
                        } else {
                            BTreeMap::new()
                        };
                        for variable in logical.variables() {
                            let expected_level = expected
                                .get(variable.identifier().as_str())
                                .copied()
                                .filter(|level| *level <= variable.max_level().value());
                            assert_eq!(
                                variable.initial_level().map(|level| level.value()),
                                expected_level,
                                "{id}: the initial level of `{}` although the entry holds {} \
                                 states",
                                variable.identifier(),
                                states.len()
                            );
                        }
                    }
                }

                // The written model reads back as itself.
                let written = ginsim::from_logical(&logical, &ConversionOptions::default())
                    .unwrap_or_else(|error| panic!("{id}: from_logical failed: {error}"));
                let written_model = written.into_value();
                let bytes = written_model.write_bytes();
                let reread = GinsimModel::read_bytes(&bytes)
                    .unwrap_or_else(|error| {
                        panic!("{id}: the written archive does not read: {error:?}")
                    })
                    .into_value();
                if reread != written_model {
                    failures.push(format!(
                        "{id}: the written model does not read back as itself"
                    ));
                    continue;
                }

                // The functions survive: the converted model and the model read back from the
                // writing select the same levels in every state.
                let back = match ginsim::to_logical(&reread) {
                    Ok(conversion) => conversion.into_value(),
                    Err(error) => {
                        failures.push(format!("{id}: the written model does not convert: {error}"));
                        continue;
                    }
                };
                match functions_equal_agreed_unknowns(&logical, &back) {
                    Ok(None) => {}
                    Ok(Some(variable)) => {
                        failures.push(format!("{id}: the round trip differs at `{variable}`"))
                    }
                    Err(error) => {
                        failures.push(format!("{id}: the round trip is incomparable: {error}"))
                    }
                }
            }
            if !failures.is_empty() {
                panic!(
                    "{} of {} models failed:\n{}",
                    failures.len(),
                    directories.len(),
                    failures.join("\n")
                );
            }
            eprintln!(
                "all {} models convert, round trip and keep their functions; {} non-model archive \
                 entries reported; {single_state_models} models with a single initial state",
                directories.len(),
                non_model_entries
            );
        })
        .expect("spawn the worker thread")
        .join()
        .expect("the worker thread panics carry the failure message");
}

// -------------------------------------------------------------------------------------------------
// The comparison with GINsim's own SBML exports.
// -------------------------------------------------------------------------------------------------

/// The function tables of the 49 models with GINsim's own SBML export agree with the export,
/// as function tables over every state, under the export's spelling rules for species ids.
///
/// The agreement is exact wherever both sides hold a function. Where the `.ginml` graph gives a
/// variable no rule, the export writes what GINsim holds for a node without a rule — a
/// transition with no function terms (level 0 in every state) for a regular node, the identity
/// function or no transition at all for an input — and the common model holds no function at
/// all; the test asserts those shapes and reads them as the two spellings of "no dynamics",
/// which is what they are. Every disagreement was examined by hand before this test was written
/// (`docs/ginsim-export-comparison.md` records the examination, per corpus issue 57 GINsim's
/// exports can hide logical errors).
///
/// The one documented difference: model 146's `Swe1` carries both encodings and its export
/// follows the parameter table alone; the converted function is their level-wise maximum (the
/// rule the other both-encoding variables of the corpus follow), and the two differ in 12
/// states. The test pins that the difference is exactly there.
#[test]
fn the_exports_agree_with_the_ginsim_function_tables() {
    let Some(corpus) = corpus_root() else {
        return;
    };
    let directories = model_directories(&corpus);
    let with_export: Vec<ModelDirectory> = directories
        .iter()
        .filter(|directory| directory.multivalued_export.is_some())
        .cloned()
        .collect();
    assert_eq!(
        with_export.len(),
        49,
        "the corpus holds 49 GINsim models with an export, found {}",
        with_export.len()
    );

    std::thread::Builder::new()
        .stack_size(1024 * 1024 * 1024)
        .spawn(move || {
            let mut failures = Vec::new();
            let mut renames: Vec<(String, String, String)> = Vec::new();
            let mut exceptions = Vec::new();
            for directory in &with_export {
                let id = &directory.id;
                let model = read_model(directory);
                let ginml_logical = ginsim::to_logical(&model)
                    .unwrap_or_else(|error| panic!("{id}: to_logical failed: {error}"))
                    .into_value();
                let export_path = directory.multivalued_export.as_ref().expect("the export");
                let export_logical = read_sbml(export_path, id);

                // The spelling rules explain every id difference: the mapping is derived from
                // the files, applied to the variable ids, and the result must be exactly the
                // export's species.
                let ginml_ids: Vec<String> = ginml_logical
                    .variables()
                    .iter()
                    .map(|variable| variable.identifier().to_string())
                    .collect();
                let mapping = export_species_ids(&ginml_ids);
                for (original, exported) in &mapping {
                    if original != exported {
                        renames.push((id.clone(), original.clone(), exported.clone()));
                    }
                }
                let export_ids: BTreeSet<String> = export_logical
                    .variables()
                    .iter()
                    .map(|variable| variable.identifier().to_string())
                    .collect();
                let renamed = match rename_to_export(&ginml_logical, &mapping) {
                    Ok(renamed) => renamed,
                    Err(problem) => {
                        failures.push(format!("{id}: the id mapping does not apply: {problem}"));
                        continue;
                    }
                };
                let renamed_names: BTreeSet<String> = renamed
                    .variables()
                    .iter()
                    .map(|variable| variable.identifier().to_string())
                    .collect();
                if renamed_names != export_ids {
                    let missing: Vec<&String> = export_ids.difference(&renamed_names).collect();
                    let extra: Vec<&String> = renamed_names.difference(&export_ids).collect();
                    failures.push(format!(
                        "{id}: the mapping does not explain the ids: the export holds {missing:?} \
                         the converted model lacks, and the converted model holds {extra:?} the \
                         export lacks"
                    ));
                    continue;
                }

                // The per-variable comparison: over every state of the variables the two
                // functions mention, the levels the two functions select must agree — or the
                // variable is one of the shapes the graph gives no rule, whose export shape the
                // test asserts (the module documentation records the protocol).
                let inverse: BTreeMap<String, String> = mapping
                    .iter()
                    .map(|(original, exported)| (exported.clone(), original.clone()))
                    .collect();
                for variable in renamed.variables() {
                    let name = variable.identifier();
                    let ginml_function = variable.update_function();
                    let Some(export_variable) = export_logical.find_variable(name) else {
                        failures.push(format!(
                            "{id}: the export holds no species `{name}` although the mapping says \
                             it does"
                        ));
                        continue;
                    };
                    let export_function = export_variable.update_function();
                    if variable.max_level() != export_variable.max_level() {
                        failures.push(format!(
                            "{id}: `{name}` has maximum level {} in the graph and {} in the export",
                            variable.max_level(),
                            export_variable.max_level()
                        ));
                        continue;
                    }
                    match (ginml_function, export_function) {
                        (UpdateFunction::Specified { .. }, UpdateFunction::Specified { .. }) => {
                            let difference = compare_function_states(
                                &renamed,
                                name,
                                ginml_function,
                                export_function,
                            );
                            match difference {
                                None => {}
                                Some(_states)
                                    if (id.as_str(), name.as_str()) == ("146", "Swe1") =>
                                {
                                    // The one documented difference: the export follows the
                                    // parameter table alone. Reproduce the conclusion of the
                                    // semantics document: the export equals the parameter table
                                    // over every state, and the merged function (what the
                                    // conversion writes) differs from it.
                                    let parameter = model
                                        .parameter_update_function(
                                            inverse
                                                .get(name.as_str())
                                                .map(String::as_str)
                                                .expect("Swe1 is in the mapping"),
                                        )
                                        .expect("the parameter function reads")
                                        .expect("Swe1 has parameter entries");
                                    let mut export_equals_parameter = true;
                                    let mut merged_differs = false;
                                    for state in mentioned_states(&renamed, name, ginml_function) {
                                        let ginml_level = select(ginml_function, &state);
                                        // The parameter function is the format crate's own; its
                                        // state holds the ids of the graph.
                                        let graph_state: std::collections::BTreeMap<String, u32> =
                                            state
                                                .iter()
                                                .map(|(exported, level)| {
                                                    (
                                                        inverse
                                                            .get(exported)
                                                            .cloned()
                                                            .unwrap_or_else(|| exported.clone()),
                                                        *level,
                                                    )
                                                })
                                                .collect();
                                        let parameter_level = parameter.select(&graph_state);
                                        let export_level = select(export_function, &state);
                                        if parameter_level != export_level {
                                            export_equals_parameter = false;
                                        }
                                        if ginml_level != export_level {
                                            merged_differs = true;
                                        }
                                    }
                                    if !export_equals_parameter {
                                        failures.push(format!(
                                            "{id}: `Swe1`: the export does not equal the parameter \
                                             table, contrary to the semantics document"
                                        ));
                                    }
                                    if !merged_differs {
                                        failures.push(format!(
                                            "{id}: `Swe1`: the merged function equals the export \
                                             after all"
                                        ));
                                    }
                                    exceptions.push(name.to_string());
                                }
                                Some(states) => failures.push(format!(
                                    "{id}: the export differs at `{name}` (the mapping and the \
                                     shapes hold; this is a difference to examine by hand), in \
                                     the first differing states {states:?}"
                                )),
                            }
                        }
                        (UpdateFunction::Unknown, export_function) => {
                            let ginml_id = inverse
                                .get(name.as_str())
                                .map(String::as_str)
                                .unwrap_or_else(|| panic!("{id}: `{name}` is not in the mapping"));
                            let node = model
                                .graph()
                                .find_variable(ginml_id)
                                .unwrap_or_else(|| panic!("{id}: the graph holds no node"));
                            if node.is_input() {
                                // An input: the export writes the identity function (the
                                // carry-over) or no transition at all.
                                if !is_identity_or_unknown(export_function, name) {
                                    failures.push(format!(
                                        "{id}: `{name}` is an input but the export gives it a \
                                         function that is neither the identity nor unknown"
                                    ));
                                }
                            } else {
                                // A regular node without a rule: the export writes level 0 in
                                // every state (a transition with no function terms) or nothing.
                                let agrees = match export_function {
                                    UpdateFunction::Specified {
                                        terms,
                                        default_level,
                                    } => terms.is_empty() && *default_level == Level::new(0),
                                    UpdateFunction::Unknown => true,
                                };
                                if !agrees {
                                    failures.push(format!(
                                        "{id}: `{name}` has no rule in the graph but the export \
                                         gives it a function that is not level 0 in every state"
                                    ));
                                }
                            }
                        }
                        (UpdateFunction::Specified { .. }, UpdateFunction::Unknown) => {
                            failures.push(format!(
                                "{id}: `{name}` has a rule in the graph but no transition in the \
                                 export assigns it"
                            ));
                        }
                    }
                }
            }

            if !failures.is_empty() {
                panic!(
                    "{} of {} models failed:\n{}",
                    failures.len(),
                    with_export.len(),
                    failures.join("\n")
                );
            }

            // The hand-checked list of the ids the export renames, over the 49 models: 17
            // hyphen sanitised ids in five models and the two renames of model 195.
            renames.sort();
            let mut expected: Vec<(String, String, String)> = Vec::new();
            for model in ["146", "147", "159"] {
                expected.push((
                    model.to_string(),
                    "Bub2-Bfa1".to_string(),
                    "Bub2_Bfa1".to_string(),
                ));
            }
            for name in [
                "AP-1",
                "C-Jun",
                "c-Fos",
                "Elk-1",
                "FceRI-IgE",
                "FceRI-IgE-P",
                "FcgRIIB-P",
                "GRB2-SOS",
                "NF-kB",
                "RasGAP-Dok1",
                "SHIP-1",
                "SLP-76",
            ] {
                expected.push(("178".to_string(), name.to_string(), name.replace('-', "_")));
            }
            for name in ["b-cat_p", "b-cat_c"] {
                expected.push(("188".to_string(), name.to_string(), name.replace('-', "_")));
            }
            expected.push((
                "195".to_string(),
                "CTLA4_out".to_string(),
                "CTLA4_output".to_string(),
            ));
            expected.push((
                "195".to_string(),
                "PDCD1_out".to_string(),
                "PDCD1_output".to_string(),
            ));
            expected.sort();
            assert_eq!(renames, expected, "the ids the export renames");

            assert_eq!(
                exceptions,
                vec!["Swe1".to_string()],
                "the one documented difference is model 146's `Swe1`"
            );
            eprintln!(
                "all {} exports agree with the GINsim function tables under the spelling rules \
                 ({} ids renamed, the one documented difference of 146 `Swe1` pinned)",
                with_export.len(),
                renames.len()
            );
        })
        .expect("spawn the worker thread")
        .join()
        .expect("the worker thread panics carry the failure message");
}

/// Renames the variables of a model to the export's spelling, through the crate's renaming
/// machinery. The mapping is injective and its image disjoint from the kept names (the test
/// derives it from the files and asserts it), so no suffix is ever needed.
fn rename_to_export(
    logical: &LogicalModel,
    mapping: &BTreeMap<String, String>,
) -> Result<LogicalModel, String> {
    let rewriting = logical
        .rename_invalid_names(
            |name| mapping.get(name).is_none_or(|exported| exported == name),
            |name| {
                mapping
                    .get(name)
                    .cloned()
                    .unwrap_or_else(|| name.to_string())
            },
        )
        .map_err(|error| error.to_string())?;
    Ok(rewriting.model().clone())
}

/// Compares two update functions over every state of the variables they mention: the levels
/// they select must agree. Returns the first states where they differ, when they do.
///
/// The comparison is over the true states of the multi-valued variables — every combination of
/// levels of the variables the two functions mention, the variable itself included — which is
/// what the two functions compute over; a BDD comparison of the two condition structures would
/// read the conditions of different structures through one bit reading and could separate two
/// functions that agree in every state.
/// One differing state: the levels it holds, and the two levels the functions select.
type StateDifference = (Vec<(String, u32)>, u32, u32);

fn compare_function_states(
    ginml: &LogicalModel,
    name: &VariableName,
    ginml_function: &UpdateFunction,
    export_function: &UpdateFunction,
) -> Option<Vec<StateDifference>> {
    let mut differing = Vec::new();
    for state in mentioned_states(ginml, name, ginml_function) {
        let ginml_level = select(ginml_function, &state);
        let export_level = select(export_function, &state);
        if ginml_level != export_level {
            let witness: Vec<(String, u32)> = state.into_iter().collect();
            differing.push((witness, ginml_level, export_level));
            if differing.len() >= 8 {
                break;
            }
        }
    }
    if differing.is_empty() {
        None
    } else {
        Some(differing)
    }
}

/// Every state of the variables the function mentions (the target included), as level
/// assignments, in the enumeration order of the variable names. The state space of one variable
/// of the corpus is small enough (the largest is 18,432) for the enumeration.
fn mentioned_states(
    model: &LogicalModel,
    name: &VariableName,
    function: &UpdateFunction,
) -> Vec<BTreeMap<String, u32>> {
    let mut mentioned: BTreeSet<String> = BTreeSet::new();
    mentioned.insert(name.to_string());
    collect_mentions(function, &mut mentioned);
    let names: Vec<&VariableName> = mentioned
        .iter()
        .filter_map(|name| {
            model
                .find_variable(&VariableName::new(name.clone()).expect("a name"))
                .map(|variable| variable.identifier())
        })
        .collect();
    let domains: Vec<u32> = names
        .iter()
        .map(|name| {
            model
                .find_variable(name)
                .expect("checked above")
                .max_level()
                .value()
                + 1
        })
        .collect();
    let total: u64 = domains.iter().map(|domain| u64::from(*domain)).product();
    assert!(
        total <= 1_000_000,
        "the state space of `{name}` has {total} states"
    );
    let mut states = Vec::with_capacity(usize::try_from(total).expect("the states fit"));
    let mut counter = vec![0u32; names.len()];
    for _ in 0..total {
        let state: BTreeMap<String, u32> = names
            .iter()
            .zip(counter.iter())
            .map(|(name, value)| (name.to_string(), *value))
            .collect();
        states.push(state);
        // Mixed-radix increment.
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
    states
}

/// The variables a function's conditions mention.
fn collect_mentions(function: &UpdateFunction, out: &mut BTreeSet<String>) {
    if let UpdateFunction::Specified { terms, .. } = function {
        for term in terms {
            collect_condition_mentions(term.condition(), out);
        }
    }
}

fn collect_condition_mentions(condition: &Condition, out: &mut BTreeSet<String>) {
    match condition {
        Condition::Comparison { variable, .. } => {
            out.insert(variable.to_string());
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

/// The level the function selects in the state: the first term whose condition holds, and the
/// default level when no term holds.
fn select(function: &UpdateFunction, state: &BTreeMap<String, u32>) -> u32 {
    match function {
        UpdateFunction::Specified {
            terms,
            default_level,
        } => terms
            .iter()
            .find(|term| evaluate_condition(term.condition(), state))
            .map_or(default_level.value(), |term| term.level().value()),
        UpdateFunction::Unknown => 0,
    }
}

/// Whether a condition holds in the state: the true semantics of the common model's conditions.
fn evaluate_condition(condition: &Condition, state: &BTreeMap<String, u32>) -> bool {
    match condition {
        Condition::True => true,
        Condition::False => false,
        Condition::Comparison {
            variable,
            operator,
            level,
        } => {
            let value = state.get(variable.as_str()).copied().unwrap_or(0);
            let level = level.value();
            match operator {
                ComparisonOperator::Less => value < level,
                ComparisonOperator::LessOrEqual => value <= level,
                ComparisonOperator::Equal => value == level,
                ComparisonOperator::GreaterOrEqual => value >= level,
                ComparisonOperator::Greater => value > level,
            }
        }
        Condition::And(conditions) => conditions
            .iter()
            .all(|condition| evaluate_condition(condition, state)),
        Condition::Or(conditions) => conditions
            .iter()
            .any(|condition| evaluate_condition(condition, state)),
        Condition::Not(inner) => !evaluate_condition(inner, state),
        Condition::Call { .. } => panic!("a call has no meaning in a state"),
    }
}

/// Whether a function is the identity function of its own level, or unknown (the carry-over).
fn is_identity_or_unknown(function: &UpdateFunction, name: &VariableName) -> bool {
    match function {
        UpdateFunction::Unknown => true,
        UpdateFunction::Specified {
            terms,
            default_level,
        } => {
            *default_level == Level::new(0)
                && terms.iter().enumerate().all(|(index, term)| {
                    let expected = u32::try_from(index + 1).expect("the term index fits a level");
                    term.level() == Level::new(expected)
                        && matches!(
                            term.condition(),
                            Condition::Comparison {
                                variable,
                                operator: ComparisonOperator::Equal,
                                level,
                            } if variable == name && *level == Level::new(expected)
                        )
                })
        }
    }
}

/// The terms of the identity function of a variable of the given maximum level: term `k` holds
/// exactly when the variable is at level `k`.
fn identity_terms(name: &VariableName, maximum: u32) -> Vec<Term> {
    (1..=maximum)
        .map(|level| {
            Term::new(
                Level::new(level),
                Condition::comparison(name.clone(), ComparisonOperator::Equal, Level::new(level)),
            )
        })
        .collect()
}

// -------------------------------------------------------------------------------------------------
// The Boolean encoding against GINsim's own booleanisation.
// -------------------------------------------------------------------------------------------------

/// The Boolean encoding of the models (the one-level-at-a-time encoding of the common model)
/// equals GINsim's own booleanisation — `source.booleanized.sbml` — under the unary-state
/// constraint, for every model that holds the export.
///
/// GINsim's booleanisation names the bits the encoding names (`x_b1` to `x_bm` for a variable of
/// maximum `m`, the variable itself when `m` is 1), and the comparison reads the two models
/// under the decoding the encoding documents: the unary (prefix) bit patterns, in which `x >= k`
/// is the bit `x_bk`. Under that constraint the next-state functions of the two models are equal
/// as BDDs, over every state, for every bit of every variable the graph gives a rule. The
/// variables the graph gives no rule are excluded and recorded: GINsim drains their bits toward
/// level 0 one step at a time (or writes level 0 in every state), while the common encoding
/// leaves a variable without a function unchanged — neither is the dynamics of the model, since
/// the `.ginml` holds no rule for them.
///
/// The comparison is an equality *under* the constraint, never an equality of the two Boolean
/// networks on every bit assignment: off the unary states the two models are free to differ
/// (and do — the rule-less drain shows it), and the constraint is exactly the set of states the
/// encodings share.
#[test]
fn the_boolean_encoding_matches_the_booleanized_exports() {
    let Some(corpus) = corpus_root() else {
        return;
    };
    let directories = model_directories(&corpus);
    let with_export: Vec<ModelDirectory> = directories
        .iter()
        .filter(|directory| directory.booleanized_export.is_some())
        .cloned()
        .collect();
    assert_eq!(
        with_export.len(),
        50,
        "the corpus holds 50 GINsim models with a booleanised export, found {}",
        with_export.len()
    );

    std::thread::Builder::new()
        .stack_size(1024 * 1024 * 1024)
        .spawn(move || {
            let mut failures = Vec::new();
            let mut excluded_total = 0usize;
            let mut compared_bits = 0usize;
            let mut exceptions = Vec::new();
            for directory in &with_export {
                let id = &directory.id;
                let model = read_model(directory);
                let logical = ginsim::to_logical(&model)
                    .unwrap_or_else(|error| panic!("{id}: to_logical failed: {error}"))
                    .into_value();
                let encoded = logical.boolean_encoding();
                let booleanized = read_sbml(
                    directory.booleanized_export.as_ref().expect("the export"),
                    id,
                );

                // The name mapping, derived from the graph: the bits of a variable of maximum
                // `m` are `<id>_b1` to `<id>_bm` under the export's spelling rules, and a
                // Boolean variable keeps its own (spelled) id.
                let ginml_ids: Vec<String> = logical
                    .variables()
                    .iter()
                    .map(|variable| variable.identifier().to_string())
                    .collect();
                let spelling = export_species_ids(&ginml_ids);
                let mut mapping: BTreeMap<String, String> = BTreeMap::new();
                let mut multi_valued: Vec<(String, u32)> = Vec::new();
                for variable in logical.variables() {
                    let name = variable.identifier().as_str();
                    let maximum = variable.max_level().value();
                    let spelled = spelling
                        .get(name)
                        .cloned()
                        .unwrap_or_else(|| name.to_string());
                    if maximum > 1 {
                        multi_valued.push((name.to_string(), maximum));
                        for level in 1..=maximum {
                            mapping
                                .insert(format!("{name}_b{level}"), format!("{spelled}_b{level}"));
                        }
                    } else {
                        mapping.insert(name.to_string(), spelled);
                    }
                }
                let booleanized_ids: BTreeSet<String> = booleanized
                    .variables()
                    .iter()
                    .map(|variable| variable.identifier().to_string())
                    .collect();
                let mapped_ids: BTreeSet<String> = mapping.values().cloned().collect();
                if booleanized_ids != mapped_ids {
                    let missing: Vec<&String> = booleanized_ids.difference(&mapped_ids).collect();
                    let extra: Vec<&String> = mapped_ids.difference(&booleanized_ids).collect();
                    failures.push(format!(
                        "{id}: the booleanised export holds {missing:?} the encoding lacks, and \
                         the encoding has {extra:?} the export lacks"
                    ));
                    continue;
                }

                // Rename the booleanised model to the encoding's names, and write the unknown
                // functions as the identity they are: an input keeps its level, and GINsim
                // writes the carry-over as the identity function or no transition at all.
                let inverse: BTreeMap<String, String> = mapping
                    .iter()
                    .map(|(encoded_name, spelled)| (spelled.clone(), encoded_name.clone()))
                    .collect();
                let renamed = booleanized
                    .rename_invalid_names(
                        |name| inverse.get(name).is_none_or(|encoded| encoded == name),
                        |name| {
                            inverse
                                .get(name)
                                .cloned()
                                .unwrap_or_else(|| name.to_string())
                        },
                    )
                    .unwrap_or_else(|error| panic!("{id}: the renaming failed: {error}"))
                    .model()
                    .clone();
                let encoded_side = identity_for_unknown(&encoded);
                let export_side = identity_for_unknown(&renamed);

                // The excluded variables: those the graph gives no rule (inputs and rule-less
                // nodes alike). Their bits are not dynamics the comparison can judge.
                let excluded: BTreeSet<String> = logical
                    .variables()
                    .iter()
                    .filter(|variable| variable.update_function().is_unknown())
                    .map(|variable| variable.identifier().to_string())
                    .collect();
                excluded_total += excluded.len();

                let encoding = match shared_level_bdds(&encoded_side, &export_side) {
                    Ok(encoding) => encoding,
                    Err(error) => {
                        failures.push(format!("{id}: the encoding is not comparable: {error}"));
                        continue;
                    }
                };

                // The unary constraint: for every multi-valued variable, bit `k` implies bit
                // `k - 1` — the patterns the encoding maintains and GINsim's booleanisation
                // reads. The bits of a variable stand consecutively in the encoding, in
                // ascending level order.
                let mut constraint = encoding.variables.mk_true();
                let mut owner_bits: Vec<(String, Vec<usize>)> = Vec::new();
                let mut current: Option<(String, Vec<usize>)> = None;
                for (index, variable) in encoded.variables().iter().enumerate() {
                    let owner = owner_of(variable.identifier().as_str(), &multi_valued, &logical)
                        .filter(|owner| multi_valued.iter().any(|(name, _)| name == owner));
                    match (owner, &mut current) {
                        (Some(owner), Some((seen, indices))) if *seen == owner => {
                            indices.push(index);
                        }
                        (Some(owner), _) => {
                            if let Some(finished) = current.take() {
                                owner_bits.push(finished);
                            }
                            current = Some((owner, vec![index]));
                        }
                        (None, _) => {
                            if let Some(finished) = current.take() {
                                owner_bits.push(finished);
                            }
                        }
                    }
                }
                if let Some(finished) = current.take() {
                    owner_bits.push(finished);
                }
                for (owner, indices) in &owner_bits {
                    let maximum = multi_valued
                        .iter()
                        .find(|(name, _)| name == owner)
                        .map(|(_, maximum)| *maximum)
                        .expect("the owner is multi-valued");
                    assert_eq!(
                        indices.len(),
                        usize::try_from(maximum).expect("the maximum fits"),
                        "the bits of `{owner}` stand in ascending level order"
                    );
                    for level in 2..=maximum {
                        // The bits of the owner stand in `indices`, in ascending level order.
                        let higher_index =
                            indices[usize::try_from(level - 1).expect("the level fits")];
                        let lower_index =
                            indices[usize::try_from(level - 2).expect("the level fits")];
                        let higher = encoding
                            .variables
                            .mk_literal(encoding.bits[higher_index][0], true);
                        let lower = encoding
                            .variables
                            .mk_literal(encoding.bits[lower_index][0], true);
                        constraint = constraint.and(&higher.imp(&lower));
                    }
                }

                // The comparison: for every bit of every variable the graph gives a rule, the
                // next-state functions of the two models are equal under the constraint.
                let false_bdd = encoding.variables.mk_false();
                for (index, variable) in encoded.variables().iter().enumerate() {
                    let name = variable.identifier().as_str();
                    let owner = owner_of(name, &multi_valued, &logical);
                    if owner
                        .as_deref()
                        .is_some_and(|owner| excluded.contains(owner))
                    {
                        continue;
                    }
                    compared_bits += 1;
                    let encoded_bdd = &encoding.first[index][0];
                    let export_bdd = &encoding.second[index][0];
                    let difference = constraint.and(&encoded_bdd.xor(export_bdd));
                    if difference != false_bdd {
                        // The one documented difference: model 146's `Swe1` carries both
                        // encodings and GINsim's exports follow the parameter table alone; the
                        // encoding follows their level-wise maximum, which differs from it (the
                        // semantics document of the format crate records the examination). The
                        // test pins that the difference is exactly there: it must hold, and it
                        // must not hold anywhere else.
                        if id.as_str() == "146" && owner.as_deref() == Some("Swe1") {
                            exceptions.push(format!("{id}/{name}"));
                        } else {
                            failures.push(format!(
                                "{id}: the encoding and the booleanised export differ at `{name}` \
                                 under the unary constraint"
                            ));
                        }
                    }
                }
            }
            assert_eq!(
                exceptions,
                vec!["146/Swe1_b1".to_string(), "146/Swe1_b2".to_string()],
                "the one documented difference is model 146's `Swe1`, in both of its bits"
            );
            if !failures.is_empty() {
                panic!(
                    "{} of {} models failed:\n{}",
                    failures.len(),
                    with_export.len(),
                    failures.join("\n")
                );
            }
            eprintln!(
                "all {} booleanised exports equal the Boolean encoding under the unary constraint \
                 ({compared_bits} bits compared, {excluded_total} rule-less or input variables \
                 excluded, the documented difference of 146 `Swe1` pinned)",
                with_export.len()
            );
        })
        .expect("spawn the worker thread")
        .join()
        .expect("the worker thread panics carry the failure message");
}

/// The variable of the logical model a bit of the encoding comes from: a Boolean variable keeps
/// its name, a bit `x_bk` belongs to `x`.
fn owner_of(name: &str, multi_valued: &[(String, u32)], logical: &LogicalModel) -> Option<String> {
    if logical
        .find_variable(&VariableName::new(name).expect("a name"))
        .is_some()
    {
        return Some(name.to_string());
    }
    multi_valued.iter().find_map(|(owner, _)| {
        name.strip_prefix(&format!("{owner}_b"))
            .map(|_| owner.clone())
    })
}

/// A copy of the model in which every unknown update function is the identity function of the
/// variable's own level — what "keeps its level" means as a function table, and what GINsim
/// writes for the input-flagged nodes.
fn identity_for_unknown(model: &LogicalModel) -> LogicalModel {
    let mut normalised = model.clone();
    for variable in model.variables() {
        if variable.update_function().is_unknown()
            && let Some(species) = normalised.find_variable_mut(variable.identifier())
        {
            let _ = species.set_update_function(UpdateFunction::Specified {
                terms: identity_terms(variable.identifier(), variable.max_level().value()),
                default_level: Level::new(0),
            });
        }
    }
    normalised
}
