//! The function tables against GINsim's own SBML exports, over the whole GINsim corpus.
//!
//!     BIODIVINE_CORPUS=/path/to/corpus cargo test -p biodivine-lib-io-ginsim --release
//!
//! The test needs the corpus at `<BIODIVINE_CORPUS>/ginsim/` and self-skips with a printed
//! message when `BIODIMINE_CORPUS` is unset; `scripts/verify.sh` runs it with `GINSIM_REQUIRE=1`,
//! which turns that skip into a failure, so the gate proves execution.
//!
//! What it establishes, per the semantics document of the crate (`docs/ginsim-semantics.md`):
//!
//! - every variable that carries a rule of either kind reads into a function table; every
//!   variable without a rule fails with `no-update-rule`;
//! - in every model that holds GINsim's own SBML export, the function of every variable that is
//!   not an input equals the function of the export's transition, over every state of the
//!   variables the two mention — for the expression rules alone, for the parameter entries
//!   alone, and for the level-wise maximum the two sources combine into;
//! - the levels that hold several expressions are the disjunction of them: the condition of such
//!   a level is an `Or` with one child per expression;
//! - the rule for a variable that carries both encodings holds over the whole corpus, with the
//!   one documented exception of corpus model 146's `Swe1`, whose export follows the parameter
//!   table alone (the test pins the exception: the parameter function equals the export there,
//!   and the merged function does not).

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::path::Path;

use biodivine_lib_io_ginsim::{Condition, GinsimModel, UpdateFunction};

/// The hand-checked species ids of corpus model 195: the export renames the two variables whose
/// id ends in `_out`, and the rename was verified against the files (the export's transitions of
/// `CTLA4_output` and `PDCD1_output` carry exactly the rules the graph holds).
const RENAMED_SPECIES: &[(&str, &str, &str)] = &[
    ("195", "CTLA4_out", "CTLA4_output"),
    ("195", "PDCD1_out", "PDCD1_output"),
];

/// The one variable that carries both encodings and whose export does not follow the level-wise
/// maximum: model 146's `Swe1`, whose export equals the parameter table alone. The semantics
/// document records it.
const MAX_RULE_EXCEPTION: (&str, &str) = ("146", "Swe1");

#[test]
fn the_function_tables_match_ginsims_own_exports() {
    let corpus = match corpus_root() {
        Some(root) => root,
        None => return,
    };
    let handle = std::thread::Builder::new()
        .stack_size(1 << 30)
        .spawn(move || run(&corpus))
        .expect("the thread spawns");
    handle.join().expect("the corpus walk runs");
}

fn corpus_root() -> Option<std::path::PathBuf> {
    match std::env::var("BIODIVINE_CORPUS") {
        Ok(root) => Some(std::path::Path::new(&root).join("ginsim")),
        Err(_) => {
            let message = "BIODIVINE_CORPUS is not set; skipping the GINsim semantics test";
            if std::env::var("GINSIM_REQUIRE").is_ok() {
                panic!("{message}, and GINSIM_REQUIRE is set");
            }
            eprintln!("{message}");
            None
        }
    }
}

