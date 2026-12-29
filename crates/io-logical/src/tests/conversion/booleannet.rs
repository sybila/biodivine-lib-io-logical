use super::super::random::Random;
use super::super::{call, equal, find, model};
use super::{
    add_descriptions, add_regulation, assert_same_behavior, check_common_errors,
    check_missing_functions, deepest_function, permissive, reasons, report,
};
use crate::booleannet::{from_logical, to_logical};
use crate::{ConversionOptions, Level, UpdateFunction, Variable};
use biodivine_lib_io_booleannet::BooleannetModel;

fn parse(file: &str) -> BooleannetModel {
    file.parse().unwrap_or_else(|error| panic!("{error}"))
}

#[test]
fn a_model_is_the_same_after_writing_and_reading() {
    for seed in 0..500 {
        let original = Random::new(seed).model_without_calls();
        let written = from_logical(&original, &permissive()).unwrap().into_value();
        let mut expected = original.boolean_encoding();
        expected.turn_unknown_constants_into_inputs();
        let converted = to_logical(&parse(&written.to_string())).unwrap();
        assert_same_behavior(&expected, converted.value());
    }
}

#[test]
fn the_order_and_the_initial_values_are_kept() {
    let file = "c = b = True\nb = False\nd = Random\nb* = a and 1\na* = False or e\n";
    let model = to_logical(&parse(file)).unwrap().into_value();
    let describe = |it: &Variable| (it.name().to_string(), it.initial_level().map(Level::value));
    let variables: Vec<_> = model.variables().iter().map(describe).collect();
    let expected = [
        ("c", Some(1)),
        ("b", Some(0)),
        ("d", None),
        ("a", None),
        ("e", None),
    ];
    assert_eq!(
        variables,
        expected.map(|(name, level)| (name.to_owned(), level))
    );
    assert!(find(&model, "c").is_input() && find(&model, "e").is_input());

    let written = from_logical(&model, &ConversionOptions::default()).unwrap();
    let expected = "c = True\nb = False\nc* = c\nb* = a\nd* = d\na* = e\ne* = e\n";
    assert_eq!(written.value().to_string(), expected);
}

#[test]
fn reports_describe_what_is_different() {
    let file = parse(
        "# One.\na = b = c = True\na = Random\nb = False\nc = True\n1: a* = b\n2: b* = not a\nc* = 1\n",
    );
    assert_eq!(
        report(to_logical(&file)),
        [
            "2 repeated initial values are not included [repeated-initial-values-dropped]",
            "1 random initial value is not included [random-initial-values-dropped]",
            "2 ranks are not included [ranks-dropped]",
            "1 comment is not included [comments-dropped]",
        ]
    );

    let function = UpdateFunction::boolean(equal("not", 0));
    let mut model = model(&[("not", 1, None), ("a+b", 1, Some(function))]);
    add_descriptions(&mut model);
    add_regulation(&mut model, "not", "a+b");
    let written = from_logical(&model, &permissive()).unwrap();
    let expected = "#!name:Model\n#!key:value\n_not = True\n_not* = _not\na+b* = not _not\n";
    assert_eq!(written.value().to_string(), expected);
    assert_eq!(
        report(Ok(written)),
        [
            "`not`: the new name is `_not` [renamed]",
            "`_not`: the variable is an unknown constant, which the format cannot express, so \
             it is written as an input [unknown-constant-as-input]",
            "1 regulation is not included [regulations-dropped]",
            "1 display name is not included [display-names-dropped]",
            "2 history items are not included [history-dropped]",
            "2 annotations are not included [annotations-dropped]",
        ]
    );
}

#[test]
fn the_deepest_functions_are_converted() {
    let function = deepest_function("not (a and ", ")");
    let half = function
        .replacen("not (a and ", "", 250)
        .replacen(')', "", 250);
    let model = to_logical(&parse(&format!("a* = {half}\n")))
        .unwrap()
        .into_value();
    let written = from_logical(&model, &ConversionOptions::default()).unwrap();
    assert_same_behavior(&model, to_logical(written.value()).unwrap().value());
}

#[test]
fn errors_describe_what_is_not_possible() {
    let file = parse("a* = Random\na* = c\nb* = not Random\nc* = b and 2\n");
    assert_eq!(
        reasons(to_logical(&file)),
        [
            "`a`: the common model has no random values [random-constant]",
            "`a`: the variable has several rules [repeated-target]",
            "`b`: the common model has no random values [random-constant]",
            "`c`: the number `2` is not a Boolean value [invalid-number]",
        ]
    );
    check_common_errors(from_logical);
    check_missing_functions(from_logical);
    let f = UpdateFunction::boolean(call("f", &[]));
    let mut model = model(&[("a", 1, Some(f)), ("b", 1, None)]);
    add_regulation(&mut model, "a", "b");
    assert_eq!(
        reasons(from_logical(&model, &ConversionOptions::default())),
        [
            "`b`: the variable is regulated, but it has no update function \
             [missing-update-function]",
            "`a`: the format has no uninterpreted functions, such as `f` \
             [function-not-expressible]",
        ]
    );
}
