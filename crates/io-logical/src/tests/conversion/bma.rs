use super::super::random::Random;
use super::super::{at_least, call, equal, function, model, name, selected, states};
use super::{
    add_descriptions, add_regulation, assert_same_behavior, check_level_expressions, reasons,
    report,
};
use crate::bma::{from_logical, to_logical};
use crate::{
    Condition, ConversionOptions, Essentiality, Level, LogicalModel, Regulation, Sign,
    UpdateFunction,
};
use biodivine_lib_io_bma::update_function::{
    AggregateFn, BmaExpressionNodeData, BmaUpdateFunction, Literal,
};
use biodivine_lib_io_bma::{
    BmaLayout, BmaModel, BmaNetwork, BmaRelationship, BmaVariable, Decimal, Formula,
    RelationshipType, Validation,
};
use std::collections::BTreeMap;

type Range = (u32, u32);

/// A network without a layout. Variables have a name, a range and a function, and the ids 1, 2, and
/// so on. An empty text means that there is no function.
fn network(variables: &[(&str, Range, &str)], relationships: &[(u32, u32, &str)]) -> BmaModel {
    let parse = |text: &str| match BmaUpdateFunction::parse_optional_with_hint(text, &[])? {
        Ok(function) => Some(Formula::Valid(function)),
        Err(error) => Some(Formula::Invalid(error)),
    };
    let variables = variables.iter().zip(1..).map(|((name, range, text), id)| {
        BmaVariable::from_parts(id, (*name).to_owned(), *range, parse(text))
    });
    let relationships = relationships
        .iter()
        .zip(1..)
        .map(|((source, target, kind), id)| {
            BmaRelationship::new(id, *source, *target, relationship_type(kind))
        });
    let network = BmaNetwork::new(variables.collect(), relationships.collect());
    BmaModel::new(network, BmaLayout::default(), BTreeMap::new())
}

fn relationship_type(kind: &str) -> RelationshipType {
    match kind {
        "Activator" => RelationshipType::Activator,
        "Inhibitor" => RelationshipType::Inhibitor,
        other => RelationshipType::Unknown(other.to_owned()),
    }
}

fn read(file: &BmaModel) -> LogicalModel {
    let result = to_logical(file).unwrap_or_else(|error| panic!("{error}"));
    result.into_value()
}

fn write(model: &LogicalModel) -> BmaModel {
    let result = from_logical(model, &ConversionOptions::default());
    let written = result
        .unwrap_or_else(|error| panic!("{error}"))
        .into_value();
    let text = written.to_json_string().unwrap();
    assert_eq!(BmaModel::from_json_string(&text).unwrap(), written);
    written
}

fn functions(file: &BmaModel) -> Vec<String> {
    let variables = file.network().variables().iter();
    variables.map(BmaVariable::formula_string).collect()
}

/// Checks that the BMA library selects the same levels as the common model.
fn assert_same_evaluation(file: &BmaModel, model: &LogicalModel) {
    let mut network = file.network().clone();
    network.populate_missing_functions();
    let variables: Vec<_> = network.variables().iter().zip(model.variables()).collect();
    for state in states(model) {
        let levels = variables
            .iter()
            .map(|(old, new)| (old.id(), state[new.name()].value() + old.min_level()));
        let levels = levels.collect();
        for (old, new) in &variables {
            let expected = network.evaluate(old.id(), &levels).unwrap() - old.min_level();
            let function = old.formula_string();
            assert_eq!(
                selected(new, &state).value(),
                expected,
                "{function} in {levels:?}"
            );
        }
    }
}

#[test]
fn functions_select_the_same_levels_as_in_bma() {
    let functions = [
        "",
        "2",
        "-1",
        "var(1)",
        "1 - var(1)",
        "var(1) + var(2)",
        "var(1) - var(2) + 1",
        "var(1) * var(2)",
        "var(1) * (1 - var(2)) + (1 - var(1)) * var(2)",
        "(var(1) - 1) * (var(2) - 1)",
        "abs(var(1) - var(2))",
        "abs(2 * var(1) - 1)",
        "var(1) / (var(2) + 1)",
        "avg(var(1), var(2), 1)",
        "avg(var(1), var(2), 1/3)",
        "ceil(var(1) / 2) + floor(var(2) / 2)",
        "min(var(1), 2 - var(2), 1 + var(2))",
        "max(min(var(1), 1), var(2) - var(1), 0)",
        "min(max(var(1), var(2)), 5 - var(1))",
        "3 * var(1) - var(2) * var(2) / 2",
        "var(1) * 100 - 50",
    ];
    let ranges = [(0, 1), (0, 3), (1, 3), (2, 2)];
    for function in functions {
        for a in ranges {
            for b in ranges {
                for c in [(0, 1), (0, 2), (1, 4), (3, 3)] {
                    let variables = [("a", a, "1"), ("b", b, "0"), ("c", c, function)];
                    let relationships = [(1, 3, "Activator"), (2, 3, "Inhibitor")];
                    let file = network(&variables, &relationships);
                    let model = read(&file);
                    assert_same_evaluation(&file, &model);
                    assert_same_behavior(&model, &read(&write(&model)));
                }
            }
        }
    }
}

