//! The corpus test of the MaBoSS converter: every `.aeon` model of the corpus converts to
//! MaBoSS and back, with every update function preserved.
//!
//! The round trip is `.aeon` → [`LogicalModel`] → MaBoSS (the exported shape of the converter:
//! every node carries its function as `logic` and the rates `@logic ? $u_x : 0` and
//! `@logic ? 0 : $d_x`, the configuration sets every parameter to `1`) → read back →
//! [`LogicalModel`], and the functions of the two common models are compared.
//!
//! # The comparison
//!
//! The two models are Boolean, and the comparison reads every comparison of a Boolean variable
//! as the one state bit of it — faithful on every assignment, whatever the shape of the
//! condition — so the functions are compared as BDDs, which holds for models of any size (the
//! helper checks the variable sets, the maximum levels and every function; an input of the
//! first model and the identity function the round trip gives it encode the same). Where the
//! state space of the variables a function mentions is within a million, the test also
//! enumerates those states and compares the selected level of every state, the method the GINsim
//! corpus comparison uses; a model whose functions agree under both checks is a model whose
//! round trip preserved its dynamics.
//!
//! # Run it in release mode
//!
//! The corpus holds models of several megabytes, and the round trip re-reads and re-derives
//! them: in a debug build the run takes tens of minutes, in release a few. Run it with
//!
//! ```text
//! BIODIVINE_CORPUS=/path/to/corpus MABOSS_REQUIRE=1 cargo test \
//!     -p biodivine-lib-io-logical --features maboss --release \
//!     --test maboss_corpus -- --nocapture
//! ```
//!
//! The test needs the corpus at `<BIODIVINE_CORPUS>/` and self-skips with a printed message
//! when `BIODIVINE_CORPUS` is unset; `MABOSS_REQUIRE=1` turns that skip into a failure, so a
//! self-skipped acceptance test is not a passed test.

#![cfg(all(feature = "maboss", feature = "aeon"))]

mod common;

use std::path::{Path, PathBuf};

use biodivine_lib_io_aeon::AeonModel;
use biodivine_lib_io_logical::{
    ComparisonOperator, Condition, ConversionOptions, LogicalModel, VariableName, aeon, maboss,
};
use common::functions_equal;

/// The corpus root, or a message that says how to set it. With `MABOSS_REQUIRE` set, the skip
/// is a failure: a self-skipped acceptance test is not a passed test.
fn corpus_root() -> Option<PathBuf> {
    match std::env::var("BIODIVINE_CORPUS") {
        Ok(value) => Some(PathBuf::from(value)),
        Err(_) => {
            let message = "BIODIVINE_CORPUS is not set; skipping the MaBoSS converter corpus test";
            if std::env::var("MABOSS_REQUIRE").is_ok() {
                panic!("{message}, and MABOSS_REQUIRE is set");
            }
            eprintln!("{message}");
            None
        }
    }
}

