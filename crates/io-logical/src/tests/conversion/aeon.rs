use super::super::random::Random;
use super::super::{at_least, find, function_name, model, name};
use super::{
    add_descriptions, add_regulation, assert_same_behavior, check_common_errors, deepest_function,
    permissive, reasons, report,
};
use crate::aeon::{from_logical, to_logical};
use crate::{
    Annotations, ComparisonOperator, Condition, ConversionOptions, Essentiality, FunctionSymbol,
    Level, LevelExpression, LogicalModel, Property, Regulation, Sign, UpdateFunction,
};
use biodivine_lib_io_aeon::AeonModel;

/// A call in the form that the conversion creates: the arguments are variables where possible.
fn call(function: &str, arguments: &[Condition]) -> Condition {
    let arguments = arguments.iter().cloned();
    let call = LevelExpression::call(
        function_name(function),
        arguments.map(LevelExpression::from_boolean),
    );
    Condition::comparison(call, ComparisonOperator::GreaterOrEqual, Level::ONE)
}

fn parse(file: &str) -> AeonModel {
    file.parse().unwrap_or_else(|error| panic!("{error}"))
}

fn write(model: &LogicalModel) -> String {
    let written = from_logical(model, &ConversionOptions::default());
    written.expect("it can be converted").value().to_string()
}

#[test]
fn a_model_is_the_same_after_writing_and_reading() {
    for seed in 0..500 {
        let original = Random::new(seed).model();
        // The random models use functions with two and three arguments.
        let Ok(written) = from_logical(&original, &permissive()) else {
            continue;
        };
        let expected = original.boolean_encoding();
        let converted = to_logical(&parse(&written.value().to_string())).unwrap();
        assert_same_behavior(&expected, converted.value());
    }
}

#[test]
fn regulations_and_functions_are_kept() {
    let file = "a -> b\nc -|? b\nb -?? c\nb -? b\n$b: a & (f(c, g) | !b)\n$c: true\n";
    let model = to_logical(&parse(file)).unwrap().into_value();
    let describe = |it: &Regulation| (it.sign(), it.essentiality());
    let regulations: Vec<_> = model.regulations().iter().map(describe).collect();
    assert_eq!(
        regulations,
        [
            (Sign::Positive, Essentiality::Essential),
            (Sign::Negative, Essentiality::Unrestricted),
            (Sign::Unrestricted, Essentiality::Unrestricted),
            (Sign::Unrestricted, Essentiality::Essential),
        ]
    );
    let f = call("f", &[at_least("c", 1), call("g", &[])]);
    let expected = Condition::and([at_least("a", 1), Condition::or([f, !at_least("b", 1)])]);
    let function = model.find_variable(&name("b")).unwrap().update_function();
    assert_eq!(function, Some(&UpdateFunction::boolean(expected)));
    assert_eq!(write(&model), file);
}

#[test]
fn operators_are_replaced() {
    let read = |function: &str| {
        let file = parse(&format!("$x: {function}\n$a: a\n$b: b\n"));
        to_logical(&file).unwrap().into_value()
    };
    assert_eq!(read("a ^ b"), read("(a & !b) | (!a & b)"));
    assert_eq!(read("a => b"), read("!a | b"));
    assert_eq!(read("a <=> b"), read("(a & b) | (!a & !b)"));
    assert_eq!(read("True & 1"), read("true"));
    assert_eq!(read("False | 0"), read("false"));
    let xor = vec!["a"; 40].join(" ^ ");
    let error = to_logical(&parse(&format!("$a: {xor}\n"))).unwrap_err();
    assert_eq!(error.reasons()[0].code(), "function-too-large");
}

#[test]
fn missing_regulations_are_added() {
    let c = UpdateFunction::boolean(Condition::and([at_least("a", 1), at_least("b", 1)]));
    let mut model = model(&[
        ("a", 1, None),
        ("b", 1, None),
        ("c", 1, Some(c)),
        ("d", 1, None),
    ]);
    add_regulation(&mut model, "b", "c");
    let expected = "b -?? c\na -?? c\n$c: a & b\n$d: f_d\n";
    assert_eq!(write(&model), expected);
    assert_eq!(
        report(from_logical(&model, &ConversionOptions::default())),
        [
            "`d`: no regulation mentions the variable, so a new uninterpreted function replaces \
             the missing update function [function-added]",
            "`c`: the update function uses `a` without a regulation [regulations-added]",
        ]
    );
}

