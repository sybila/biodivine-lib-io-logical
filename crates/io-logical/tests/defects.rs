//! Regression tests for the defects the converters of `io-logical` resolve: D7 to D11, D18 and
//! D21. Each test carries the id of the defect it pins.
//!
//! The tests need all three Boolean format converters, so they compile to nothing when any of
//! their features is off.

#![cfg(all(feature = "aeon", feature = "bnet", feature = "booleannet"))]

use std::path::Path;

use biodivine_lib_io_aeon::AeonModel;
use biodivine_lib_io_bnet::BnetModel;
use biodivine_lib_io_booleannet::BooleannetModel;
use biodivine_lib_io_logical::{
    Annotations, ComparisonOperator, Condition, ConversionOptions, Level, LogicalModel,
    ModelFormat, Position, Regulation, Renaming, Sign, Term, UpdateFunction, Variable,
    VariableName, aeon, bnet, booleannet,
};

fn name(text: &str) -> VariableName {
    VariableName::new(text).unwrap()
}

/// A Boolean variable with the identity-free default (maximum level 1).
fn variable(text: &str) -> Variable {
    Variable::new(name(text))
}

/// D7 and D8: rewriting the names `.bnet` cannot express must give valid names and stay
/// injective even when a proposal collides with a name the model already has. `1` proposes `_1`,
/// which the model contains, so it must take a suffix; `β` and `a{1}` must become valid names
/// rather than a `_` prefix on an invalid body.
#[test]
fn test_d7_d8_bnet_renaming_is_valid_and_injective() {
    let mut model = LogicalModel::new();
    for identifier in ["β", "a{1}", "1", "_1", "ok"] {
        model.add_variable(variable(identifier)).unwrap();
    }
    // A reference to `1` inside `ok`'s function, so the rewrite has to follow references.
    model
        .set_update_function(
            &name("ok"),
            UpdateFunction::Specified {
                terms: vec![Term::new(
                    Level::new(1),
                    Condition::comparison(
                        name("1"),
                        ComparisonOperator::GreaterOrEqual,
                        Level::new(1),
                    ),
                )],
                default_level: Level::new(0),
            },
        )
        .unwrap();

    // By default the conversion is refused: a name the format cannot write is an error.
    let error = bnet::from_logical(&model, &ConversionOptions::default()).unwrap_err();
    assert!(
        error.entries().iter().any(|e| e.code() == "invalid-name"),
        "refusing must report an invalid-name error, got {:?}",
        error.entries()
    );

    // With renaming allowed, the result is valid .bnet and the mapping is reported.
    let options = ConversionOptions::default().with_renaming(Renaming::Allow);
    let conversion = bnet::from_logical(&model, &options).expect("renaming makes it convertible");
    let written = conversion.value();

    // Every name the format wrote parses back as a valid .bnet name.
    let again = BnetModel::parse(&written.to_string())
        .expect("the output is valid .bnet")
        .into_value();
    let written_names: Vec<String> = again.variables().map(|v| v.as_str().to_owned()).collect();

    // The rewriting is injective: no two names coincide, and none collides with a kept name.
    let mut distinct = written_names.clone();
    distinct.sort();
    let before = distinct.len();
    distinct.dedup();
    assert_eq!(
        before,
        distinct.len(),
        "the rewritten names must be distinct"
    );
    assert!(written_names.contains(&"_1".to_owned()), "`_1` is kept");
    assert!(written_names.contains(&"ok".to_owned()), "`ok` is kept");

    // `1` could not take `_1` (it is taken), so it took a suffix; it is no longer `1` or `_1`.
    let renamed: Vec<_> = conversion
        .report()
        .entries()
        .iter()
        .filter(|e| e.code() == "renamed")
        .collect();
    assert_eq!(renamed.len(), 3, "β, a{{1}} and 1 are renamed");
    let one_target = renamed
        .iter()
        .find(|e| e.variable().is_some_and(|v| v.as_str() == "1"))
        .expect("a report entry for `1`");
    assert!(
        !one_target.message().contains("to `_1`"),
        "`1` must not collide with the existing `_1`: {}",
        one_target.message()
    );

    // The reference inside `ok`'s function was rewritten too: the output re-parses and `ok`
    // still has a function.
    assert!(again.rules().any(|r| r.target().as_str() == "ok"));
}

