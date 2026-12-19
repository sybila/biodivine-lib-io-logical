//! Editing an existing model in place: attributes of a node, elements of the network, and the
//! network of the whole model.

use std::str::FromStr;

use biodivine_lib_io_core::parse_expression;
use biodivine_lib_io_maboss::{
    Attribute, BndModel, Element, MaBoSSModel, ModelError, NodeItem, dialect,
};

fn expr(text: &str) -> biodivine_lib_io_core::Expression {
    parse_expression(&dialect(), text)
        .expect("valid")
        .into_value()
}

const NETWORK: &str =
    "node a { rate_up = 1; rate_down = 0; }\nnode b { rate_up = 0; rate_down = 1; }\n";

#[test]
fn set_attribute_replaces_in_place_and_round_trips() {
    let mut model = BndModel::from_str(NETWORK).expect("valid");
    let b = model.node_mut("b").expect("b");
    b.set_attribute(Attribute::expression("rate_up", expr("a")));
    // The replaced attribute keeps the position of the first `rate_up`; no duplicate.
    let written = model.to_string();
    assert!(written.contains("rate_up = a"), "{written}");
    assert!(!written.contains("rate_up = a; rate_up"), "{written}");
    assert_eq!(BndModel::from_str(&written).expect("valid"), model);
    // The derivation now sees the edit.
    let b = model.find_node("b").expect("b");
    assert_eq!(
        b.attribute("rate_up")
            .expect("attribute")
            .value()
            .as_expression(),
        Some(&expr("a"))
    );
    // Setting an attribute the node does not hold appends it.
    model
        .node_mut("b")
        .expect("b")
        .set_attribute(Attribute::expression("color", expr("1")));
    assert!(
        model
            .find_node("b")
            .expect("b")
            .attribute("color")
            .is_some()
    );
}

#[test]
fn add_attribute_still_appends_and_the_first_wins_on_reading() {
    // The documented behaviour of `add_attribute` (the trap `set_attribute` exists for).
    let mut model = BndModel::from_str(NETWORK).expect("valid");
    model
        .node_mut("b")
        .expect("b")
        .add_attribute(Attribute::expression("rate_up", expr("1")));
    let written = model.to_string();
    let again = BndModel::from_str(&written).expect("valid");
    assert_eq!(again, model);
    // The reader keeps the first: the duplicate is visible in the file, not silently merged.
    assert_eq!(
        again
            .find_node("b")
            .expect("b")
            .attribute("rate_up")
            .expect("a")
            .value()
            .as_expression(),
        Some(&expr("0"))
    );
}

#[test]
fn remove_item_and_element_report_out_of_range() {
    let mut model = BndModel::from_str(NETWORK).expect("valid");
    let item = model
        .node_mut("a")
        .expect("a")
        .remove_item(0)
        .expect("the declaration holds items");
    assert!(matches!(item, NodeItem::Attribute(_)));
    let element = model.remove_element(0).expect("the network holds elements");
    assert!(matches!(element, Element::Node(_)));
    model.remove_element(0).expect("one node left");
    assert!(matches!(
        model.remove_element(0),
        Err(ModelError::IndexOutOfRange { index: 0, len: 0 })
    ));
    let again = BndModel::from_str(&model.to_string()).expect("valid");
    assert_eq!(again, model);
}

#[test]
fn set_network_replaces_the_whole_network() {
    let mut model = MaBoSSModel::from_str(NETWORK).expect("valid");
    let replacement =
        BndModel::from_str("node c { rate_up = 1; rate_down = 0; }\n").expect("valid");
    model.set_network(replacement.clone());
    assert_eq!(model.network(), &replacement);
    let again = MaBoSSModel::from_str(&model.network().to_string()).expect("valid");
    assert_eq!(again.network(), model.network());
}