#[test]
fn inputs_and_unknown_constants_are_different() {
    let file = "c -> b\na -?? a\n$b: c\n$a: a\n";
    let mut model = to_logical(&parse(file)).unwrap().into_value();
    assert!(find(&model, "a").is_input() && !find(&model, "c").is_input());
    assert!(!find(&model, "c").is_fully_specified());
    assert_eq!(write(&model), file);

    model.turn_unknown_constants_into_inputs();
    let inputs = "c -> b\na -?? a\nc -?? c\n$c: c\n$b: c\n$a: a\n";
    assert_eq!(parse(&write(&model)), parse(inputs));

    model.turn_inputs_into_unknown_constants();
    assert_eq!(write(&model), "c -> b\n$b: c\n$a: f_a\n");
}

#[test]
fn unsupported_requirements_are_written_as_unrestricted() {
    let mut model = model(&[("a", 1, None), ("b", 1, None), ("c", 1, None)]);
    for (source, sign, essentiality) in [
        ("a", Sign::Positive, Essentiality::Inessential),
        ("b", Sign::Negative, Essentiality::Unrestricted),
        ("c", Sign::Dual, Essentiality::Essential),
    ] {
        let regulation = Regulation::new(name(source), name("c"))
            .with_sign(sign)
            .with_essentiality(essentiality);
        model.add_regulation(regulation).unwrap();
    }
    assert_eq!(write(&model), "a ->? c\nb -|? c\nc -? c\n");
    assert_eq!(
        report(from_logical(&model, &ConversionOptions::default())),
        [
            "`c`: the inessential regulation by `a` is written as unrestricted \
             [essentiality-changed]",
            "`c`: the sign of the regulation by `c` is written as unrestricted [sign-changed]",
        ]
    );
}

#[test]
fn annotations_belong_to_the_objects_in_their_path() {
    let file = "#!name:Toggle\n#!layout:a:1,2\n#!variable:a:color:red\n\
                #!variable:a:blue\n#!regulation:a:b:source:#`doi:1`#\n#!function:f:kind:unknown\n\
                a -> b\n$b: f(a)\n";
    let mut model = to_logical(&parse(file)).unwrap().into_value();
    let properties = |annotations: &Annotations| {
        let properties = annotations.properties.iter();
        let properties = properties.map(|it| (it.path().join("/"), it.value().to_owned()));
        properties.collect::<Vec<_>>()
    };
    let expect = |annotations: &Annotations, expected: &[(&str, &str)]| {
        let expected = expected
            .iter()
            .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()));
        assert_eq!(properties(annotations), expected.collect::<Vec<_>>());
    };
    assert_eq!(model.name(), Some("Toggle"));
    expect(model.annotations(), &[("layout/a", "1,2")]);
    let of_a = [("color", "red"), ("", "blue")];
    expect(find(&model, "a").annotations(), &of_a);
    expect(model.regulations()[0].annotations(), &[("source", "doi:1")]);
    expect(model.functions()[0].annotations(), &[("kind", "unknown")]);
    assert_eq!(write(&model), file);

    let names = [(name("a"), name("d"))].into();
    model.rename_variables(&names).unwrap();
    let written = write(&model);
    for line in [
        "#!variable:d:color:red\n",
        "#!regulation:d:b:source:#`doi:1`#\n",
    ] {
        assert!(written.contains(line), "{written}");
    }
}

#[test]
fn annotations_of_missing_objects_are_reported() {
    let read = |annotations: &str| {
        let result = to_logical(&parse(&format!("{annotations}a -> b\n$b: f(a)\n"))).unwrap();
        assert_eq!(result.value().annotations(), &Annotations::default());
        report(Ok(result))
    };
    assert_eq!(
        read("#!variable:c:x:1\n"),
        [
            "1 annotation is not included, because the model has no such object: `variable:c` \
             [unknown-annotation-target]"
        ]
    );
    let several = "#!variable:c:x:1\n#!variable:c:y:1\n#!regulation:b:a:x:1\n#!function:a:1\n\
                   #!variable:c\n#!regulation:a:1\n#!variable:f:1\n";
    assert_eq!(
        read(several),
        [
            "7 annotations are not included, because the model has no such object: `variable:c`, \
             `regulation:b:a`, `function:a`, `variable`, `regulation:a`, ... \
             [unknown-annotation-target]"
        ]
    );
}

