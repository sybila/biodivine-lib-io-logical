//! The multi-valued-to-Boolean encoding wired into the three Boolean converters: the default
//! refuses a multi-valued model with `multi-level-variable`, `Dynamics::Allow` applies the
//! encoding and reports it, bit names go through the target's renaming machinery, Boolean models
//! convert unchanged, and a multi-valued model that goes through a format and comes back equals
//! the encoding (compared as BDDs).
//!
//! The tests need all three format converters, so they compile to nothing when any of their
//! features is off.

#![cfg(all(feature = "aeon", feature = "bnet", feature = "booleannet"))]

mod common;

use biodivine_lib_io_aeon::AeonModel;
use biodivine_lib_io_bnet::BnetModel;
use biodivine_lib_io_booleannet::BooleannetModel;
use biodivine_lib_io_logical::{
    ComparisonOperator, Condition, ConversionOptions, Dynamics, Level, LogicalModel, Regulation,
    Term, UpdateFunction, Variable, VariableName, aeon, bnet, booleannet,
};

fn name(text: &str) -> VariableName {
    VariableName::new(text).expect("a valid name")
}

fn comparison(variable: &str, operator: ComparisonOperator, level: u32) -> Condition {
    Condition::comparison(name(variable), operator, Level::new(level))
}

/// A multi-valued model: the Boolean input `y`, the variable `x` (maximum 2) that rises to 2
/// exactly when `y` is on, and a regulation from `x` to `y` that the encoding must drop and the
/// report must name.
fn multi_model() -> LogicalModel {
    let mut model = LogicalModel::new();
    model.add_variable(Variable::new(name("y"))).unwrap();
    let mut x = Variable::new(name("x"));
    x.set_max_level(Level::new(2)).unwrap();
    model.add_variable(x).unwrap();
    model
        .add_regulation(Regulation::new(name("x"), name("y")))
        .unwrap();
    model
        .set_update_function(
            &name("x"),
            UpdateFunction::Specified {
                terms: vec![Term::new(
                    Level::new(2),
                    comparison("y", ComparisonOperator::GreaterOrEqual, 1),
                )],
                default_level: Level::new(0),
            },
        )
        .unwrap();
    model
}

/// A fully specified Boolean model: every variable has an update function, so the BDD
/// comparison accepts it.
fn boolean_model() -> LogicalModel {
    let mut model = LogicalModel::new();
    for variable in ["a", "b", "c"] {
        model.add_variable(Variable::new(name(variable))).unwrap();
    }
    model
        .add_regulation(Regulation::new(name("a"), name("c")))
        .unwrap();
    model
        .set_update_function(
            &name("a"),
            UpdateFunction::Specified {
                terms: vec![Term::new(
                    Level::new(1),
                    Condition::comparison(
                        name("b"),
                        ComparisonOperator::GreaterOrEqual,
                        Level::new(1),
                    ),
                )],
                default_level: Level::new(0),
            },
        )
        .unwrap();
    model
        .set_update_function(
            &name("b"),
            UpdateFunction::Specified {
                terms: vec![Term::new(
                    Level::new(1),
                    comparison("c", ComparisonOperator::GreaterOrEqual, 1),
                )],
                default_level: Level::new(0),
            },
        )
        .unwrap();
    model
        .set_update_function(
            &name("c"),
            UpdateFunction::Specified {
                terms: vec![Term::new(
                    Level::new(1),
                    Condition::and(vec![
                        comparison("a", ComparisonOperator::GreaterOrEqual, 1),
                        !comparison("b", ComparisonOperator::GreaterOrEqual, 1),
                    ]),
                )],
                default_level: Level::new(0),
            },
        )
        .unwrap();
    model
}

/// The default options refuse a multi-valued model with `multi-level-variable`, in every Boolean
/// format; `Dynamics::Forbid` is the default.
#[test]
fn test_forbid_is_the_default_and_refuses_multi_level_models() {
    assert_eq!(ConversionOptions::default().dynamics(), Dynamics::Forbid);
    let model = multi_model();
    let options = ConversionOptions::default();
    for error in [
        aeon::from_logical(&model, &options).unwrap_err(),
        bnet::from_logical(&model, &options).unwrap_err(),
        booleannet::from_logical(&model, &options).unwrap_err(),
    ] {
        assert!(
            error
                .entries()
                .iter()
                .any(|entry| entry.code() == "multi-level-variable"
                    && entry.variable() == Some(&name("x"))),
            "a multi-level variable must be refused, got {:?}",
            error.entries()
        );
    }
}

/// Under `Dynamics::Allow` every Boolean format converts the multi-valued model: the output
/// holds the bits, and the report names the encoding per variable and the dropped regulation.
#[test]
fn test_allow_encodes_and_reports() {
    let model = multi_model();
    let options = ConversionOptions::new().with_dynamics(Dynamics::Allow);

    let aeon_conversion = aeon::from_logical(&model, &options).expect("converts");
    let text = aeon_conversion.value().to_string();
    assert!(
        text.contains("x_b1") && text.contains("x_b2"),
        "got: {text}"
    );
    let report = aeon_conversion.report();
    assert!(
        report
            .entries()
            .iter()
            .any(|entry| entry.code() == "boolean-encoding"
                && entry.variable() == Some(&name("x"))),
        "the encoding must be reported per variable, got {:?}",
        report.entries()
    );
    assert!(
        report
            .entries()
            .iter()
            .any(|entry| entry.code() == "regulation-dropped"),
        "the dropped regulation must be reported, got {:?}",
        report.entries()
    );

    let bnet_conversion = bnet::from_logical(&model, &options).expect("converts");
    let text = bnet_conversion.value().to_string();
    assert!(
        text.contains("x_b1") && text.contains("x_b2"),
        "got: {text}"
    );
    assert!(
        bnet_conversion
            .report()
            .entries()
            .iter()
            .any(|entry| entry.code() == "boolean-encoding"),
    );

    let booleannet_conversion = booleannet::from_logical(&model, &options).expect("converts");
    let text = booleannet_conversion.value().to_string();
    assert!(
        text.contains("x_b1") && text.contains("x_b2"),
        "got: {text}"
    );
    assert!(
        booleannet_conversion
            .report()
            .entries()
            .iter()
            .any(|entry| entry.code() == "boolean-encoding"),
    );
}

