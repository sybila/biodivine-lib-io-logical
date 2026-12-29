use super::super::random::Random;
use super::super::{at_least, call, equal, evaluate, find, function, model, name, states};
use super::{
    add_descriptions, add_regulation, assert_same_behavior, check_common_errors,
    check_missing_functions, deepest_function, permissive, reasons, report,
};
use crate::bnet::{from_logical, to_logical};
use crate::{ConversionOptions, LogicalModel, UpdateFunction};
use biodivine_lib_io_bnet::BnetModel;

fn parse(rules: &str) -> BnetModel {
    let file = format!("targets, factors\n{rules}");
    file.parse().unwrap_or_else(|error| panic!("{error}"))
}

fn read(rules: &str) -> LogicalModel {
    let conversion = to_logical(&parse(rules));
    conversion.expect("it can be converted").into_value()
}

#[test]
fn a_model_is_the_same_after_writing_and_reading() {
    for seed in 0..500 {
        let original = Random::new(seed).model_without_calls();
        let written = from_logical(&original, &permissive()).unwrap().into_value();
        let mut expected = original.boolean_encoding();
        expected.turn_unknown_constants_into_inputs();
        let converted = to_logical(&written.to_string().parse().unwrap()).unwrap();
        assert_same_behavior(&expected, converted.value());
    }
}

#[test]
fn variables_without_rules_are_inputs() {
    let model = read("b, !d & (a | c)\na, 1\n");
    let names: Vec<_> = model
        .variables()
        .iter()
        .map(|it| it.name().as_str())
        .collect();
    assert_eq!(names, ["b", "a", "d", "c"]);
    assert!(find(&model, "d").is_input() && !find(&model, "a").is_input());
}

#[test]
fn functions_that_count_are_expanded() {
    let expect = |rule: &str, expected: fn(usize) -> bool| {
        let model = read(&format!("x, {rule}\n"));
        let function = model.variables()[0].update_function().unwrap().clone();
        let condition = function.terms()[0].condition();
        for state in states(&model) {
            let names = ["a", "b", "c", "d"].map(name);
            let active = names
                .iter()
                .filter(|it| state.get(it).is_some_and(|it| it.value() == 1));
            assert_eq!(
                evaluate(condition, &state),
                expected(active.count()),
                "{rule}"
            );
        }
    };
    expect("all(a, b, c, d)", |count| count == 4);
    expect("any(a, b, c, d)", |count| count > 0);
    expect("maj(a, b, c, d)", |count| count > 2);
    expect("maj(a, b, c)", |count| count > 1);
    expect("sumgt(a, b, c, d, 0)", |count| count > 0);
    expect("sumgt(a, b, c, d, 1)", |count| count > 1);
    expect("sumgt(a, b, c, d, 3)", |count| count > 3);
    expect("sumgt(a, b, c, d, 99999999999999999999999)", |_| false);
    expect("sumlt(a, b, c, d, 0)", |_| false);
    expect("sumlt(a, b, c, d, 3)", |count| count < 3);
    expect("sumlt(a, b, c, d, 5)", |_| true);
    assert_eq!(read("x, a => b\n"), read("x, !a | b\n"));
}

#[test]
fn reports_describe_what_is_different() {
    let file = parse("# One.\n# Two.\n#!name:A\na, a => b\nb, maj(a)\nc, a\n");
    assert_eq!(
        report(to_logical(&file)),
        [
            "`a`: `and`, `or` and `not` replace the other operators and functions \
             [operators-replaced]",
            "`b`: `and`, `or` and `not` replace the other operators and functions \
             [operators-replaced]",
            "2 comments are not included [comments-dropped]",
        ]
    );

    let function = UpdateFunction::boolean(equal("a b", 0));
    let mut model = model(&[("a b", 1, None), ("a_b", 1, Some(function)), ("0", 1, None)]);
    add_descriptions(&mut model);
    add_regulation(&mut model, "a b", "a_b");
    let written = from_logical(&model, &permissive()).unwrap();
    let expected =
        "targets, factors\n#!name:Model\n#!key:value\na_b_2, a_b_2\na_b, !a_b_2\n_0, _0\n";
    assert_eq!(written.value().to_string(), expected);
    assert_eq!(
        report(Ok(written)),
        [
            "`a b`: the new name is `a_b_2` [renamed]",
            "`0`: the new name is `_0` [renamed]",
            "`a_b_2`: the variable is an unknown constant, which the format cannot express, so \
             it is written as an input [unknown-constant-as-input]",
            "`_0`: the variable is an unknown constant, which the format cannot express, so \
             it is written as an input [unknown-constant-as-input]",
            "1 regulation is not included [regulations-dropped]",
            "1 initial level is not included [initial-levels-dropped]",
            "1 display name is not included [display-names-dropped]",
            "2 history items are not included [history-dropped]",
            "2 annotations are not included [annotations-dropped]",
        ]
    );
}