/// D9: a zero-arity function parameter exported to `.bnet` is an error. The old behaviour turned
/// it into a variable; the common model holds it as an uninterpreted call, which `.bnet` has no
/// place for.
#[test]
fn test_d9_zero_arity_parameter_to_bnet_is_an_error() {
    let mut model = LogicalModel::new();
    model.add_variable(variable("x")).unwrap();
    model
        .set_update_function(
            &name("x"),
            UpdateFunction::Specified {
                terms: vec![Term::new(Level::new(1), Condition::call("p", Vec::new()))],
                default_level: Level::new(0),
            },
        )
        .unwrap();

    let error = bnet::from_logical(&model, &ConversionOptions::default()).unwrap_err();
    assert!(
        error
            .entries()
            .iter()
            .any(|e| e.code() == "call-not-expressible"),
        "a zero-arity parameter must be an error, got {:?}",
        error.entries()
    );
    // The same call has no BooleanNet counterpart either.
    let error = booleannet::from_logical(&model, &ConversionOptions::default()).unwrap_err();
    assert!(
        error
            .entries()
            .iter()
            .any(|e| e.code() == "call-not-expressible")
    );
}

/// D10: an input that nothing references is always written, as the identity function, and survives
/// a re-parse. This is what damaged corpus models 039 and 094 when the input disappeared.
#[test]
fn test_d10_unreferenced_input_survives_bnet_and_booleannet() {
    // `a` is an input: no update function, no regulation, and no function references it.
    let mut model = LogicalModel::new();
    model.add_variable(variable("a")).unwrap();
    model.add_variable(variable("b")).unwrap();
    model
        .set_update_function(
            &name("b"),
            UpdateFunction::Specified {
                terms: vec![Term::new(Level::new(1), Condition::True)],
                default_level: Level::new(0),
            },
        )
        .unwrap();

    // .bnet: `a` gets the identity rule and is still there after a re-parse.
    let written = bnet::from_logical(&model, &ConversionOptions::default())
        .expect("converts")
        .into_value();
    let again = BnetModel::parse(&written.to_string())
        .expect("valid .bnet")
        .into_value();
    assert!(
        again
            .rules_for(&biodivine_lib_io_bnet::VariableName::new("a").expect("valid"))
            .count()
            == 1,
        "the unreferenced input must be written to .bnet"
    );
    assert!(again.variables().any(|v| v.as_str() == "a"));

    // BooleanNet: `a* = a` and it survives.
    let written = booleannet::from_logical(&model, &ConversionOptions::default())
        .expect("converts")
        .into_value();
    let again = BooleannetModel::parse(&written.to_string())
        .expect("valid BooleanNet")
        .into_value();
    assert!(
        again
            .rules_for(
                &"a".parse::<biodivine_lib_io_booleannet::VariableName>()
                    .unwrap()
            )
            .count()
            == 1
    );
    assert!(again.variables().any(|v| v.as_str() == "a"));
}

/// D11: a variable with neither a regulation nor a function is never silently dropped from `.aeon`;
/// it is written with the identity function and the report says so.
#[test]
fn test_d11_unregulated_unfunctioned_variable_is_not_dropped() {
    let mut model = LogicalModel::new();
    model.add_variable(variable("lonely")).unwrap();

    let conversion = aeon::from_logical(&model, &ConversionOptions::default()).expect("converts");
    let written = conversion.value();
    assert!(
        written.variables().any(|v| v.as_str() == "lonely"),
        "the variable must not disappear"
    );
    assert!(
        conversion
            .report()
            .entries()
            .iter()
            .any(|e| e.code() == "input-as-identity"),
        "the report must say the input became an identity"
    );
    // It re-parses.
    AeonModel::parse(&written.to_string()).expect("valid .aeon");
}

