//! S4 — the rates define the dynamics, not the `logic` attribute.
//!
//! The model is the reference repository's own `p53_Mdm2.bnd`
//! (`engine/examples/p53_Mdm2.bnd`, MaBoSS, BSD-3-Clause, commit 375ffadb; the verbatim copy
//! lives in `test-inputs/` with its origin recorded). Its node `p53` has
//!
//! ```text
//! logic = NOT Mdm2N;
//! rate_up = @logic ? 1.0 : 0.0 ;
//! rate_down = ((NOT @logic) AND NOT p53_h) ? 1.0 : 0.0 ;
//! ```
//!
//! — the `logic` attribute says the node follows `Mdm2N` alone, but its `rate_down` also
//! requires `NOT p53_h`: while `p53` is true, `p53_h` is true and `Mdm2N` is true, the logic
//! says the node falls and the rate says it stays (`rate_down` is 0). Converting the `logic`
//! attribute would give a different model. The derivation here must follow the rates, and the
//! disagreement must be report data, not an error and not a silent choice.
//!
//! The model also carries the custom-attribute case the brief names: `Mdm2N` has no `logic`
//! attribute at all — it has `logic_p53` — and its rates read it with the alias `@logic_p53`;
//! a node without a `logic` attribute must not fail the derivation for want of one.

mod common;

use biodivine_lib_io_core::Expression;
use biodivine_lib_io_maboss::{
    DerivationOptions, DynamicsSource, LogicComparison, MaBoSSModel, ParameterValues,
};
use common::{eval_core, flag};

/// The fixture: the reference model and its run configuration, verbatim.
fn fixture() -> MaBoSSModel {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/test-inputs");
    let bnd = std::fs::read_to_string(format!("{root}/p53_Mdm2.bnd")).expect("the fixture reads");
    let cfg =
        std::fs::read_to_string(format!("{root}/p53_Mdm2_runcfg.cfg")).expect("the fixture reads");
    MaBoSSModel::read_parts([
        ("p53_Mdm2.bnd".to_owned(), bnd),
        ("p53_Mdm2_runcfg.cfg".to_owned(), cfg),
    ])
    .expect("the reference model parses")
    .into_value()
}

/// The node names of the derivation, in the order the file declares them.
fn node_names(derivation: &biodivine_lib_io_maboss::Derivation) -> Vec<String> {
    derivation
        .nodes()
        .iter()
        .map(|node| node.name().to_owned())
        .collect()
}