fn run(corpus: &Path) {
    let mut counts = Counts::default();
    let mut renamed: Vec<(String, String)> = Vec::new();
    let mut inputs_with_rules: Vec<(String, String)> = Vec::new();
    let mut max_rule_exceptions: Vec<(String, String)> = Vec::new();

    let mut directories: Vec<_> = std::fs::read_dir(corpus)
        .expect("the corpus directory reads")
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.is_dir())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.len() == 3 && name.bytes().all(|b| b.is_ascii_digit()))
        })
        .collect();
    directories.sort();

    for directory in directories {
        let model_id = directory
            .file_name()
            .and_then(|name| name.to_str())
            .expect("the directory has a name")
            .to_string();
        let archives: Vec<_> = std::fs::read_dir(&directory)
            .expect("the model directory reads")
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| path.extension().and_then(|e| e.to_str()) == Some("zginml"))
            .collect();
        assert_eq!(archives.len(), 1, "model {model_id} holds one archive");
        let model = GinsimModel::read_path(&archives[0])
            .unwrap_or_else(|e| panic!("model {model_id} reads: {e:?}"))
            .into_value();
        counts.models += 1;

        // GINsim's own export of the model, when the directory holds one.
        let sbml_path = directory.join("source.multivalued.sbml");
        let export = if sbml_path.exists() {
            let text = std::fs::read_to_string(&sbml_path)
                .unwrap_or_else(|e| panic!("the export of {model_id} reads: {e}"));
            Some(parse_export(&text, &model_id))
        } else {
            None
        };

        let graph = model.graph();
        let mut has_expression = false;
        let mut has_parameters = false;
        for variable in graph.variables() {
            let id = variable.id().to_string();
            let expression = variable.terms();
            let parameters = variable.parameters();
            has_expression |= !expression.is_empty();
            has_parameters |= !parameters.is_empty();
            for term in expression {
                if term.conditions().len() > 1 {
                    counts.multi_expression_levels += 1;
                }
            }

            let has_base_value = variable.base_value().is_some();
            if expression.is_empty() && parameters.is_empty() && !has_base_value {
                // A variable without a rule has no update function to read. A base value is a
                // rule: the implicit entry of the semantics document, which the exports confirm
                // (section 6.3), so such a variable is compared below like any other.
                let error = model
                    .update_function(&id)
                    .expect_err("a variable without a rule fails");
                assert!(
                    error
                        .diagnostics()
                        .iter()
                        .all(|diagnostic| diagnostic.code() == "no-update-rule"),
                    "model {model_id}, variable {id}: {:?}",
                    error.diagnostics()
                );
                continue;
            }

            if variable.is_input() {
                // An input may carry a vestigial rule (an empty expression, a bare parameter
                // entry); the converter treats inputs as inputs and never reads their function,
                // so the test records them and moves on.
                inputs_with_rules.push((model_id.clone(), id.clone()));
                continue;
            }

            let merged = model
                .update_function(&id)
                .unwrap_or_else(|e| panic!("model {model_id}, variable {id} reads: {e:?}"));
            let expression_function = model
                .expression_update_function(&id)
                .expect("the expression function reads");
            let parameter_function = model
                .parameter_update_function(&id)
                .expect("the parameter function reads");
            assert_eq!(
                expression_function.is_some(),
                !expression.is_empty(),
                "model {model_id}, variable {id}: the expression function is there exactly when \
                 the variable has expression rules"
            );
            assert_eq!(
                parameter_function.is_some(),
                !parameters.is_empty() || has_base_value,
                "model {model_id}, variable {id}: the parameter function is there exactly when \
                 the variable has parameter entries or a base value"
            );

            // The disjunction of the levels that hold several expressions: the condition of such
            // a level is an `Or` with one child per expression.
            for term in expression {
                if term.conditions().len() > 1 {
                    let built = merged
                        .terms()
                        .iter()
                        .find(|built| built.level() == term.level())
                        .unwrap_or_else(|| {
                            panic!(
                                "model {model_id}, variable {id}: no term at level {}",
                                term.level()
                            )
                        });
                    assert!(
                        matches!(built.condition(), Condition::Or(children) if children.len() == term.conditions().len()),
                        "model {model_id}, variable {id}: the level {} is not the disjunction of its {} expressions",
                        term.level(),
                        term.conditions().len()
                    );
                }
            }

            let Some(export) = &export else { continue };

            // The species id of the variable in the export.
            let species = export.species_for(&model_id, &id).unwrap_or_else(|| {
                panic!("model {model_id}, variable {id}: the export holds no species for it")
            });
            if species != id {
                // A sanitised id is the export's own spelling rule; only the hand-checked
                // renames of corpus model 195 go on the list.
                let sanitised: String = id
                    .chars()
                    .map(|c| {
                        if c.is_alphanumeric() || c == '_' {
                            c
                        } else {
                            '_'
                        }
                    })
                    .collect();
                if species != sanitised {
                    renamed.push((model_id.clone(), id.clone()));
                }
            }
            // The inverse map for the names the export's math mentions.
            let mut inverse: BTreeMap<String, String> = BTreeMap::new();
            for other in graph.variables() {
                if let Some(species_id) = export.species_for(&model_id, other.id()) {
                    inverse.insert(species_id, other.id().to_string());
                }
            }
            let transition = export.transitions.get(&species).unwrap_or_else(|| {
                panic!(
                    "model {model_id}, variable {id}: the export holds no transition for {species}"
                )
            });

            // The variables the comparison ranges over: the ones the functions and the export
            // mention, the sources of the incoming edges, and the variable itself.
            let mut relevant: BTreeSet<String> = BTreeSet::new();
            for function in [
                &merged,
                expression_function.as_ref().unwrap_or(&merged),
                parameter_function.as_ref().unwrap_or(&merged),
            ] {
                collect_variables(function, &mut relevant);
            }
            for name in export.math_variables(transition) {
                let back = inverse
                    .get(name.as_str())
                    .unwrap_or_else(|| {
                        panic!("model {model_id}, variable {id}: the export mentions `{name}`, which is no variable of the graph")
                    });
                relevant.insert(back.clone());
            }
            for edge in graph.edges() {
                if edge.target() == id {
                    relevant.insert(edge.source().to_string());
                }
            }
            relevant.insert(id.clone());

            let names: Vec<String> = relevant.into_iter().collect();
            let ranges: Vec<Range<u32>> = names
                .iter()
                .map(|name| {
                    let variable = graph
                        .find_variable(name)
                        .unwrap_or_else(|| panic!("model {model_id}: `{name}` is a variable"));
                    0..variable.max_level() + 1
                })
                .collect();
            let total: u64 = ranges
                .iter()
                .map(|range| u64::from(range.end - range.start))
                .product();
            assert!(
                total <= 1_000_000,
                "model {model_id}, variable {id}: the state space has {total} states"
            );

            let is_exception = !expression.is_empty()
                && !parameters.is_empty()
                && (model_id.as_str(), id.as_str()) == MAX_RULE_EXCEPTION;
            let mut differs = false;
            for_each_state(&names, &ranges, |ginml_state| {
                let sbml_state: BTreeMap<String, u32> = ginml_state
                    .iter()
                    .map(|(name, level)| (species_of(export, &model_id, name), *level))
                    .collect();
                let theirs = transition.select(&sbml_state);
                let ours = merged.select(ginml_state);
                if is_exception {
                    // The documented exception: the export follows the parameter table alone.
                    assert_eq!(
                        parameter_function
                            .as_ref()
                            .expect("the exception variable has parameter entries")
                            .select(ginml_state),
                        theirs,
                        "model {model_id}, variable {id}: the exception does not hold at {ginml_state:?}"
                    );
                    differs |= ours != theirs;
                } else {
                    assert_eq!(
                        ours, theirs,
                        "model {model_id}, variable {id}: the function differs from the export at {ginml_state:?}"
                    );
                    // The rule for the variables that carry both encodings: the level-wise
                    // maximum of the two functions.
                    if let (Some(expression), Some(parameter)) =
                        (&expression_function, &parameter_function)
                    {
                        assert_eq!(
                            ours,
                            expression
                                .select(ginml_state)
                                .max(parameter.select(ginml_state)),
                            "model {model_id}, variable {id}: the merged function is not the maximum at {ginml_state:?}"
                        );
                    }
                }
            });
            if is_exception {
                assert!(
                    differs,
                    "model {model_id}, variable {id}: the merged function equals the export after all"
                );
                max_rule_exceptions.push((model_id.clone(), id.clone()));
            }
            counts.compared += 1;
            counts.states += total;
        }

        if has_expression {
            counts.expression_models += 1;
        }
        if has_parameters {
            counts.parameter_models += 1;
        }
        if has_expression && has_parameters {
            counts.both_models += 1;
        }
    }

    assert_eq!(counts.models, 86, "the corpus holds 86 models");
    assert_eq!(
        counts.expression_models, 63,
        "63 models hold expression rules"
    );
    assert_eq!(
        counts.parameter_models, 49,
        "49 models hold parameter entries"
    );
    assert_eq!(counts.both_models, 26, "26 models hold both encodings");
    assert_eq!(
        counts.multi_expression_levels, 56,
        "56 levels hold several expressions"
    );
    assert!(
        counts.compared > 1000,
        "the comparison ran over the corpus: only {} variables",
        counts.compared
    );
    inputs_with_rules.sort();
    assert_eq!(
        inputs_with_rules,
        vec![
            ("027".to_string(), "Nemo".to_string()),
            ("162".to_string(), "Gbb".to_string()),
            ("176".to_string(), "TPO".to_string()),
        ],
        "the inputs that carry a rule"
    );
    renamed.sort();
    assert_eq!(
        renamed,
        vec![
            ("195".to_string(), "CTLA4_out".to_string()),
            ("195".to_string(), "PDCD1_out".to_string()),
        ],
        "the variables the export renames"
    );
    max_rule_exceptions.sort();
    assert_eq!(
        max_rule_exceptions,
        vec![(
            MAX_RULE_EXCEPTION.0.to_string(),
            MAX_RULE_EXCEPTION.1.to_string()
        )],
        "the exceptions to the maximum rule"
    );
    println!(
        "the function tables: {} variables compared with the export over {} states; {} models, {} with \
         expression rules, {} with parameter entries, {} with both; {} multi-expression levels",
        counts.compared,
        counts.states,
        counts.models,
        counts.expression_models,
        counts.parameter_models,
        counts.both_models,
        counts.multi_expression_levels
    );
}