#[test]
fn a_model_is_the_same_after_writing_and_reading() {
    for seed in 0..500 {
        let original = Random::new(seed).model_without_calls();
        let written = write(&original);
        assert_same_evaluation(&written, &original);
        let converted = read(&written);
        assert_same_behavior(&original, &converted);
        // The first conversion simplifies the conditions, and the second one keeps them.
        assert_same_behavior(&converted, &read(&write(&converted)));
        assert_eq!(
            converted.regulations(),
            read(&write(&converted)).regulations()
        );
    }
}

#[test]
fn conditions_are_short() {
    let read_last = |last: Range, function: &str| {
        let variables = [
            ("a", (0, 1), "0"),
            ("b", (0, 4), "0"),
            ("c", last, function),
        ];
        let model = read(&network(&variables, &[]));
        model.variables()[2].update_function().unwrap().clone()
    };
    let [a, b] = [at_least("a", 1), at_least("b", 2)];
    let is_ab = Condition::and([a.clone(), b.clone()]);
    let cases = [
        (
            "max(max(var(1), var(2)), 0)",
            Condition::or([a.clone(), b.clone()]),
        ),
        (
            "min(var(1), 1 - var(1))",
            Condition::and([a.clone(), !a.clone()]),
        ),
        ("var(1) - var(1) * var(1)", Condition::False),
        ("var(1) * ceil(var(2) - 1/4)", is_ab),
        ("1 - ceil(var(2))", !at_least("b", 1)),
        ("floor(var(2))", at_least("b", 4)),
        (
            "var(1) + var(1) + 2 * floor(var(2)) - 1",
            Condition::or([at_least("b", 4), a.clone()]),
        ),
    ];
    for (text, condition) in cases {
        let actual = read_last((0, 1), text).selects_at_least(Level::ONE);
        // The order of the parts depends on the order of the variables.
        let expected = match (&actual, condition) {
            (Condition::Or(parts), Condition::Or(mut expected)) if parts[0] != expected[0] => {
                expected.reverse();
                Condition::Or(expected)
            }
            (_, condition) => condition,
        };
        assert_eq!(actual, expected, "{text}");
    }
    // The condition of a level does not repeat the conditions of the higher levels.
    let expected = function(&[(2, a.clone()), (1, at_least("b", 1))], 0);
    assert_eq!(
        read_last((0, 2), "max(2 * ceil(var(1) / 2), ceil(var(2) / 2))"),
        expected
    );
}

#[test]
fn functions_are_readable() {
    let [a, b] = [at_least("a", 1), at_least("b", 1)];
    let [low, middle, high] = [equal("m", 0), equal("m", 1), equal("m", 2)];
    let c = function(&[(2, Condition::and([a.clone(), !b.clone()])), (1, b)], 0);
    let d = function(&[(0, a.clone()), (2, middle.clone())], 1);
    let mut model = model(&[
        ("a", 1, None),
        ("b", 1, Some(UpdateFunction::boolean(low))),
        ("m", 2, Some(c)),
        ("n", 2, Some(d)),
        (
            "o",
            1,
            Some(UpdateFunction::boolean(Condition::or([middle, high]))),
        ),
        ("p", 2, Some(function(&[(1, a), (1, at_least("m", 3))], 1))),
        ("zero", 0, None),
    ]);
    model.turn_unknown_constants_into_inputs();
    let written = write(&model);
    assert_eq!(
        functions(&written),
        [
            "var(1)",
            "(1 - min((2 * var(3)), 1))",
            "max((2 * min(min(var(1), 1), (1 - min(var(2), 1)))), min(var(2), 1))",
            "max((2 * min((1 - min(var(1), 1)), min(var(3), 1), \
             (1 - max((var(3) - 1), 0)))), (1 - min(var(1), 1)))",
            "max(min(min((2 * var(3)), 1), (1 - max(((2 * var(3)) - 1), 0))), \
             max(((2 * var(3)) - 1), 0))",
            "1",
            "0",
        ]
    );
    assert_same_evaluation(&written, &model);
}