#[test]
fn multi_valued_variables_are_encoded_when_it_is_allowed() {
    let y = UpdateFunction::boolean(at_least("x", 2));
    let mut model = model(&[("x", 2, None), ("y", 1, Some(y))]);
    add_descriptions(&mut model);
    add_regulation(&mut model, "x", "y");
    let written = from_logical(&model, &permissive()).unwrap();
    let expected = "targets, factors\n#!name:Model\n#!key:value\nx_b1, x_b1\nx_b2, x_b1 & x_b2\ny, x_b1 & x_b2\n";
    assert_eq!(written.value().to_string(), expected);
    assert_eq!(
        report(Ok(written)),
        [
            "`x`: the variable has levels up to 2, but the format is Boolean; one Boolean \
             variable for each level replaces it [boolean-encoding]",
            "`x`: the variable is an unknown constant, which the format cannot express, so \
             it is written as an input [unknown-constant-as-input]",
            "1 display name is not included [display-names-dropped]",
            "1 annotation is not included [annotations-dropped]",
            "1 regulation is not included [regulations-dropped]",
            "2 initial levels are not included [initial-levels-dropped]",
            "2 history items are not included [history-dropped]",
            "1 annotation is not included [annotations-dropped]",
        ]
    );
}

#[test]
fn errors_describe_what_is_not_possible() {
    let probabilistic = "a, b, 0.5\na, 1, 0.5\nb, 0\n";
    assert_eq!(
        reasons(to_logical(&parse(probabilistic))),
        [
            "the model is probabilistic, but the common model has no probabilities \
             [probabilistic-model]",
            "`a`: the variable has several rules [repeated-target]",
        ]
    );
    // The result would have about 10^11 parts.
    let names: Vec<String> = (0..40).map(|index| format!("x{index}")).collect();
    let error = to_logical(&parse(&format!("a, maj({})\n", names.join(", ")))).unwrap_err();
    assert_eq!(error.reasons()[0].code(), "function-too-large");

    check_common_errors(from_logical);
    check_missing_functions(from_logical);
    let options = ConversionOptions::default();
    let f = UpdateFunction::boolean(call("f", &[]));
    let mut model = model(&[("a", 1, Some(f)), ("b", 1, None)]);
    add_regulation(&mut model, "a", "b");
    assert_eq!(
        reasons(from_logical(&model, &options)),
        [
            "`b`: the variable is regulated, but it has no update function \
             [missing-update-function]",
            "`a`: the format has no uninterpreted functions, such as `f` \
             [function-not-expressible]",
        ]
    );
    let error = from_logical(&model, &options).unwrap_err();
    assert!(
        error
            .to_string()
            .starts_with("the model cannot be converted: `b`: the variable")
    );
}

#[test]
fn the_deepest_functions_are_converted() {
    let function = deepest_function("any(", ")");
    let model = to_logical(&parse(&format!("a, {function}\n")))
        .unwrap()
        .into_value();
    let written = from_logical(&model, &ConversionOptions::default()).unwrap();
    assert_same_behavior(&model, to_logical(written.value()).unwrap().value());
}

#[test]
fn a_variable_with_a_single_level_is_a_constant() {
    let x = function(&[(1, equal("zero", 0))], 0);
    let model = model(&[("zero", 0, None), ("x", 1, Some(x))]);
    let written = from_logical(&model, &ConversionOptions::default()).unwrap();
    let expected = "targets, factors\nzero, 0\nx, !zero\n";
    assert_eq!(written.value().to_string(), expected);
}