/// D18: a name with a `+` lives in the model as written (BooleanNet keeps it), and rewriting it
/// for a format that cannot write `+` is injective — it never collides with the `__plus__`
/// spelling the old escaping produced.
#[test]
fn test_d18_plus_names_are_preserved_and_rename_injectively() {
    // A BooleanNet model with `a+b` and the very name the old escaping would have produced.
    let model = BooleannetModel::parse("a+b* = a__plus__b\na__plus__b* = not a+b\n")
        .expect("valid BooleanNet")
        .into_value();

    // The common model keeps both original names.
    let logical = booleannet::to_logical(&model)
        .expect("converts")
        .into_value();
    assert!(logical.find_variable(&name("a+b")).is_some());
    assert!(logical.find_variable(&name("a__plus__b")).is_some());

    // Writing it for .aeon rewrites `a+b` injectively and keeps `a__plus__b`.
    let options = ConversionOptions::default().with_renaming(Renaming::Allow);
    let conversion = aeon::from_logical(&logical, &options).expect("renaming makes it convertible");
    let written = conversion.value();
    AeonModel::parse(&written.to_string()).expect("the output is valid .aeon");

    let names: Vec<String> = written.variables().map(|v| v.as_str().to_owned()).collect();
    assert!(
        names.contains(&"a__plus__b".to_owned()),
        "the valid name is kept"
    );
    assert!(!names.contains(&"a+b".to_owned()), "`a+b` was rewritten");
    let renamed = conversion
        .report()
        .entries()
        .iter()
        .find(|e| e.code() == "renamed" && e.variable().is_some_and(|v| v.as_str() == "a+b"))
        .expect("a report entry for `a+b`");
    // The new name is not the `__plus__` spelling, so it cannot collide with the kept name.
    assert!(
        !renamed.message().contains("a__plus__b"),
        "the rewrite must not produce the colliding spelling: {}",
        renamed.message()
    );
}

/// D21: the format is recognised from the content, not from the extension alone, so a wrong or
/// missing extension does not defeat detection — and the names a BooleanNet file writes survive.
#[test]
fn test_d21_detection_uses_content_not_just_extension() {
    let aeon_text = "a -> b\n$b: a & !b\n";
    let bnet_text = "targets, factors\na, b\nb, 0\n";
    let booleannet_text = "# a comment\nCa2+c* = Ca2+c and IL-2\nIL-2* = not Ca2+c\n";

    // Content alone decides, whatever the extension says or lacks.
    assert_eq!(
        ModelFormat::detect(Some(Path::new("mystery.xyz")), aeon_text),
        Some(ModelFormat::Aeon)
    );
    assert_eq!(
        ModelFormat::detect(Some(Path::new("mystery.xyz")), bnet_text),
        Some(ModelFormat::Bnet)
    );
    assert_eq!(
        ModelFormat::detect(Some(Path::new("mystery.xyz")), booleannet_text),
        Some(ModelFormat::Booleannet)
    );
    assert_eq!(
        ModelFormat::detect(None, aeon_text),
        Some(ModelFormat::Aeon)
    );
    assert_eq!(
        ModelFormat::detect(None, bnet_text),
        Some(ModelFormat::Bnet)
    );
    assert_eq!(
        ModelFormat::detect(None, booleannet_text),
        Some(ModelFormat::Booleannet)
    );

    // The extension alone is not decisive, and content wins over a conflicting extension.
    assert_eq!(ModelFormat::from_path(Path::new("mystery.xyz")), None);
    assert_eq!(
        ModelFormat::detect(Some(Path::new("model.aeon")), booleannet_text),
        Some(ModelFormat::Booleannet)
    );

    // The names a BooleanNet file writes survive: `Ca2+c` and `IL-2` are kept as written, which
    // is what makes a sanitising mapping unnecessary.
    let model = BooleannetModel::parse(booleannet_text)
        .expect("valid")
        .into_value();
    let logical = booleannet::to_logical(&model)
        .expect("converts")
        .into_value();
    assert!(logical.find_variable(&name("Ca2+c")).is_some());
    assert!(logical.find_variable(&name("IL-2")).is_some());
}