#[test]
fn names_are_unique() {
    let boolean = |name| (name, (0, 1), "1");
    let file = network(&["a", "", "a", "a_2", "a", "", "var_2"].map(boolean), &[]);
    let result = to_logical(&file).unwrap();
    let variables = result.value().variables().iter();
    let names: Vec<_> = variables
        .map(|it| (it.name().as_str(), it.display_name()))
        .collect();
    let expected = [
        ("a", None),
        ("var_2_2", None),
        ("a_3", Some("a")),
        ("a_2", None),
        ("a_5", Some("a")),
        ("var_6", None),
        ("var_2", None),
    ];
    assert_eq!(names, expected);
    let report = report(Ok(result));
    assert_eq!(
        report[..2],
        [
            "`var_2_2`: the variable with the id 2 has no name, so the new name is `var_2_2` \
             [renamed]",
            "`a_3`: another variable also has the name `a`, so the new name is `a_3` [renamed]",
        ]
    );
    // The format allows any name.
    let model = model(&[("7 (κ)", 1, None)]);
    assert_eq!(read(&write(&model)).variables()[0].name(), &name("7 (κ)"));
}

#[test]
fn relationships_are_regulations() {
    let boolean = |name| (name, (0, 1), "0");
    let relationships = [
        (1, 3, "Activator"),
        (2, 3, "Inhibitor"),
        (2, 3, "Activator"),
        (3, 3, "Other"),
    ];
    let result = to_logical(&network(&["a", "b", "c"].map(boolean), &relationships)).unwrap();
    let signs: Vec<Sign> = result
        .value()
        .regulations()
        .iter()
        .map(Regulation::sign)
        .collect();
    assert_eq!(signs, [Sign::Positive, Sign::Dual, Sign::Unrestricted]);
    let written = write(result.value());
    let relationships = written.network().relationships().iter();
    let types: Vec<_> = relationships
        .map(BmaRelationship::relationship_type)
        .collect();
    let (activator, inhibitor) = (RelationshipType::Activator, RelationshipType::Inhibitor);
    assert_eq!(
        types,
        [activator.clone(), activator.clone(), inhibitor, activator]
    );
    assert_eq!(
        report(Ok(result)),
        [
            "`c`: the relationship with `c` has the type `Other`, so its sign is unrestricted \
             [sign-changed]",
            "`c`: several regulations by `b` are one regulation [regulations-merged]",
        ]
    );
}

#[test]
fn missing_signs_follow_from_the_function() {
    let parts = [at_least("a", 1), !at_least("b", 1), equal("m", 1)];
    let c = UpdateFunction::boolean(Condition::and(parts));
    let mut model = model(&[
        ("a", 1, None),
        ("b", 1, None),
        ("m", 2, None),
        ("c", 1, Some(c)),
    ]);
    add_regulation(&mut model, "b", "c");
    let regulation = Regulation::new(name("a"), name("c"))
        .with_essentiality(Essentiality::Essential)
        .with_sign(Sign::Positive);
    model.add_regulation(regulation).unwrap();
    let result = from_logical(&model, &ConversionOptions::default()).unwrap();
    let regulations = read(result.value()).regulations().to_vec();
    let signs = regulations.iter().filter(|it| it.target() == &name("c"));
    let signs: Vec<_> = signs.map(|it| (it.source().as_str(), it.sign())).collect();
    assert_eq!(
        signs,
        [
            ("b", Sign::Negative),
            ("a", Sign::Positive),
            ("m", Sign::Dual)
        ]
    );
    // The library agrees with the signs, and there are no other problems.
    assert_eq!(result.value().validate().unwrap(), []);
    let report = report(Ok(result));
    assert_eq!(
        report[0],
        "`a`: the variable is an unknown constant, which the format cannot express, so it is written \
         as an input [unknown-constant-as-input]"
    );
    assert_eq!(
        report[3..],
        [
            "1 essentiality statement is not included [essentiality-dropped]",
            "`c`: the sign of the regulation by `b` is unrestricted, so it follows from the update \
             function [sign-changed]",
            "`c`: the update function uses `m` without a regulation [regulations-added]",
        ]
    );
}

