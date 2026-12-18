//! The randomized test: for small generated models, the derived Boolean function of every node
//! equals a direct evaluation of the rates in every state.
//!
//! Every model is generated here — nodes, attributes, parameters — as a tree the test holds,
//! rendered to `.bnd` text and evaluated by the test's own evaluation of the same tree
//! (`tests/common/mod.rs`, written from the reference grammars and the reference engine's
//! expression classes). The crate derives the functions; the test computes, for every node and
//! every one of the 2^n states of the network, the next state the rates denote:
//!
//! ```text
//! next(x) = (!x & rate_up > 0) | (x & !(rate_down > 0))
//! ```
//!
//! with the engine's fallbacks — a missing rate reads the `logic` attribute (`(L != 0) ? 1 : 0`
//! upward, `(L != 0) ? 0 : 1` downward), a missing logic gives the rate 0 — and compares. The
//! two evaluation paths share no code, so a bug in the crate cannot hide behind this test.
//!
//! The generator is a fixed-seed xorshift, so every run is deterministic and a failure is
//! always reproducible; no external property-testing crate is needed.

mod common;

use std::collections::HashMap;

use biodivine_lib_io_maboss::{
    BndModel, DerivationOptions, DynamicsSource, LogicComparison, ParameterValues,
};
use common::{GeneratedNode, Rng, Tree, eval_core, flag};

/// The number of generated models checked.
const MODELS: usize = 200;

/// The number of states one model ranges over at most (4 nodes).
const MAX_NODES: usize = 4;

#[test]
fn the_derived_functions_match_a_direct_evaluation_of_the_rates_in_every_state() {
    let mut rng = Rng::new(0x5EED_2026);
    for round in 0..MODELS {
        let model = random_model(&mut rng);
        check_model(&model, round);
    }
}

/// One generated model: the `.bnd` text, the nodes with their trees, the parameter values.
struct Model {
    bnd: String,
    nodes: Vec<GeneratedNode>,
    params: Vec<(String, f64)>,
}

/// Generates one small model: two to four nodes, two or three parameters, every shape the
/// derivation knows — both rates, one rate, logic alone, neither, a custom attribute the rates
/// read with an alias.
fn random_model(rng: &mut Rng) -> Model {
    let node_count = 2 + rng.below(MAX_NODES - 1);
    let param_count = 2 + rng.below(2);
    let names: Vec<String> = (0..node_count).map(|index| format!("x{index}")).collect();
    let params: Vec<String> = (0..param_count).map(|index| format!("p{index}")).collect();
    let values: Vec<(String, f64)> = params
        .iter()
        .map(|name| (name.clone(), rng.number(0.1, 5.0)))
        .collect();

    let nodes: Vec<GeneratedNode> = names
        .iter()
        .map(|name| random_node(rng, name, &names, &params))
        .collect();

    let mut bnd = String::new();
    for node in &nodes {
        bnd.push_str(&node.to_bnd());
    }
    Model {
        bnd,
        nodes,
        params: values,
    }
}

/// Generates one node: its shape decides the attributes.
fn random_node(rng: &mut Rng, name: &str, names: &[String], params: &[String]) -> GeneratedNode {
    match rng.below(10) {
        // Both rates, with or without a logic attribute.
        0..=4 => {
            let mut attributes = vec![
                ("rate_up".to_owned(), random_tree(rng, names, params, 3)),
                ("rate_down".to_owned(), random_tree(rng, names, params, 3)),
            ];
            if rng.below(2) == 0 {
                attributes.push(("logic".to_owned(), random_tree(rng, names, params, 3)));
            }
            GeneratedNode {
                name: name.to_owned(),
                attributes,
                shorthand: false,
            }
        }
        // One rate and a logic: the other rate is the engine's fallback.
        5..=6 => {
            let rate = if rng.below(2) == 0 {
                "rate_up"
            } else {
                "rate_down"
            };
            let mut attributes = vec![("logic".to_owned(), random_tree(rng, names, params, 3))];
            attributes.insert(0, (rate.to_owned(), random_tree(rng, names, params, 3)));
            GeneratedNode {
                name: name.to_owned(),
                attributes,
                shorthand: false,
            }
        }
        // Logic alone: the dynamics are the logic, as the engine's fallback makes them.
        7 => GeneratedNode {
            name: name.to_owned(),
            attributes: vec![("logic".to_owned(), random_tree(rng, names, params, 3))],
            shorthand: false,
        },
        // Logic alone, written compactly.
        8 => GeneratedNode {
            name: name.to_owned(),
            attributes: vec![("logic".to_owned(), random_tree(rng, names, params, 3))],
            shorthand: true,
        },
        // A custom attribute the rates read with an alias, and no `logic` attribute: the
        // reference's `Mdm2N` case (`logic_p53`, read with `@logic_p53`).
        9 => {
            let mut attributes = vec![("logic_x".to_owned(), random_tree(rng, names, params, 2))];
            let gated = Tree::Cond(
                Box::new(Tree::Alias("logic_x".to_owned())),
                Box::new(random_tree(rng, names, params, 2)),
                Box::new(Tree::Num(0.0)),
            );
            attributes.push(("rate_up".to_owned(), gated));
            attributes.push(("rate_down".to_owned(), random_tree(rng, names, params, 2)));
            GeneratedNode {
                name: name.to_owned(),
                attributes,
                shorthand: false,
            }
        }
        // Neither: the node never changes.
        _ => GeneratedNode {
            name: name.to_owned(),
            attributes: vec![],
            shorthand: false,
        },
    }
}