/// A round trip through the common model keeps the regulations' sign and observable mark, and a
/// model whose dynamics a Boolean target cannot express is refused rather than silently changed.
#[test]
fn regulations_round_trip_and_multi_level_is_refused() {
    let mut model = LogicalModel::new();
    let a = name("a");
    let b = name("b");
    model.add_variable(variable("a")).unwrap();
    model.add_variable(variable("b")).unwrap();
    model
        .add_regulation(
            Regulation::new(a, b)
                .with_sign(Sign::Negative)
                .with_essentiality(biodivine_lib_io_logical::Essentiality::Yes),
        )
        .unwrap();

    // .aeon keeps the sign and the observable mark.
    let written = aeon::from_logical(&model, &ConversionOptions::default())
        .expect("converts")
        .into_value();
    assert_eq!(written.to_string().trim(), "a -| b");
    let again = AeonModel::parse(&written.to_string())
        .expect("valid")
        .into_value();
    let regulation = again.regulations().next().expect("one regulation");
    assert_eq!(regulation.sign(), biodivine_lib_io_aeon::Sign::Negative);
    assert!(regulation.observable());

    // A multi-valued variable cannot become Boolean: a dedicated error, not a silent change.
    let mut multi = LogicalModel::new();
    let mut x = variable("x");
    x.set_max_level(Level::new(2)).unwrap();
    multi.add_variable(x).unwrap();
    let options = ConversionOptions::default();
    for error in [
        aeon::from_logical(&multi, &options).unwrap_err(),
        bnet::from_logical(&multi, &options).unwrap_err(),
        booleannet::from_logical(&multi, &options).unwrap_err(),
    ] {
        assert!(
            error
                .entries()
                .iter()
                .any(|e| e.code() == "multi-level-variable"),
            "a multi-level variable must be refused, got {:?}",
            error.entries()
        );
    }
}

/// A probabilistic `.bnet` model — a probability, or a target with several rules — is refused at
/// conversion with a clear code, and a conversion never writes a probability (the common model
/// holds none). This pins both directions of defect D5's conversion side.
#[test]
fn test_d5_probabilistic_conversion_is_refused_and_probabilities_never_written() {
    let model = BnetModel::parse("targets, factors, probabilities\na, b, 0.5\na, c, 0.5\nb, 0\n")
        .expect("parses")
        .into_value();
    let error = bnet::to_logical(&model).expect_err("a probabilistic model must be refused");
    assert!(
        error
            .entries()
            .iter()
            .any(|e| e.code() == "probabilistic-model"),
        "must report probabilistic-model, got {:?}",
        error.entries()
    );

    // A conversion to .bnet never writes a probability.
    let mut logical = LogicalModel::new();
    logical.add_variable(variable("a")).unwrap();
    logical.add_variable(variable("b")).unwrap();
    logical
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
    let written = bnet::from_logical(&logical, &ConversionOptions::default())
        .expect("converts")
        .into_value();
    assert!(
        written.rules().all(|rule| rule.probability().is_none()),
        "no rule may carry a probability"
    );
}