/// One model of the corpus: the outcome of the round trip.
#[derive(Debug)]
struct ModelResult {
    id: String,
    /// The export renamed a name (none of the corpus models needs it; the count is asserted).
    renamed: usize,
    /// Every function survived, as BDDs.
    bdd_equal: bool,
    /// Every function survived, by enumerating the states of the variables each mentions
    /// (where the state space allows it).
    enumerated: Option<bool>,
    /// The first problem, if any.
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

/// The state space above which the per-variable enumeration is not run (the BDD comparison
/// covers those models; the count of enumerated models is printed).
const ENUMERATION_LIMIT: u64 = 1_000_000;

/// The work (states times condition nodes) above which the per-variable enumeration is not run.
const ENUMERATION_WORK_LIMIT: u64 = 100_000_000;

/// The number of nodes of a function's conditions.
fn condition_size(function: &biodivine_lib_io_logical::UpdateFunction) -> u64 {
    if let biodivine_lib_io_logical::UpdateFunction::Specified { terms, .. } = function {
        terms
            .iter()
            .map(|term| condition_nodes(term.condition()))
            .sum()
    } else {
        0
    }
}

fn condition_nodes(condition: &Condition) -> u64 {
    1 + match condition {
        Condition::True | Condition::False | Condition::Comparison { .. } => 0,
        Condition::And(children) | Condition::Or(children) => {
            children.iter().map(condition_nodes).sum()
        }
        Condition::Not(inner) => condition_nodes(inner),
        Condition::Call { arguments, .. } => arguments.iter().map(condition_nodes).sum(),
    }
}

fn run(corpus: PathBuf) -> Vec<ModelResult> {
    let mut results = Vec::new();
    for dir in model_dirs(&corpus) {
        let id = dir
            .file_name()
            .expect("a directory has a name")
            .to_string_lossy()
            .into_owned();
        let started = std::time::Instant::now();
        let mut phase = started;
        let mut timings: Vec<(&str, std::time::Duration)> = Vec::new();
        macro_rules! mark {
            ($name:literal) => {
                timings.push(($name, phase.elapsed()));
                phase = std::time::Instant::now();
            };
        }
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
        mark!("aeon");

        // The test renames what the MaBoSS grammar cannot hold, with the rule of the converter
        // (the identifier of the format, minus its keywords); the export then runs with
        // renaming refused, so a name the converter refuses but the test kept fails here. No
        // model of the corpus needs a rename, and the count is asserted below.
        let prepared = reference
            .rename_invalid_names(is_valid_node_name, propose_node_name)
            .unwrap_or_else(|error| panic!("{id}: the test-side renaming failed: {error}"));
        let renamed = prepared.mapping().len();
        let prepared = prepared.model().clone();
        mark!("rename");

        // .aeon → MaBoSS: the exported shape.
        let maboss_model = maboss::from_logical(&prepared, &ConversionOptions::default())
            .unwrap_or_else(|error| panic!("{id}: MaBoSS from_logical failed: {error}"))
            .into_value();
        mark!("export");

        // The written parts read back as a model.
        let reread = biodivine_lib_io_maboss::MaBoSSModel::read_parts(maboss_model.write_parts())
            .unwrap_or_else(|error| panic!("{id}: the written parts do not read: {error}"))
            .into_value();
        mark!("read");

        // MaBoSS → .aeon-side: the functions the rates derive.
        let round = maboss::to_logical(&reread)
            .unwrap_or_else(|error| panic!("{id}: MaBoSS to_logical failed: {error}"))
            .into_value();
        mark!("import");

        // The comparison: the BDDs first (any size), the enumeration where it fits.
        let bdd_equal = match functions_equal(&reference, &round) {
            Ok(None) => true,
            Ok(Some(variable)) => {
                record(
                    &mut problem,
                    format!("the round trip differs at `{variable}` (BDDs)"),
                );
                false
            }
            Err(error) => {
                record(
                    &mut problem,
                    format!("the round trip is incomparable as BDDs: {error}"),
                );
                false
            }
        };
        mark!("bdd");
        let enumerated = match enumerate_round_trip(&reference, &round) {
            Ok(outcome) => {
                if let Some(variable) = outcome.difference {
                    record(
                        &mut problem,
                        format!("the round trip differs at `{variable}` (states)"),
                    );
                    Some(false)
                } else if outcome.enumerated {
                    Some(true)
                } else {
                    None
                }
            }
            Err(message) => {
                record(&mut problem, message);
                None
            }
        };

        mark!("enumerate");
        let _ = &phase;
        let phases: Vec<String> = timings
            .iter()
            .map(|(name, d)| format!("{name}={:.1}s", d.as_secs_f64()))
            .collect();
        eprintln!(
            "  {id}: done in {:?} [{}]",
            started.elapsed(),
            phases.join(" ")
        );
        results.push(ModelResult {
            id,
            renamed,
            bdd_equal,
            enumerated,
            problem,
        });
    }
    results
}

/// The outcome of the per-variable enumeration: whether any variable was enumerated, and the
/// first variable whose selected levels differ.
#[derive(Debug)]
struct Enumeration {
    enumerated: bool,
    difference: Option<String>,
}

/// Compares the two models variable by variable by enumerating the states of the variables each
/// function mentions, where the states fit the limits (the BDD comparison covers the models it
/// does not): the first variable whose selected levels differ, or [`None`] when every
/// enumerated state agrees. [`Err`] when the models cannot be enumerated against each other.
fn enumerate_round_trip(
    reference: &LogicalModel,
    round: &LogicalModel,
) -> Result<Enumeration, String> {
    if reference.variables().len() != round.variables().len() {
        return Err(format!(
            "the round trip holds {} variables and the model {} (counts)",
            round.variables().len(),
            reference.variables().len()
        ));
    }
    if reference.variables().len() != round.variables().len() {
        return Err(format!(
            "the round trip holds {} variables and the model {}",
            round.variables().len(),
            reference.variables().len()
        ));
    }
    for (variable, other) in reference.variables().iter().zip(round.variables()) {
        if variable.identifier() != other.identifier() {
            return Err(format!(
                "the round trip renamed `{}` to `{}`",
                variable.identifier(),
                other.identifier()
            ));
        }
        if variable.max_level() != other.max_level() {
            return Err(format!(
                "the maximum level of `{}` changed",
                variable.identifier()
            ));
        }
    }
    let mut outcome = Enumeration {
        enumerated: false,
        difference: None,
    };
    for variable in reference.variables() {
        let name = variable.identifier();
        let written = variable.update_function();
        let back = round
            .find_variable(name)
            .expect("the variables are the same")
            .update_function();
        // An input of the reference is written as the identity and reads back as the identity:
        // the BDD comparison encodes both the same way, and the enumeration has nothing to
        // compare (the written function has no terms). A function the round trip left unknown
        // where the model specified one is a difference.
        if written.is_unknown() {
            if !back.is_unknown() {
                // The identity the round trip writes: every state keeps its own level, which is
                // what an input does; compare it against the identity directly.
                let states = identity_states(reference, name);
                for state in &states {
                    if select_identity(name, back, state)
                        != *state.get(name.as_str()).expect("a state")
                    {
                        outcome.difference = Some(name.to_string());
                        return Ok(outcome);
                    }
                }
                outcome.enumerated = true;
            }
            continue;
        }
        if back.is_unknown() {
            outcome.difference = Some(name.to_string());
            return Ok(outcome);
        }
        let Some(market) = mentioned_states(reference, name, written, back) else {
            continue;
        };
        outcome.enumerated = true;
        for state in &market {
            let written_level = select(written, reference, state);
            let back_level = select(back, round, state);
            if written_level != back_level {
                outcome.difference = Some(name.to_string());
                return Ok(outcome);
            }
        }
    }
    Ok(outcome)
}

/// The states of one variable alone: `0` and `1`.
fn identity_states(
    model: &LogicalModel,
    name: &VariableName,
) -> Vec<std::collections::BTreeMap<String, u32>> {
    let variable = model.find_variable(name).expect("a variable of the model");
    let mut states = Vec::new();
    for level in 0..=variable.max_level().value() {
        let mut state = std::collections::BTreeMap::new();
        state.insert(name.to_string(), level);
        states.push(state);
    }
    states
}

/// The level the round-trip function selects in a state of one variable: an unknown function
/// keeps the level (the identity); a specified one is read as usual.
fn select_identity(
    name: &VariableName,
    function: &biodivine_lib_io_logical::UpdateFunction,
    state: &std::collections::BTreeMap<String, u32>,
) -> u32 {
    let biodivine_lib_io_logical::UpdateFunction::Specified {
        terms,
        default_level,
    } = function
    else {
        return state[name.as_str()];
    };
    for term in terms {
        if holds(term.condition(), &LogicalModel::new(), state) {
            return term.level().value();
        }
    }
    default_level.value()
}

/// The states of the variables a function mentions, when their number is within the
/// enumeration limit; [`None`] when it is above (the BDD comparison covers those).
fn mentioned_states(
    model: &LogicalModel,
    name: &VariableName,
    function: &biodivine_lib_io_logical::UpdateFunction,
    other: &biodivine_lib_io_logical::UpdateFunction,
) -> Option<Vec<std::collections::BTreeMap<String, u32>>> {
    let mut mentioned: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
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
    if total > ENUMERATION_LIMIT {
        return None;
    }
    // The conditions can be large as well; the enumeration reads every state, so the work is
    // the states times the conditions, and the budget keeps it proportional to a model.
    let work = total.saturating_mul(condition_size(function) + condition_size(other) + 1);
    if work > ENUMERATION_WORK_LIMIT {
        return None;
    }
    let total = usize::try_from(total).expect("the states fit");
    let mut states = Vec::with_capacity(total);
    let mut counter = vec![0u32; names.len()];
    for _ in 0..total {
        let state: std::collections::BTreeMap<String, u32> = names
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
    Some(states)
}

fn collect_mentions(
    function: &biodivine_lib_io_logical::UpdateFunction,
    out: &mut std::collections::BTreeSet<String>,
) {
    if let biodivine_lib_io_logical::UpdateFunction::Specified { terms, .. } = function {
        for term in terms {
            collect_condition_mentions(term.condition(), out);
        }
    }
}

fn collect_condition_mentions(condition: &Condition, out: &mut std::collections::BTreeSet<String>) {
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

/// The level a function selects in a state.
fn select(
    function: &biodivine_lib_io_logical::UpdateFunction,
    model: &LogicalModel,
    state: &std::collections::BTreeMap<String, u32>,
) -> u32 {
    let biodivine_lib_io_logical::UpdateFunction::Specified {
        terms,
        default_level,
    } = function
    else {
        panic!("the enumeration reads the functions the comparison allows");
    };
    for term in terms {
        if holds(term.condition(), model, state) {
            return term.level().value();
        }
    }
    default_level.value()
}

fn holds(
    condition: &Condition,
    model: &LogicalModel,
    state: &std::collections::BTreeMap<String, u32>,
) -> bool {
    match condition {
        Condition::True => true,
        Condition::False => false,
        Condition::Comparison {
            variable,
            operator,
            level,
        } => {
            let value = state.get(variable.as_str()).copied().unwrap_or_else(|| {
                panic!(
                    "the condition names `{variable}`, which the enumeration does not hold \
                         (the model: {})",
                    model.variables().len()
                )
            });
            let bound = level.value();
            match operator {
                ComparisonOperator::Less => value < bound,
                ComparisonOperator::LessOrEqual => value <= bound,
                ComparisonOperator::Equal => value == bound,
                ComparisonOperator::GreaterOrEqual => value >= bound,
                ComparisonOperator::Greater => value > bound,
            }
        }
        Condition::And(conditions) => conditions.iter().all(|c| holds(c, model, state)),
        Condition::Or(conditions) => conditions.iter().any(|c| holds(c, model, state)),
        Condition::Not(inner) => !holds(inner, model, state),
        Condition::Call { .. } => panic!("the corpus models hold no calls"),
    }
}

/// Whether `name` is an identifier a `.bnd` file holds for a node: the rule of the converter,
/// kept here so that the test can rename what the grammar cannot hold before the export, which
/// then runs with renaming refused.
fn is_valid_node_name(name: &str) -> bool {
    let mut characters = name.chars();
    let Some(first) = characters.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    if !characters.all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return false;
    }
    !matches!(
        name.to_ascii_lowercase().as_str(),
        "node" | "single_expression" | "not" | "and" | "or" | "xor"
    )
}

fn propose_node_name(name: &str) -> String {
    let mut proposed: String = name
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || character == '_' {
                character
            } else {
                '_'
            }
        })
        .collect();
    if let Some(first) = proposed.chars().next()
        && !first.is_ascii_alphabetic()
        && first != '_'
    {
        let rest: String = proposed.chars().skip(1).collect();
        proposed = format!("_{rest}");
    }
    // A name that sanitises to a keyword of the grammar is still no identifier; an underscore
    // makes it one, and the rewriting machinery refines a collision with its `_2`, `_3`, …
    // suffixes.
    if !is_valid_node_name(&proposed) {
        proposed.push('_');
    }
    proposed
}