/// Bit names respect the target's name rules: a name the format cannot write is rewritten
/// injectively by the renaming machinery and reported, like any other name.
#[test]
fn test_bit_names_go_through_the_renaming_machinery() {
    let mut model = LogicalModel::new();
    let mut x = Variable::new(name("a b"));
    x.set_max_level(Level::new(2)).unwrap();
    model.add_variable(x).unwrap();
    let options = ConversionOptions::new()
        .with_dynamics(Dynamics::Allow)
        .with_renaming(biodivine_lib_io_logical::Renaming::Allow);

    let conversion = aeon::from_logical(&model, &options).expect("converts");
    assert!(
        conversion
            .report()
            .entries()
            .iter()
            .any(|entry| entry.code() == "renamed"),
        "the rewritten bit names must be reported, got {:?}",
        conversion.report().entries()
    );
    // The written model parses back, and every variable is Boolean.
    let parsed = AeonModel::parse(&conversion.value().to_string())
        .expect("the written model is valid")
        .into_value();
    let back = aeon::to_logical(&parsed)
        .expect("converts back")
        .into_value();
    for variable in back.variables() {
        assert_eq!(variable.max_level(), Level::new(1));
    }
    assert_eq!(back.variables().len(), 2);
}

/// A Boolean model converts unchanged: through an `.aeon` round trip every update function is
/// preserved, with and without `Dynamics::Allow` (the encoding does not touch a Boolean model,
/// and the report gains no encoding entry).
#[test]
fn test_boolean_models_convert_unchanged() {
    let model = boolean_model();
    for options in [
        ConversionOptions::default(),
        ConversionOptions::new().with_dynamics(Dynamics::Allow),
    ] {
        let written = aeon::from_logical(&model, &options)
            .expect("converts")
            .into_value();
        let parsed = AeonModel::parse(&written.to_string())
            .expect("valid")
            .into_value();
        let back = aeon::to_logical(&parsed)
            .expect("converts back")
            .into_value();
        let difference =
            common::first_difference(&model, &back).expect("the models are comparable");
        if let Some(difference) = difference {
            panic!("the round trip changed the model: {}", difference.message);
        }
    }
    // And the encoding leaves a Boolean model alone: no encoding entry in the report.
    let options = ConversionOptions::new().with_dynamics(Dynamics::Allow);
    let report = aeon::from_logical(&model, &options)
        .expect("converts")
        .into_report();
    assert!(
        !report
            .entries()
            .iter()
            .any(|entry| entry.code() == "boolean-encoding"),
        "a Boolean model must not gain encoding entries, got {:?}",
        report.entries()
    );
}

/// A multi-valued model that goes through a format and comes back equals the Boolean encoding
/// of the model, compared as BDDs over every state. The formats write inputs as identities (or
/// through regulation lines, which the encoding dropped), so the comparison runs against the
/// encoding with its inputs turned into identities.
#[test]
fn test_round_trips_through_every_format_equal_the_encoding() {
    let model = multi_model();
    let options = ConversionOptions::new().with_dynamics(Dynamics::Allow);
    let mut expected = model.boolean_encoding();
    expected.turn_inputs_into_identities();

    // .aeon
    let written = aeon::from_logical(&model, &options)
        .expect("converts")
        .into_value();
    let parsed = AeonModel::parse(&written.to_string())
        .expect("valid")
        .into_value();
    let back = aeon::to_logical(&parsed)
        .expect("converts back")
        .into_value();
    let difference = common::first_difference(&expected, &back).expect("the models are comparable");
    if let Some(difference) = difference {
        panic!(
            "the .aeon round trip changed the model: {}",
            difference.message
        );
    }

    // .bnet
    let written = bnet::from_logical(&model, &options)
        .expect("converts")
        .into_value();
    let parsed = BnetModel::parse(&written.to_string())
        .expect("valid")
        .into_value();
    let back = bnet::to_logical(&parsed)
        .expect("converts back")
        .into_value();
    let difference = common::first_difference(&expected, &back).expect("the models are comparable");
    if let Some(difference) = difference {
        panic!(
            "the .bnet round trip changed the model: {}",
            difference.message
        );
    }

    // BooleanNet
    let written = booleannet::from_logical(&model, &options)
        .expect("converts")
        .into_value();
    let parsed = BooleannetModel::parse(&written.to_string())
        .expect("valid")
        .into_value();
    let back = booleannet::to_logical(&parsed)
        .expect("converts back")
        .into_value();
    let difference = common::first_difference(&expected, &back).expect("the models are comparable");
    if let Some(difference) = difference {
        panic!(
            "the BooleanNet round trip changed the model: {}",
            difference.message
        );
    }
}