#[test]
fn test_s4_the_derived_function_follows_the_rates_and_reports_the_disagreement() {
    let model = fixture();
    let values = ParameterValues::from_config(model.configs()[0].config()).expect("the values");
    assert_eq!(values.find("case_a"), Some(1.0));
    assert_eq!(values.find("KMn"), Some(0.0));
    assert_eq!(values.find("KMn_pMC"), Some(1.0));

    let derivation = model
        .network()
        .derive_functions(&values, &DerivationOptions::new())
        .expect("the derivation");

    // The dynamics come from the rates; the `logic` attribute is report data.
    let p53 = derivation.find("p53").expect("the node");
    assert_eq!(p53.source(), DynamicsSource::Rates);
    assert_eq!(
        p53.logic_comparison(),
        LogicComparison::Disagrees,
        "the logic of `p53` disagrees with its rates: rate_down requires NOT p53_h"
    );

    let nodes = node_names(&derivation);
    let position = nodes
        .iter()
        .position(|name| name == "p53")
        .expect("the node");

    // The disagreement, state by state: with `p53`, `p53_h` and `Mdm2N` true, the logic says
    // the node falls and the rates say it stays. The derived function follows the rates.
    let bits = [true, true, false, true]; // p53, p53_h, Mdm2C, Mdm2N in declaration order
    let state = |leaf: &str| -> Option<f64> {
        nodes
            .iter()
            .position(|name| name == leaf)
            .map(|at| flag(bits[at]))
    };
    let derived = eval_core(p53.function(), &state);
    assert_eq!(derived, 1.0, "the rates keep `p53` true in this state");

    // The logic attribute of the same node, evaluated over the same state: the opposite. Its
    // `@logic` alias, if it held one, is the attribute itself.
    let logic = p53.logic().expect("the node has a logic attribute");
    let resolve_logic = |leaf: &str| -> Option<f64> {
        if leaf == "@logic" {
            Some(eval_core(logic, &state))
        } else {
            state(leaf)
        }
    };
    let declared = eval_core(logic, &resolve_logic);
    assert_eq!(declared, 0.0, "the logic says the node falls in this state");
    assert_ne!(
        derived, declared,
        "converting the logic would give a different model"
    );

    // The derived function equals the rate formula in every state: a node that is false
    // becomes true when its upward rate can fire, and a node that is true stays true while its
    // downward rate cannot — the rates of the file, evaluated directly.
    let rates_up = expression(&model, "p53", "rate_up");
    let rates_down = expression(&model, "p53", "rate_down");
    for step in 0..16usize {
        let bits: Vec<bool> = nodes
            .iter()
            .enumerate()
            .map(|(at, _)| (step >> at) & 1 == 1)
            .collect();
        let resolve = |leaf: &str| -> Option<f64> {
            if let Some(parameter) = leaf.strip_prefix('$') {
                return values.find(parameter);
            }
            if let Some(alias) = leaf.strip_prefix('@') {
                let attribute = model
                    .network()
                    .find_node("p53")?
                    .attribute(alias)?
                    .value()
                    .as_expression()?;
                return Some(eval_core(attribute, &|inner: &str| {
                    if let Some(parameter) = inner.strip_prefix('$') {
                        return values.find(parameter);
                    }
                    nodes
                        .iter()
                        .position(|name| name == inner)
                        .map(|at| flag(bits[at]))
                }));
            }
            nodes
                .iter()
                .position(|name| name == leaf)
                .map(|at| flag(bits[at]))
        };
        let up = eval_core(rates_up, &resolve);
        let down = eval_core(rates_down, &resolve);
        let expected = if bits[position] {
            down <= 0.0
        } else {
            up > 0.0
        };
        let resolve_fn = |leaf: &str| -> Option<f64> {
            nodes
                .iter()
                .position(|name| name == leaf)
                .map(|at| flag(bits[at]))
        };
        let derived = eval_core(p53.function(), &resolve_fn);
        assert_eq!(
            derived != 0.0,
            expected,
            "the derived function follows the rates in the state {bits:?}"
        );
    }
}

#[test]
fn test_s4_a_node_without_a_logic_attribute_is_not_an_error() {
    let model = fixture();
    let values = ParameterValues::from_config(model.configs()[0].config()).expect("the values");
    let derivation = model
        .network()
        .derive_functions(&values, &DerivationOptions::new())
        .expect("the derivation");

    // `Mdm2N` has `logic_p53`, not `logic`; its rates read the custom attribute with the
    // alias `@logic_p53`. No `logic` attribute: nothing to compare, nothing missing.
    let mdm2n = derivation.find("Mdm2N").expect("the node");
    assert_eq!(mdm2n.source(), DynamicsSource::Rates);
    assert_eq!(mdm2n.logic(), None);
    assert_eq!(mdm2n.logic_comparison(), LogicComparison::Absent);

    // Its rates mention the alias; the derived function holds no alias and is Boolean in
    // every state — the custom attribute was resolved.
    let nodes = node_names(&derivation);
    for step in 0..16usize {
        let bits: Vec<bool> = nodes
            .iter()
            .enumerate()
            .map(|(at, _)| (step >> at) & 1 == 1)
            .collect();
        let resolve = |leaf: &str| -> Option<f64> {
            nodes
                .iter()
                .position(|name| name == leaf)
                .map(|at| flag(bits[at]))
        };
        let value = eval_core(mdm2n.function(), &resolve);
        assert!(value == 0.0 || value == 1.0, "the function is Boolean");
    }
}

/// The expression the file writes for the attribute `name` of the node `node`.
fn expression<'a>(model: &'a MaBoSSModel, node: &str, name: &str) -> &'a Expression {
    model
        .network()
        .find_node(node)
        .expect("the node")
        .attribute(name)
        .expect("the attribute")
        .value()
        .as_expression()
        .expect("the expression")
}