#[test]
fn every_corpus_model_survives_a_round_trip_through_maboss() {
    let Some(corpus) = corpus_root() else { return };

    // The condition walk of the comparison is recursive, and a corpus line can nest a hundred
    // thousand operators, so the run happens on a thread with a large stack.
    let results = std::thread::Builder::new()
        .stack_size(1 << 30)
        .spawn(move || run(corpus))
        .expect("spawn the comparison thread")
        .join()
        .expect("the comparison thread did not panic");

    assert!(
        results.len() >= 285,
        "the corpus holds {} models, fewer than the 285 of the run",
        results.len()
    );
    let total = results.len();

    let renamed: Vec<&ModelResult> = results.iter().filter(|r| r.renamed > 0).collect();
    let failed: Vec<&ModelResult> = results
        .iter()
        .filter(|r| !r.bdd_equal || r.enumerated == Some(false))
        .collect();
    let enumerated: Vec<&ModelResult> = results
        .iter()
        .filter(|r| r.enumerated == Some(true))
        .collect();

    assert!(
        renamed.is_empty(),
        "the corpus models renamed by the export: {:?}",
        renamed
            .iter()
            .map(|r| (r.id.as_str(), r.renamed))
            .collect::<Vec<_>>()
    );
    assert!(
        failed.is_empty(),
        "the round trip failed for: {:?}",
        failed
            .iter()
            .map(|r| (r.id.as_str(), r.problem.as_deref()))
            .collect::<Vec<_>>()
    );

    eprintln!(
        "corpus models: {total}\n\
         .aeon -> MaBoSS -> .aeon preserves every function (BDDs): {}/{total}\n\
         the per-variable state enumeration ran for {}/{} models (the rest are above the \
         limits and are covered by the BDD comparison)\n\
         names renamed by the export: 0 (the grammar of the format holds every name of the \
         corpus)",
        total - failed.len(),
        enumerated.len(),
        total,
    );
}