#[derive(Default)]
struct Counts {
    models: usize,
    expression_models: usize,
    parameter_models: usize,
    both_models: usize,
    multi_expression_levels: usize,
    compared: usize,
    states: u64,
}

/// Calls `f` for every state of the ranges, in lexicographic order of the variable names.
fn for_each_state(
    names: &[String],
    ranges: &[Range<u32>],
    mut f: impl FnMut(&BTreeMap<String, u32>),
) {
    fn go(
        names: &[String],
        ranges: &[Range<u32>],
        position: usize,
        state: &mut BTreeMap<String, u32>,
        f: &mut impl FnMut(&BTreeMap<String, u32>),
    ) {
        if position == names.len() {
            f(state);
            return;
        }
        for value in ranges[position].clone() {
            state.insert(names[position].clone(), value);
            go(names, ranges, position + 1, state, f);
        }
    }
    let mut state = BTreeMap::new();
    go(names, ranges, 0, &mut state, &mut f);
}

/// The species id of a graph variable in the export; a variable the export does not know keeps
/// its own id (the comparison would then fail on a missing species, the honest outcome).
fn species_of(export: &Export, model_id: &str, name: &str) -> String {
    export
        .species_for(model_id, name)
        .unwrap_or_else(|| name.to_string())
}

/// Collects the variables a function's conditions mention.
fn collect_variables(function: &UpdateFunction, out: &mut BTreeSet<String>) {
    for term in function.terms() {
        collect(term.condition(), out);
    }
}