#[test]
fn annotations_that_are_not_possible_are_reported() {
    let mut model = model(&[("a", 1, Some(UpdateFunction::boolean(Condition::True)))]);
    model.set_name(Some("two\nlines".to_owned()));
    let properties = [
        Property::new(["text"], "one\r\ntwo\n"),
        Property::new(["a`b"], "1"),
        // These would be something else after reading.
        Property::new(["variable", "a", "color"], "red"),
        Property::new(["name"], "x"),
    ];
    model.annotations_mut().properties.extend(properties);
    assert_eq!(write(&model), "#!text:one\n#!text:two\n#!text:\n$a: true\n");
    assert_eq!(
        report(from_logical(&model, &ConversionOptions::default())),
        [
            "the name of the model is not included: `two\nlines` [model-name-dropped]",
            "1 annotation with several lines: each line is a separate annotation \
             [annotations-split]",
            "3 annotations are not included [annotations-dropped]",
        ]
    );
}

#[test]
fn annotations_of_the_model_do_not_move_to_other_objects() {
    let mut model = model(&[
        ("a", 1, None),
        ("b", 1, Some(UpdateFunction::boolean(at_least("a", 1)))),
    ]);
    let property = Property::new(["regulation", "a", "b", "color"], "red");
    model.annotations_mut().properties.push(property);
    let written = from_logical(&model, &permissive()).unwrap();
    let text = written.value().to_string();
    assert!(text.contains("a -?? b") && !text.contains("#!"), "{text}");
    let dropped = "1 annotation is not included [annotations-dropped]";
    assert!(report(Ok(written)).contains(&dropped.to_owned()));
}

#[test]
fn unknown_functions_and_regulations_of_multi_valued_models_are_written() {
    let mut model = model(&[("a", 1, None), ("b", 1, None), ("x", 2, None)]);
    for (source, target, sign) in [
        ("a", "x", Sign::Positive),
        ("x", "b", Sign::Negative),
        ("b", "a", Sign::Dual),
    ] {
        let regulation = Regulation::new(name(source), name(target))
            .with_sign(sign)
            .with_essentiality(Essentiality::Essential);
        model.add_regulation(regulation).unwrap();
    }
    let written = from_logical(&model, &permissive()).unwrap();
    let expected = [
        "a ->? x_b1",
        "a ->? x_b2",
        "x_b1 -| b",
        "$a: f_a(b)",
        "$b: f_b(x_b1, x_b1 & x_b2)",
        "x_b2 -|? b",
        "b -? a",
        "x_b1 ->? x_b1",
        "$x_b1: f_x_b1(a) | x_b1 & x_b2",
        "x_b2 ->? x_b1",
        "x_b1 ->? x_b2",
        "$x_b2: x_b1 & f_x_b1(a) & f_x_b2(a)",
    ];
    let text = written.value().to_string();
    let sorted = |lines: Vec<&str>| {
        let mut lines: Vec<String> = lines.into_iter().map(str::to_owned).collect();
        lines.sort();
        lines
    };
    assert_eq!(sorted(text.lines().collect()), sorted(expected.to_vec()));
    let report = report(Ok(written));
    let message = "a new uninterpreted function replaces the missing update function";
    assert_eq!(
        report[1..4],
        ["a", "b", "x"].map(|name| format!("`{name}`: {message} [function-added]"))
    );
}

#[test]
fn functions_with_several_levels_become_boolean() {
    let call = LevelExpression::call(
        function_name("m"),
        [name("a").into(), at_least("a", 1).into()],
    );
    let condition = Condition::comparison(call, ComparisonOperator::Equal, Level::ONE);
    let mut model = model(&[("a", 1, Some(UpdateFunction::boolean(condition)))]);
    add_regulation(&mut model, "a", "a");
    // This does not change the dynamics, so no option is necessary.
    assert_eq!(
        write(&model),
        "a -?? a\n$a: m_b1(a, false, a) & !(m_b1(a, false, a) & m_b2(a, false, a))\n"
    );
    let report = report(from_logical(&model, &ConversionOptions::default()));
    assert_eq!(report.len(), 1);
    assert!(report[0].ends_with("[boolean-encoding]"), "{report:?}");
}