/// Generates a random expression of depth at most `depth`: names of nodes, parameters, numbers
/// and every operator of the format. The division takes a nonzero literal divisor, so every
/// generated rate evaluates to a finite number in every state and the models are decidable by
/// construction.
fn random_tree(rng: &mut Rng, names: &[String], params: &[String], depth: usize) -> Tree {
    let leaf = |rng: &mut Rng| -> Tree {
        match rng.below(3) {
            0 => Tree::Node(
                names
                    .get(rng.below(names.len()))
                    .expect("below the length")
                    .clone(),
            ),
            1 => Tree::Param(
                params
                    .get(rng.below(params.len()))
                    .expect("below the length")
                    .clone(),
            ),
            _ => Tree::Num(match rng.below(5) {
                0 => 0.0,
                1 => 0.5,
                2 => 1.0,
                3 => 2.0,
                _ => 3.0,
            }),
        }
    };
    if depth == 0 {
        return leaf(rng);
    }
    let child = |rng: &mut Rng| random_tree(rng, names, params, depth - 1);
    match rng.below(14) {
        0..=3 => leaf(rng),
        4 => Tree::Not(Box::new(child(rng))),
        5 => Tree::And(Box::new(child(rng)), Box::new(child(rng))),
        6 => Tree::Or(Box::new(child(rng)), Box::new(child(rng))),
        7 => Tree::Xor(Box::new(child(rng)), Box::new(child(rng))),
        8 => Tree::Add(Box::new(child(rng)), Box::new(child(rng))),
        9 => Tree::Sub(Box::new(child(rng)), Box::new(child(rng))),
        10 => Tree::Mul(Box::new(child(rng)), Box::new(child(rng))),
        11 => Tree::Div(
            Box::new(child(rng)),
            Box::new(Tree::Num(match rng.below(3) {
                0 => 0.5,
                1 => 1.0,
                _ => 2.0,
            })),
        ),
        12 => {
            let op = match rng.below(6) {
                0 => Comparison::Lt,
                1 => Comparison::Gt,
                2 => Comparison::Le,
                3 => Comparison::Ge,
                4 => Comparison::Eq,
                _ => Comparison::Ne,
            };
            op.tree(child(rng), child(rng))
        }
        _ => Tree::Cond(
            Box::new(child(rng)),
            Box::new(child(rng)),
            Box::new(child(rng)),
        ),
    }
}

/// The six comparisons, kept apart so the generator stays readable.
enum Comparison {
    Lt,
    Gt,
    Le,
    Ge,
    Eq,
    Ne,
}

impl Comparison {
    fn tree(self, left: Tree, right: Tree) -> Tree {
        match self {
            Comparison::Lt => Tree::Lt(Box::new(left), Box::new(right)),
            Comparison::Gt => Tree::Gt(Box::new(left), Box::new(right)),
            Comparison::Le => Tree::Le(Box::new(left), Box::new(right)),
            Comparison::Ge => Tree::Ge(Box::new(left), Box::new(right)),
            Comparison::Eq => Tree::Eq(Box::new(left), Box::new(right)),
            Comparison::Ne => Tree::Ne(Box::new(left), Box::new(right)),
        }
    }
}