fn collect(condition: &Condition, out: &mut BTreeSet<String>) {
    match condition {
        Condition::Comparison { variable, .. } => {
            out.insert(variable.clone());
        }
        Condition::And(children) | Condition::Or(children) => {
            for child in children {
                collect(child, out);
            }
        }
        Condition::Not(inner) => collect(inner, out),
        Condition::True | Condition::False => {}
    }
}

/// GINsim's own SBML export, read far enough to compare functions: the species the document
/// holds and the transition of every species that has one.
struct Export {
    /// Every species id the document holds.
    species_ids: BTreeSet<String>,
    /// The transition of every species that has one, by species id.
    transitions: BTreeMap<String, Transition>,
}

impl Export {
    /// The species id the export gives a graph variable: the id itself, the sanitised id (the
    /// export replaces the characters an SBML id does not allow with underscores), or the
    /// hand-checked rename of corpus model 195.
    fn species_for(&self, model_id: &str, graph_id: &str) -> Option<String> {
        if self.species_ids.contains(graph_id) {
            return Some(graph_id.to_string());
        }
        let sanitised: String = graph_id
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        if self.species_ids.contains(&sanitised) {
            return Some(sanitised);
        }
        RENAMED_SPECIES
            .iter()
            .find(|(model, variable, _)| *model == model_id && *variable == graph_id)
            .map(|(_, _, species)| species.to_string())
    }
}

impl Export {
    /// The species names the transition's math mentions.
    fn math_variables(&self, transition: &Transition) -> Vec<String> {
        let mut out = Vec::new();
        for (_, math) in &transition.terms {
            math_variables(math, &mut out);
        }
        out.sort();
        out.dedup();
        out
    }
}

struct Transition {
    terms: Vec<(u32, Math)>,
    default: u32,
}

impl Transition {
    /// The level the transition selects: the first term whose condition holds, and the default
    /// when none holds (the reading of the SBML-qual specification).
    fn select(&self, state: &BTreeMap<String, u32>) -> u32 {
        for (level, math) in &self.terms {
            if eval_math(math, state) == 1 {
                return *level;
            }
        }
        self.default
    }
}