#[test]
fn names_of_functions_are_changed() {
    let functions = [
        call("a", &[]),
        call("f", &[]),
        call("f g", &[]),
        call("f_g", &[]),
    ];
    let c = UpdateFunction::boolean(Condition::and(functions));
    let model = model(&[("a", 1, None), ("a_2", 1, None), ("c", 1, Some(c))]);
    let written = from_logical(&model, &permissive()).unwrap();
    assert!(
        written
            .value()
            .to_string()
            .contains("$c: a_3 & f & f_g_2 & f_g\n")
    );
    let report = report(Ok(written));
    let renamed = report.iter().filter(|it| it.contains("renamed"));
    assert_eq!(
        renamed.collect::<Vec<_>>(),
        [
            "the new name of the uninterpreted function `a` is `a_3` [function-renamed]",
            "the new name of the uninterpreted function `f g` is `f_g_2` [function-renamed]",
        ]
    );
    let error = from_logical(&model, &ConversionOptions::default()).unwrap_err();
    let codes: Vec<_> = error.reasons().iter().map(|it| it.code()).collect();
    assert_eq!(codes, ["invalid-name", "invalid-name"]);
}

#[test]
fn reports_describe_what_is_different() {
    let file = parse("# One.\n#!a: 1\n#!b: 2\n$a: a ^ b\n");
    assert_eq!(
        report(to_logical(&file)),
        [
            "`a`: `and`, `or` and `not` replace the other operators [operators-replaced]",
            "1 comment is not included [comments-dropped]",
        ]
    );
    let mut model = model(&[("a-b", 1, None), ("zero", 0, None)]);
    add_descriptions(&mut model);
    add_regulation(&mut model, "a-b", "a-b");
    let written = from_logical(&model, &permissive()).unwrap();
    assert_eq!(
        written.value().to_string(),
        "#!name:Model\n#!key:value\na_b -?? a_b\n$zero: false\n"
    );
    assert_eq!(
        report(Ok(written)),
        [
            "`a-b`: the new name is `a_b` [renamed]",
            "1 initial level is not included [initial-levels-dropped]",
            "1 display name is not included [display-names-dropped]",
            "2 history items are not included [history-dropped]",
            "2 annotations are not included [annotations-dropped]",
        ]
    );
}

#[test]
fn the_deepest_functions_are_converted() {
    for open in ["a => (", "f("] {
        let function = deepest_function(open, ")");
        let model = to_logical(&parse(&format!("$a: {function}\n")))
            .unwrap()
            .into_value();
        let written = from_logical(&model, &ConversionOptions::default()).unwrap();
        assert_same_behavior(&model, to_logical(written.value()).unwrap().value());
    }
}

#[test]
fn functions_are_declared_in_the_order_of_their_use() {
    let file: AeonModel = "$a: g(f(a), h) | f(b)\na -> a\nb -> a\n$b: h => f(k)\n"
        .parse()
        .unwrap();
    let mut model = to_logical(&file).unwrap().into_value();
    let functions = model
        .functions()
        .iter()
        .map(|it| (it.name().as_str(), it.arity()));
    let expected = [("g", 2), ("f", 1), ("h", 0), ("k", 0)];
    assert_eq!(functions.collect::<Vec<_>>(), expected);
    assert_eq!(model.validate(), Ok(vec![]));

    let unused = FunctionSymbol::new(function_name("not valid"), [2], 2).unwrap();
    model.add_function(unused).unwrap();
    let report = report(from_logical(&model, &ConversionOptions::default()));
    let message = "1 unused uninterpreted function is not included [functions-dropped]";
    assert!(report.iter().any(|it| it == message), "{report:?}");
    assert!(!report.iter().any(|it| it.contains("not valid")));
}

#[test]
fn errors_describe_what_is_not_possible() {
    check_common_errors(from_logical);
    let one = at_least("a", 1);
    let calls = [call("f", &[]), call("f", &[one])];
    let a = UpdateFunction::boolean(Condition::or(calls));
    let model = model(&[("a", 1, Some(a))]);
    let expected = "`a`: the update function of `a` uses the function `f` with the wrong number of \
                    arguments (1 instead of 0) [wrong-argument-count]";
    assert_eq!(
        reasons(from_logical(&model, &ConversionOptions::default())),
        [expected]
    );
}
