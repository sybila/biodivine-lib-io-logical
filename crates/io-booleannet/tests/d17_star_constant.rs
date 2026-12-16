//! Defect D17: `A* = 1` is outside the grammar of the format and gives a warning, not silent
//! acceptance.
//!
//! The grammar of the format has numbers only inside the simulation triplet
//! `(concentration, decay, threshold)`; a bare number in an update function was accepted by the
//! older readers without a word. This crate parses it, keeps it as a constant, and warns.

use biodivine_lib_io_booleannet::BooleannetModel;
use biodivine_lib_io_core::Expression;

#[test]
fn test_d17_a_bare_number_in_a_rule_warns_and_is_kept() {
    let parsed = BooleannetModel::parse("A* = 1\n").expect("parses with a warning");
    assert_eq!(parsed.warnings().len(), 1);
    assert_eq!(parsed.warnings()[0].code(), "number-outside-grammar");
    assert_eq!(parsed.warnings()[0].position().line(), 1);
    assert_eq!(parsed.warnings()[0].position().column(), 6); // the `1`, the sixth character
    let model = parsed.into_value();
    let rule = model.rules().next().expect("one rule");
    assert!(
        matches!(&rule.function(), Expression::Literal { text, .. } if text == "1"),
        "the number is kept as a constant: {:?}",
        rule.function()
    );
    // The warning does not break the round trip.
    let again = BooleannetModel::parse(&model.to_string())
        .expect("still valid")
        .into_value();
    assert_eq!(again, model);
}

#[test]
fn test_d17_numbers_of_every_shape_warn() {
    // `12.` and `12.5` are numbers of the reference grammar; `+-2` is an identifier (the
    // identifier rule of the reference lexer comes first), so it needs no warning.
    let parsed =
        BooleannetModel::parse("A* = 12.\nB* = 12.5\nC* = +-2\n").expect("parses with warnings");
    assert_eq!(parsed.warnings().len(), 2);
    let model = parsed.into_value();
    assert_eq!(model.rules().count(), 3);
    // `+-2` is a name, so it is an identifier reference, kept as written.
    let c_rule = model.rules().nth(2).expect("three rules");
    assert!(
        matches!(&c_rule.function(), Expression::Identifier { name, .. } if name == "+-2"),
        "{:?}",
        c_rule.function()
    );
}

#[test]
fn test_d17_the_simulation_triplet_is_refused() {
    // `(1, 2, 3)` is the PLDE triplet: outside what this crate supports. In an update
    // function it has its own code; in an initial-value statement the initial-value parser
    // reports the stray `(` first.
    let error = BooleannetModel::parse("F = (1, 2, 3)\n").expect_err("not a model");
    assert_eq!(error.first().code(), "invalid-initial-value");
    let error = BooleannetModel::parse("A* = (1, 2, 3)\n").expect_err("not a model");
    assert_eq!(error.first().code(), "plde-triplet");
    assert!(error.first().message().contains("PLDE"));
    let error = BooleannetModel::parse("A* = (1.5, 2., 3)\n").expect_err("not a model");
    assert_eq!(error.first().code(), "plde-triplet");
}

#[test]
fn test_d17_a_number_is_not_an_initial_value() {
    // The warning is about update functions; an initial value must be a literal.
    let error = BooleannetModel::parse("A = 1\n").expect_err("not a model");
    assert_eq!(error.first().code(), "invalid-initial-value");
}

#[test]
fn test_d17_from_str_drops_the_warning() {
    // `FromStr` parses without the warnings, as everywhere in this workspace.
    let model: BooleannetModel = "A* = 1\n".parse().expect("valid");
    assert_eq!(model.rules().count(), 1);
}