#[test]
fn reports_describe_what_is_different() {
    let mut file = network(&[("a", (2, 4), "var(1)"), ("k", (3, 3), "")], &[]);
    file.network_mut().set_name("Example");
    file.metadata_mut()
        .insert("version".to_owned(), "1".to_owned());
    file.layout_mut().set_zoom_level(Some(Decimal::ONE));
    let result = to_logical(&file).unwrap();
    assert_eq!(result.value().name(), Some("Example"));
    assert_eq!(write(result.value()).network().name(), "Example");
    let k = &result.value().variables()[1];
    assert_eq!(k.max_level(), Level::ZERO);
    assert_eq!(k.update_function(), Some(&function(&[], 0)));
    assert_eq!(
        report(Ok(result)),
        [
            "`a`: the levels 2 to 4 become 0 to 2 [range-shifted]",
            "`k`: the levels 3 to 3 become 0 to 0 [range-shifted]",
            "1 layout element is not included [layout-dropped]",
            "1 metadata field is not included [metadata-dropped]",
        ]
    );
    let mut model = model(&[("a", 1, Some(function(&[], 1)))]);
    add_descriptions(&mut model);
    assert_eq!(
        report(from_logical(&model, &ConversionOptions::default())),
        [
            "1 initial level is not included [initial-levels-dropped]",
            "1 display name is not included [display-names-dropped]",
            "2 history items are not included [history-dropped]",
            "2 annotations are not included [annotations-dropped]",
        ]
    );
}

#[test]
fn a_layout_is_written() {
    let names: Vec<String> = (0..17).map(|it| format!("v{it}")).collect();
    let variables: Vec<_> = names.iter().map(|it| (it.as_str(), 1, None)).collect();
    let mut original = model(&variables);
    original.annotations_mut().notes = vec!["One.".to_owned(), "Two.".to_owned()];
    let first = original.variables[0].annotations_mut();
    first.notes.push("A gene.".to_owned());
    let written = write(&original);
    assert_eq!(written.validate().unwrap(), []);
    let layout = written.layout();
    // 16 variables fit into one cell of the canvas.
    assert_eq!(layout.containers()[0].size(), 2);
    let positions: Vec<_> = layout.variables().iter().map(|it| it.position()).collect();
    let position = |x: u32, y: u32| (Decimal::from(x), Decimal::from(y));
    assert_eq!(positions[0], position(281, 315));
    assert_eq!(positions[7], position(715, 315));
    assert_eq!(positions[8], position(281, 385));

    let converted = read(&written);
    assert_eq!(converted.annotations().notes, ["One.\n\nTwo."]);
    assert_eq!(converted.variables()[0].annotations().notes, ["A gene."]);
}

#[test]
fn errors_describe_what_is_not_possible() {
    let mut file = network(
        &[
            ("a", (3, 1), "var(9)"),
            ("b", (0, 2000), "var("),
            ("c", (0, 1), "1"),
        ],
        &[(1, 8, "Activator"), (8, 1, "Activator")],
    );
    let duplicate = BmaVariable::new_boolean(3, "d", None);
    file.network_mut().variables_mut().push(duplicate);
    assert_eq!(
        reasons(to_logical(&file)),
        [
            "`a`: the lowest level 3 is higher than the highest level 1 [invalid-range]",
            "`b`: the range from 0 to 2000 has more than 100 steps [too-many-levels]",
            "`d`: another variable also has the id 3 [duplicate-variable]",
            "`a`: the update function uses the id 9, which does not exist [unknown-variable]",
            "`b`: Invalid expression `var(`: No identifier found in `var` expression at position \
             `4` [invalid-function]",
            "`a`: the relationship from the id 1 to the id 8 uses a variable that does not exist \
             [unknown-variable]",
            "`a`: the relationship from the id 8 to the id 1 uses a variable that does not exist \
             [unknown-variable]",
        ]
    );

    let huge = ["2000000000"; 4].join(" * ");
    let file = network(
        &[
            ("a", (0, 1), "1 / var(1)"),
            ("b", (0, 1), "var(1) / (var(1) - var(1))"),
            ("c", (0, 1), &huge),
        ],
        &[],
    );
    let result = reasons(to_logical(&file));
    assert_eq!(result.len(), 3);
    assert_eq!(
        result[0],
        "`a`: the function divides by zero [evaluation-failed]"
    );
    let empty = BmaExpressionNodeData::Aggregation(AggregateFn::Max, Vec::new());
    let mut file = network(&[("a", (0, 1), "")], &[]);
    file.network_mut().variables_mut()[0].set_formula(Some(empty.into()));
    let expected = "`a`: the aggregation `max` requires at least one argument [evaluation-failed]";
    assert_eq!(reasons(to_logical(&file)), [expected]);
    let variable = || BmaExpressionNodeData::Terminal(Literal::Var(1)).into();
    let empty = BmaExpressionNodeData::Aggregation(AggregateFn::Max, Vec::new()).into();
    let repeated = vec![variable(), variable(), empty];
    let repeated = BmaExpressionNodeData::Aggregation(AggregateFn::Max, repeated);
    file.network_mut().variables_mut()[0].set_formula(Some(repeated.into()));
    assert_eq!(reasons(to_logical(&file)), [expected]);

    let a = UpdateFunction::boolean(!call("f", &[]));
    let mut model = model(&[("a", 1, Some(a)), ("b", 1, None)]);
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
    let b = UpdateFunction::boolean(at_least("x", 1));
    model.set_update_function(&name("b"), Some(b)).unwrap();
    let error = from_logical(&model, &ConversionOptions::default()).unwrap_err();
    assert_eq!(error.reasons()[0].code(), "unknown-variable");
}