/// The loss policy, feature by feature: a variable with an initial level, a position, a display
/// name and annotations, a regulation with a threshold, an unknown essentiality (the default of
/// `Regulation::new`) and a dual sign, produce exactly the report entries the documentation
/// promises for each target — never a silent drop.
#[test]
fn loss_policy_reports_every_unexpressible_feature() {
    let mut model = LogicalModel::new();
    let mut a = variable("a");
    a.set_initial_level(Level::new(1)).unwrap();
    a.set_position(Position::new(3));
    a.set_display_name("A display name");
    let mut annotations = Annotations::new();
    annotations.add_note("a note about a");
    a.set_annotations(annotations);
    model.add_variable(a).unwrap();
    let b = variable("b");
    model.add_variable(b.clone()).unwrap();
    // `b` follows `a`, so every variable either is an input or has a function.
    model
        .set_update_function(
            b.identifier(),
            UpdateFunction::Specified {
                terms: vec![Term::new(
                    Level::new(1),
                    Condition::comparison(
                        name("a"),
                        ComparisonOperator::GreaterOrEqual,
                        Level::new(1),
                    ),
                )],
                default_level: Level::new(0),
            },
        )
        .unwrap();
    model
        .add_regulation(Regulation::new(name("a"), name("b")).with_threshold(Level::new(1)))
        .unwrap();
    // A dual sign, which `.aeon` cannot write. `Regulation::new` leaves the essentiality
    // `Unknown`, which the format's two-state observable mark also cannot carry. The source `c`
    // is an input, so no new function is needed.
    model.add_variable(variable("c")).unwrap();
    model
        .add_regulation(Regulation::new(name("c"), name("b")).with_sign(Sign::Dual))
        .unwrap();

    // .aeon writes the regulations but not their thresholds, dual sign or unknown essentiality,
    // and holds none of the variable metadata.
    let aeon_conversion = aeon::from_logical(&model, &ConversionOptions::default()).unwrap();
    let aeon_codes = report_codes(&aeon_conversion);
    for expected in [
        "threshold-dropped",
        "sign-not-expressible",
        "essentiality-not-expressible",
        "initial-level-dropped",
        "position-dropped",
        "display-name-dropped",
        "variable-annotations-dropped",
    ] {
        assert!(
            aeon_codes.contains(&expected.to_owned()),
            ".aeon must report {expected}, got {aeon_codes:?}"
        );
    }
    // What could not be written is written as the nearest expressible value, and the result is
    // valid .aeon: the dual sign becomes an unknown sign, the unknown essentiality a
    // non-observable mark.
    let aeon_written = aeon_conversion.into_value();
    AeonModel::parse(&aeon_written.to_string())
        .unwrap_or_else(|error| panic!("the .aeon output must parse: {aeon_written}\n{error}"));

    // .bnet has no regulations at all, and holds none of the metadata.
    let bnet_codes =
        report_codes(&bnet::from_logical(&model, &ConversionOptions::default()).unwrap());
    for expected in [
        "regulation-not-expressible",
        "initial-level-dropped",
        "position-dropped",
        "display-name-dropped",
        "variable-annotations-dropped",
    ] {
        assert!(
            bnet_codes.contains(&expected.to_owned()),
            ".bnet must report {expected}, got {bnet_codes:?}"
        );
    }

    // BooleanNet keeps the initial level as an initial-value statement, but has no regulations and
    // holds none of the other metadata.
    let boolnet_codes =
        report_codes(&booleannet::from_logical(&model, &ConversionOptions::default()).unwrap());
    for expected in [
        "regulation-not-expressible",
        "position-dropped",
        "display-name-dropped",
        "variable-annotations-dropped",
    ] {
        assert!(
            boolnet_codes.contains(&expected.to_owned()),
            "BooleanNet must report {expected}, got {boolnet_codes:?}"
        );
    }
    assert!(
        !boolnet_codes.contains(&"initial-level-dropped".to_owned()),
        "BooleanNet keeps the initial level as an initial-value statement"
    );
    let written = booleannet::from_logical(&model, &ConversionOptions::default())
        .unwrap()
        .into_value();
    assert!(
        written.to_string().contains("a = True"),
        "the initial level 1 became an initial-value statement: {written}"
    );
}