/// The math of an export term: the operators the exports use (`and`, `or`, `eq`, `geq`, `leq`),
/// species references and integers.
enum Math {
    Var(String),
    Num(u32),
    Op(&'static str, Vec<Math>),
}

fn eval_math(math: &Math, state: &BTreeMap<String, u32>) -> u32 {
    match math {
        Math::Num(number) => *number,
        Math::Var(name) => *state.get(name).unwrap_or_else(|| {
            panic!("the export mentions `{name}`, which the state does not hold")
        }),
        Math::Op(operator, children) => {
            let values: Vec<u32> = children
                .iter()
                .map(|child| eval_math(child, state))
                .collect();
            match *operator {
                "and" => u32::from(values.iter().all(|value| *value == 1)),
                "or" => u32::from(values.contains(&1)),
                "eq" => u32::from(values[0] == values[1]),
                "geq" => u32::from(values[0] >= values[1]),
                "leq" => u32::from(values[0] <= values[1]),
                other => panic!("the export uses the operator `{other}`"),
            }
        }
    }
}

fn math_variables(math: &Math, out: &mut Vec<String>) {
    match math {
        Math::Var(name) => out.push(name.clone()),
        Math::Op(_, children) => {
            for child in children {
                math_variables(child, out);
            }
        }
        Math::Num(_) => {}
    }
}

/// Reads the export: the species the document holds and the transitions.
fn parse_export(text: &str, model_id: &str) -> Export {
    let document = biodivine_lib_xml_dom::Document::parse_string(text)
        .unwrap_or_else(|e| panic!("the export of {model_id} is well-formed: {e}"));
    let root = document.root().expect("the export has a root");
    let mut species_ids: BTreeSet<String> = BTreeSet::new();
    let mut transitions: BTreeMap<String, Transition> = BTreeMap::new();
    collect_species_ids(&root, &mut species_ids);
    collect_transitions(&root, &mut transitions, model_id);
    Export {
        species_ids,
        transitions,
    }
}

fn collect_species_ids(element: &biodivine_lib_xml_dom::Element, ids: &mut BTreeSet<String>) {
    if element.local_name() == "qualitativeSpecies"
        && let Some(id) = attribute(element, "id")
    {
        ids.insert(id);
    }
    for child in element.child_elements() {
        collect_species_ids(&child, ids);
    }
}

fn collect_transitions(
    element: &biodivine_lib_xml_dom::Element,
    transitions: &mut BTreeMap<String, Transition>,
    model_id: &str,
) {
    if element.local_name() == "transition"
        && let Some((species, transition)) = parse_transition(element, model_id)
    {
        transitions.insert(species, transition);
    }
    for child in element.child_elements() {
        collect_transitions(&child, transitions, model_id);
    }
}

fn parse_transition(
    element: &biodivine_lib_xml_dom::Element,
    _model_id: &str,
) -> Option<(String, Transition)> {
    let mut output = None;
    let mut terms = Vec::new();
    let mut default = 0;
    for child in element.child_elements() {
        match child.local_name().to_string().as_str() {
            "listOfOutputs" => {
                for output_element in child.child_elements() {
                    if output_element.local_name() == "output" {
                        output = attribute(&output_element, "qualitativeSpecies");
                    }
                }
            }
            "listOfFunctionTerms" => {
                for term_element in child.child_elements() {
                    let term_name = term_element.local_name().to_string();
                    let level = attribute(&term_element, "resultLevel")
                        .and_then(|level| level.parse::<u32>().ok())
                        .expect("a result level");
                    match term_name.as_str() {
                        "functionTerm" => {
                            for math_element in term_element.child_elements() {
                                if math_element.local_name() == "math" {
                                    // The math element holds the expression itself.
                                    let children = math_element.child_elements();
                                    let Some(root) = children.first() else {
                                        panic!("an empty `<math>` element");
                                    };
                                    let math = parse_math(root)?;
                                    terms.push((level, math));
                                }
                            }
                        }
                        "defaultTerm" => default = level,
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    Some((output?, Transition { terms, default }))
}

fn parse_math(element: &biodivine_lib_xml_dom::Element) -> Option<Math> {
    let name = element.local_name().to_string();
    match name.as_str() {
        "ci" => Some(Math::Var(element.text_content().trim().to_string())),
        "cn" => Some(Math::Num(
            element
                .text_content()
                .trim()
                .parse::<u32>()
                .expect("an integer level"),
        )),
        "apply" => {
            let mut children = element.child_elements();
            if children.is_empty() {
                panic!("an empty `<apply>` element");
            }
            let operator = children.remove(0);
            let operator_name = operator.local_name().to_string();
            let operator: &'static str = match operator_name.as_str() {
                "and" => "and",
                "or" => "or",
                "eq" => "eq",
                "geq" => "geq",
                "leq" => "leq",
                other => panic!("the export uses the operator `{other}`"),
            };
            let mut arguments = Vec::with_capacity(children.len());
            for child in &children {
                arguments.push(parse_math(child).expect("an operand of the expression"));
            }
            Some(Math::Op(operator, arguments))
        }
        _ => panic!("the export holds the unexpected math element `<{name}>`"),
    }
}

fn attribute(element: &biodivine_lib_xml_dom::Element, local: &str) -> Option<String> {
    element
        .attributes()
        .iter()
        .find(|(name, _)| name.local_name_str() == local)
        .map(|(_, value)| value.as_str().to_string())
}