#[test]
fn impossible_divisions_by_zero_are_ignored() {
    // Both operands of the maximum can be zero, but not in the same state.
    let function = "3 / max(1 - var(1), var(1))";
    let file = network(&[("a", (0, 1), "0"), ("b", (0, 4), function)], &[]);
    assert_same_evaluation(&file, &read(&file));
}

#[test]
fn functions_can_have_many_constants() {
    let formula = format!("avg({}var(1), var(2))", "1, ".repeat(20_000));
    let file = network(&[("a", (0, 1), &formula), ("b", (0, 1), "var(1)")], &[]);
    assert!(to_logical(&file).is_ok());
}

#[test]
fn large_functions_are_limited() {
    let too_large = |file: &BmaModel| {
        let error = to_logical(file).unwrap_err();
        assert_eq!(error.reasons()[0].code(), "function-too-large");
    };
    // The default function of BMA for many activators.
    let names: Vec<String> = (0..201).map(|it| format!("v{it}")).collect();
    let variables: Vec<_> = names.iter().map(|it| (it.as_str(), (0, 1), "")).collect();
    let activators: Vec<_> = (2..=201).map(|source| (source, 1, "Activator")).collect();
    too_large(&network(&variables, &activators));
    let few = network(&variables[..11], &activators[..10]);
    assert_same_evaluation(&few, &read(&few));

    // These functions have many repeated variables, and the first one can divide by zero.
    let long = vec!["var(1)"; 10_000].join(" + ");
    for function in [format!("1 / ({long})"), format!("{long} * var(1)")] {
        too_large(&network(&[("a", (0, 100), &function)], &[]));
    }

    let terms: Vec<_> = (0..10_000)
        .map(|it| (it % 100 + 1, equal("a", it % 101)))
        .collect();
    let mut model = model(&[("a", 100, None), ("b", 100, Some(function(&terms, 0)))]);
    let error = from_logical(&model, &ConversionOptions::default()).unwrap_err();
    assert_eq!(error.reasons()[0].code(), "function-too-large");
    // An input with the highest number of levels is possible.
    model.remove_variable(&name("b"));
    assert_eq!(read(&write(&model)).variables()[0].max_level().value(), 100);
}

#[test]
fn long_and_deep_functions_are_converted() {
    let nest = |depth: usize, open: &str, close: &str| {
        let function = format!("{}var(1){}", open.repeat(depth), close.repeat(depth));
        network(&[("a", (0, 1), &function), ("b", (0, 1), "0")], &[])
    };
    // There is no limit for operators that do not need deeper conditions.
    let chain = nest(100_000, "max(var(2), ", ")");
    let model = read(&chain);
    let function = model.variables()[0].update_function().unwrap();
    assert_eq!(function.terms()[0].condition().children().len(), 100_001);
    assert_eq!(read(&write(&model)).variables(), model.variables());

    let open = "max(var(2), min(var(1), ";
    let deepest = nest(249, open, "))");
    let model = read(&deepest);
    assert_same_evaluation(&deepest, &model);
    assert_same_behavior(&model, &read(&write(&model)));
    let error = to_logical(&nest(10_000, open, "))")).unwrap_err();
    assert_eq!(error.reasons()[0].code(), "function-too-large");
}

#[test]
fn levels_of_functions_and_conditions_are_written_if_possible() {
    check_level_expressions(from_logical);
}