/// The codes of a conversion's report, in order.
fn report_codes<T>(conversion: &biodivine_lib_io_logical::Conversion<T>) -> Vec<String> {
    conversion
        .report()
        .entries()
        .iter()
        .map(|entry| entry.code().to_owned())
        .collect()
}

/// A variable the model leaves without an update function while something regulates it —
/// *partially specified* — cannot become a rule of `.bnet` or BooleanNet, which need one rule per
/// variable; dropping it would change which variables exist, so it is an error, not a silent loss.
/// (An input that nothing regulates is not this case: it is written as the identity, see D10.)
#[test]
fn partially_specified_variable_is_refused_by_bnet_and_booleannet() {
    let mut model = LogicalModel::new();
    let a = name("a");
    let b = name("b");
    model.add_variable(variable("a")).unwrap();
    model.add_variable(variable("b")).unwrap();
    // `a` regulates `b`, but `b` has no update function: partially specified.
    model.add_regulation(Regulation::new(a, b)).unwrap();

    for (format, error) in [
        (
            "bnet",
            bnet::from_logical(&model, &ConversionOptions::default()).unwrap_err(),
        ),
        (
            "BooleanNet",
            booleannet::from_logical(&model, &ConversionOptions::default()).unwrap_err(),
        ),
    ] {
        assert!(
            error
                .entries()
                .iter()
                .any(|e| e.code() == "update-function-missing"),
            "{format} must refuse a partially specified variable, got {:?}",
            error.entries()
        );
    }

    // .aeon can hold it: `b` appears as the target of the regulation, with no function.
    let written = aeon::from_logical(&model, &ConversionOptions::default())
        .expect(".aeon holds a partially specified variable")
        .into_value();
    let again = AeonModel::parse(&written.to_string())
        .expect("valid .aeon")
        .into_value();
    assert!(again.variables().any(|v| v.as_str() == "b"));
    assert!(again.find_update_function(&"b".parse().unwrap()).is_none());
}

/// The explicit input ↔ identity translation: `turn_inputs_into_identities` gives every input the
/// identity function, and `turn_identities_into_inputs` turns identity functions back into inputs.
/// A BooleanNet `x* = x` reads back as the identity function, which is this same step made
/// explicit; a variable whose function is not the identity is left alone.
#[test]
fn inputs_and_identities_convert_back_and_forth() {
    let mut model = LogicalModel::new();
    let a = name("a");
    let b = name("b");
    model.add_variable(variable("a")).unwrap();
    model.add_variable(variable("b")).unwrap();
    // `b` follows `a`, so `b` is not an input and its function is not the identity.
    model
        .set_update_function(
            &b,
            UpdateFunction::Specified {
                terms: vec![Term::new(
                    Level::new(1),
                    Condition::comparison(
                        a.clone(),
                        ComparisonOperator::GreaterOrEqual,
                        Level::new(1),
                    ),
                )],
                default_level: Level::new(0),
            },
        )
        .unwrap();
    assert!(model.is_input(&a), "`a` is an input to start with");

    model.turn_inputs_into_identities();
    assert!(
        !model.is_input(&a),
        "after the rewrite `a` has the identity function, so it is no longer an input"
    );
    assert_eq!(
        model.find_variable(&a).unwrap().update_function(),
        &UpdateFunction::Specified {
            terms: vec![Term::new(
                Level::new(1),
                Condition::comparison(a.clone(), ComparisonOperator::GreaterOrEqual, Level::new(1)),
            )],
            default_level: Level::new(0),
        },
        "`a` now has the identity function"
    );

    model.turn_identities_into_inputs();
    assert!(
        model.is_input(&a),
        "the identity function became an input again"
    );
    assert!(
        !model.is_input(&b),
        "`b`'s function was not the identity, so it is untouched"
    );
    assert!(
        model
            .find_variable(&b)
            .unwrap()
            .update_function()
            .terms()
            .is_some()
    );
}