/// Checks one generated model: every derived function equals the direct evaluation of the
/// rates in every state, and the comparison with the `logic` attribute says what the two
/// functions do over the same states.
fn check_model(model: &Model, round: usize) {
    let bnd = BndModel::parse(&model.bnd)
        .unwrap_or_else(|error| {
            panic!(
                "round {round}: the generated file parses: {error}\n{}",
                model.bnd
            )
        })
        .into_value();

    let mut values = ParameterValues::new();
    for (name, value) in &model.params {
        values.insert(name.clone(), *value);
    }
    let params: HashMap<String, f64> = model.params.iter().cloned().collect();
    let derivation = bnd
        .derive_functions(&values, &DerivationOptions::new())
        .unwrap_or_else(|error| {
            panic!(
                "round {round}: the derivation succeeds: {error}\n{}",
                model.bnd
            )
        });

    let names: Vec<&str> = model.nodes.iter().map(|node| node.name.as_str()).collect();
    assert_eq!(
        derivation.nodes().len(),
        model.nodes.len(),
        "round {round}: one derived node per declared node\n{}",
        model.bnd
    );

    let state_count = 1usize << names.len();
    for (derived, generated) in derivation.nodes().iter().zip(&model.nodes) {
        assert_eq!(derived.name(), generated.name.as_str(), "round {round}");

        // The source of the dynamics, from the shape the generator gave.
        let expected_source = if generated.attribute("rate_up").is_some()
            || generated.attribute("rate_down").is_some()
        {
            DynamicsSource::Rates
        } else if generated.attribute("logic").is_some() {
            DynamicsSource::Logic
        } else {
            DynamicsSource::Neither
        };
        assert_eq!(
            derived.source(),
            expected_source,
            "round {round}: the source of `{}`\n{}",
            generated.name,
            model.bnd
        );

        // The resolution of an alias: the attributes of the node itself.
        let resolve = |alias: &str| -> Option<&Tree> { generated.attribute(alias) };

        // Every state of the network.
        let mut agrees = true;
        let mut has_logic = false;
        for step in 0..state_count {
            let state: HashMap<String, bool> = names
                .iter()
                .enumerate()
                .map(|(at, name)| ((*name).to_owned(), (step >> at) & 1 == 1))
                .collect();
            // The rates the engine evaluates: the attribute, or the logic fallback, or 0.
            let up = rate_value(
                generated.attribute("rate_up"),
                generated.attribute("rate_down"),
                generated.attribute("logic"),
                true,
                &state,
                &params,
                &resolve,
            );
            let down = rate_value(
                generated.attribute("rate_up"),
                generated.attribute("rate_down"),
                generated.attribute("logic"),
                false,
                &state,
                &params,
                &resolve,
            );

            // The next state the rates denote: up fires when the rate is greater than zero.
            let x = state[generated.name.as_str()];
            let expected = if x { down <= 0.0 } else { up > 0.0 };

            let resolve_leaf = |leaf: &str| -> Option<f64> {
                names
                    .iter()
                    .position(|name| *name == leaf)
                    .map(|at| flag(state[names[at]]))
            };
            let derived_value = eval_core(derived.function(), &resolve_leaf);
            assert_eq!(
                derived_value != 0.0,
                expected,
                "round {round}: `{}` in the state {state:?}\n{}",
                generated.name,
                model.bnd
            );

            // The comparison with the `logic` attribute.
            if let Some(logic) = generated.attribute("logic") {
                has_logic = true;
                let logic_value = logic.eval(&state, &params, &resolve);
                if (logic_value != 0.0) != expected {
                    agrees = false;
                }
            }
        }

        let expected_comparison = if !has_logic {
            LogicComparison::Absent
        } else if agrees {
            LogicComparison::Agrees
        } else {
            LogicComparison::Disagrees
        };
        assert_eq!(
            derived.logic_comparison(),
            expected_comparison,
            "round {round}: the comparison of `{}`\n{}",
            generated.name,
            model.bnd
        );
    }
}

/// The value of one effective rate of a node in a state: the rate attribute when the file
/// writes one, the engine's fallback on the logic attribute (`(L != 0) ? 1 : 0` upward,
/// `(L != 0) ? 0 : 1` downward) when it does not, and 0 when there is no logic either.
fn rate_value<'t>(
    rate_up: Option<&Tree>,
    rate_down: Option<&Tree>,
    logic: Option<&Tree>,
    upward: bool,
    state: &HashMap<String, bool>,
    params: &HashMap<String, f64>,
    resolve: &dyn Fn(&str) -> Option<&'t Tree>,
) -> f64 {
    if let Some(rate) = if upward { rate_up } else { rate_down } {
        return rate.eval(state, params, resolve);
    }
    if let Some(logic) = logic {
        let value = logic.eval(state, params, resolve);
        return if value != 0.0 {
            if upward { 1.0 } else { 0.0 }
        } else if upward {
            0.0
        } else {
            1.0
        };
    }
    0.0
}
