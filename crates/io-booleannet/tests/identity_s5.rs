//! Trap S5: the inputs of a model.
//!
//! `.aeon` leaves an input without a function; BooleanNet files write the input `x` as the rule
//! `x* = x`, the rule that leaves `x` unchanged. This crate parses that rule into the identity
//! function and keeps the marker `*` meaningful: `x = x` is a different statement (an
//! initial-value statement, which must end in a literal) and is not an identity.

use biodivine_lib_io_booleannet::BooleannetModel;
use biodivine_lib_io_core::Expression;

fn name(s: &str) -> biodivine_lib_io_booleannet::VariableName {
    s.parse().expect("a valid name")
}

#[test]
fn test_s5_an_input_written_as_an_identity_rule() {
    let input = "x* = x\n";
    let model = BooleannetModel::parse(input).expect("valid").into_value();
    let rule = model.rules().next().expect("one rule");
    assert_eq!(rule.target().as_str(), "x");
    assert!(
        matches!(&rule.function(), Expression::Identifier { name, .. } if name == "x"),
        "the function is the identity: {:?}",
        rule.function()
    );
    // The identity rule makes `x` a variable of the model, like any other target.
    let names: Vec<_> = model.variables().map(|v| v.as_str().to_owned()).collect();
    assert_eq!(names, ["x"]);
    assert_eq!(model.to_string(), input);
}

#[test]
fn test_s5_the_identity_of_a_corpus_model() {
    // Model 254 of the corpus writes its Booleanised inputs this way.
    let input = "v_v9_TGFBeta_b1* = False or v_v9_TGFBeta_b2\nv_v9_TGFBeta_b2* = v_v9_TGFBeta_b2\n";
    let model = BooleannetModel::parse(input).expect("valid").into_value();
    assert_eq!(
        model.rules_for(&name("v_v9_TGFBeta_b2")).count(),
        1,
        "the identity rule of the second variable"
    );
    assert_eq!(model.to_string(), input);
}

#[test]
fn test_s5_the_marker_distinguishes_the_rule_from_the_initial_statement() {
    // `x* = x` is the identity rule; `x = x` is not an initial value (which must be `True`,
    // `False` or `Random`) and is an error, not a silent conversion.
    assert!(BooleannetModel::parse("x* = x\n").is_ok());
    let error = BooleannetModel::parse("x = x\n").expect_err("not a model");
    assert_eq!(error.first().code(), "invalid-initial-value");
}

#[test]
fn test_s5_inputs_of_a_two_gene_file() {
    // The shape a converter writes for a model with inputs: the inputs keep their identity
    // rules, the other variables are regulated.
    let input = "u* = u\nv* = u and v\n";
    let model = BooleannetModel::parse(input).expect("valid").into_value();
    let names: Vec<_> = model.variables().map(|v| v.as_str().to_owned()).collect();
    assert_eq!(names, ["u", "v"]);
    let again = BooleannetModel::parse(&model.to_string())
        .expect("still valid")
        .into_value();
    assert_eq!(again, model);
}
