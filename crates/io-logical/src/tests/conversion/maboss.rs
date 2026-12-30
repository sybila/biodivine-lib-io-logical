use super::super::random::Random;
use super::super::{at_least, call, equal, find, model, name};
use super::{
    add_descriptions, add_regulation, assert_same_behavior, check_common_errors,
    check_missing_functions, deepest_function, permissive, reasons, report,
};
use crate::maboss::{from_logical, to_logical};
use crate::{
    Condition, Conversion, ConversionError, ConversionOptions, Level, LogicalModel, UpdateFunction,
};
use biodivine_lib_io_core::Expression;
use biodivine_lib_io_maboss::{BndModel, RunConfigModel};

fn read(network: &str, config: &str) -> Result<Conversion<LogicalModel>, ConversionError> {
    let network: BndModel = network.parse().unwrap_or_else(|error| panic!("{error}"));
    let config: RunConfigModel = config.parse().unwrap_or_else(|error| panic!("{error}"));
    to_logical(&network, &config)
}

/// Writes the model, and reads the text of both files again.
fn write_and_read(model: &LogicalModel) -> LogicalModel {
    let written = from_logical(model, &permissive()).unwrap_or_else(|error| panic!("{error}"));
    let (network, config) = written.value();
    let result = read(&network.to_string(), &config.to_string());
    result
        .unwrap_or_else(|error| panic!("{error}"))
        .into_value()
}

/// The update function of the node `x`, which has the given attributes. The other nodes are `a`,
/// `b` and `c`.
fn condition(attributes: &str) -> Condition {
    let network = format!("node x {{ {attributes} }} node a {{}} node b {{}} node c {{}}");
    let model = read(&network, "$up = 10; $down = 0.5; $zero = 0;").unwrap();
    let function = model.value().variables()[0].update_function();
    let function = function.expect("the node has attributes");
    function.selects_at_least(Level::ONE)
}

#[test]
fn a_model_is_the_same_after_writing_and_reading() {
    for seed in 0..500 {
        let original = Random::new(seed).model_without_calls();
        let expected = original.boolean_encoding();
        let converted = write_and_read(&original);
        assert_same_behavior(&expected, &converted);
        for variable in expected.variables() {
            if variable.max_level() == Level::ONE && variable.is_input() {
                assert!(find(&converted, variable.name().as_str()).is_input());
            }
        }
    }
}

#[test]
fn rates_have_the_form_of_the_logic() {
    let [x, a, b, c] = ["x", "a", "b", "c"].map(|name| at_least(name, 1));
    let logic = Condition::and([a.clone(), Condition::or([!b.clone(), x.clone()])]);
    for attributes in [
        "logic = a & (!b | x);",
        "logic = a & (!b | x); rate_up = @logic ? $up : 0; rate_down = @logic ? 0 : $down;",
        "logic = a & (!b | x); rate_up = $up * @logic; rate_down = !@logic * $down;",
        "rate_up = (a & (!b | x)) ? 1 : 0; rate_down = a & (!b | x) ? 0 : 1;",
        "logic = @other; other = a & (!b | x); rate_up = @logic; rate_down = $down * (1 - @other);",
        // The rates have another form, but they are the same function.
        "logic = a & (!b | x); rate_up = a - a * b; rate_down = (@logic ? 0 : 1) + (a ? 0 : 1);",
    ] {
        assert_eq!(condition(attributes), logic, "{attributes}");
    }

    // The rates are not the same function as `logic`.
    let keeps = "logic = a; rate_up = @logic ? $up : 0; rate_down = $zero;";
    assert_eq!(condition(keeps), Condition::or([x.clone(), a.clone()]));
    assert_eq!(condition("logic = a; rate_up = 0; rate_down = 0;"), x);
    assert_eq!(
        condition("rate_up = a;"),
        Condition::or([x.clone(), a.clone()])
    );
    assert_eq!(
        condition("rate_up = x ? b : 1; rate_down = 0;"),
        Condition::True
    );
    let stays = Condition::and([x.clone(), !c.clone()]);
    let starts = Condition::and([!x, a.clone(), b.clone()]);
    let expected = Condition::or([stays, starts]);
    assert_eq!(condition("rate_up = a & b; rate_down = c;"), expected);
}

#[test]
fn numbers_are_turned_into_conditions() {
    let [a, b, c] = ["a", "b", "c"].map(|name| at_least(name, 1));
    let both = Condition::and([a.clone(), b.clone()]);
    let any = Condition::or([a.clone(), b.clone()]);
    let only_one = Condition::or([
        Condition::and([a.clone(), !b.clone()]),
        Condition::and([!a.clone(), b.clone()]),
    ]);
    for (logic, expected) in [
        ("2.5", Condition::True),
        ("$zero", Condition::False),
        ("log(1) + 1 > 1", Condition::False),
        ("(a ? 10 : 5) > 7", a.clone()),
        ("(a ? 10 : 5) > 2", Condition::True),
        ("7 > (a ? 10 : 5)", !a.clone()),
        ("-(a ? 3 : 0) + 1 >= 0", !a.clone()),
        ("a ? b : 0", both.clone()),
        ("a ? b : 1", Condition::or([!a.clone(), b.clone()])),
        ("a ? 0 : b", Condition::and([!a.clone(), b.clone()])),
        ("a ? 1 : b", any.clone()),
        ("a ? b : b", b.clone()),
        ("a ^ b", only_one.clone()),
        ("(a ^ b) == 0", !only_one),
        ("a * b", both.clone()),
        ("a + b", any),
        ("a * 0.6 + b * 0.5 > 1", both),
        ("exp(a, 2) > 1", a.clone()),
        ("a >= a", Condition::True),
    ] {
        assert_eq!(condition(&format!("logic = {logic};")), expected, "{logic}");
    }
    let either = Condition::or([Condition::and([a.clone(), b]), Condition::and([!a, c])]);
    assert_eq!(condition("logic = a ? b : c;"), either);
}

#[test]
fn initial_values_are_read() {
    let config =
        "$p = 0.25; a.istate = $p; b.ISTATE = 0; c.istate = -1; d.istate = 1; d.istate = 0;
        [e, f].istate = 0.5 [1, 0], 0.5 [1, 1], 0 [0, 0]; [g].istate = 0 [1];
        unknown.istate = 1; h.istate = 1; h.istate = $q; [i].istate = 1 [0, 1];
        [i].istate = $q [0], 1 [1]; j.istate = 1e308 * 1e308;
        [k].istate = 1 [-1]; [l].istate = 0 [0], 0 [1];
        [m].istate = 1 [1], -1 [0];";
    let names = [
        "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m",
    ];
    let network = names.map(|name| format!("node {name} {{}}\n")).concat();
    let model = read(&network, config).unwrap();
    let levels = model.value().variables().iter();
    let levels: Vec<_> = levels
        .map(|it| it.initial_level().map(Level::value))
        .collect();
    let expected = [1, 0, 2, 0, 1, 2, 1, 1, 2, 2, 2, 2, 2];
    assert_eq!(levels, expected.map(|level| (level < 2).then_some(level)));
    assert_eq!(
        report(Ok(model)),
        [
            "2 random initial values are not included [random-initial-values-dropped]",
            "8 invalid initial values are not included [invalid-initial-values-dropped]",
            "1 parameter is not included [parameters-dropped]",
        ]
    );
}

#[test]
fn reports_describe_what_is_different() {
    let network = "// One.
        node a { /* Two. */ logic = b; rate_up = 1; rate_down = 0; description = \"A\"; logic = \"A\"; }
        b : a ^ b;";
    let config = "$x = 1; max_time = 5; a.is_internal = 1; a.schedule = 5: 1; // Three.";
    assert_eq!(
        report(read(network, config)),
        [
            "`a`: the update function is from the rates, because the attribute `logic` is a \
             different function [logic-disagrees]",
            "`b`: `and`, `or` and `not` replace the other operators [operators-replaced]",
            "2 rates are not included [rates-dropped]",
            "2 attributes are not included [attributes-dropped]",
            "1 parameter is not included [parameters-dropped]",
            "3 settings are not included [settings-dropped]",
            "3 comments are not included [comments-dropped]",
        ]
    );

    let network = "#!name:A\nnode a { //#!variable:a:color:red\n }";
    let converted = read(network, "//#!run:5").unwrap();
    assert!(converted.report().is_empty());
    assert_eq!(converted.value().name(), Some("A"));
    let written = from_logical(converted.value(), &permissive()).unwrap();
    let expected = "//#!name:A\n//#!run:5\n//#!variable:a:color:red\nnode a {\n}\n";
    assert_eq!(written.value().0.to_string(), expected);
    assert_eq!(
        report(read("#!variable:b:color:red\nnode a {}", "")),
        [
            "1 annotation is not included, because the model has no such object: `variable:b` \
             [unknown-annotation-target]"
        ]
    );

    // The report does not depend on the values of the conditional expression.
    for (logic, is_changed) in [
        ("a ? 1 : b", true),
        ("a ? b : 0", true),
        ("a ? 1 : 0", false),
    ] {
        let network = format!("node a {{}} node b {{ logic = {logic}; }}");
        let entries = report(read(&network, ""));
        let is_reported = entries.iter().any(|it| it.contains("[operators-replaced]"));
        assert_eq!(is_reported, is_changed, "{logic}");
    }

    let function = UpdateFunction::boolean(equal("NOT", 0));
    let mut model = model(&[
        ("NOT", 1, None),
        ("true", 1, Some(function)),
        ("zero", 0, None),
    ]);
    add_descriptions(&mut model);
    add_regulation(&mut model, "NOT", "true");
    let written = from_logical(&model, &permissive()).unwrap();
    let rates = |name: &str| {
        format!("  rate_up = @logic ? $u_{name} : 0;\n  rate_down = @logic ? 0 : $d_{name};\n}}\n")
    };
    let expected = format!(
        "//#!name:Model\n//#!key:value\nnode _NOT {{\n}}\nnode _true {{\n  logic = !_NOT;\n{}node zero {{\n  logic = 0;\n{}",
        rates("_true"),
        rates("zero"),
    );
    let (network, config) = written.value();
    assert_eq!(network.to_string(), expected);
    assert_eq!(
        config.to_string(),
        "$u__true = 1;\n$d__true = 1;\n$u_zero = 1;\n$d_zero = 1;\n_NOT.istate = 1;\n"
    );
    assert_eq!(
        report(Ok(written)),
        [
            "`NOT`: the variable is an unknown constant, which the format cannot express, so \
             it is written as an input [unknown-constant-as-input]",
            "`NOT`: the new name is `_NOT` [renamed]",
            "`true`: the new name is `_true` [renamed]",
            "1 regulation is not included [regulations-dropped]",
            "1 display name is not included [display-names-dropped]",
            "2 history items are not included [history-dropped]",
            "2 annotations are not included [annotations-dropped]",
        ]
    );
}

#[test]
fn large_functions_are_compared_by_their_form() {
    let names: Vec<String> = (0..40).map(|index| format!("n{index}")).collect();
    let nodes: String = names.iter().map(|it| format!("node {it} {{}}\n")).collect();
    let all = names.join(" & ");
    let rates = "rate_up = @logic ? 2 : 0; rate_down = @logic ? 0 : 2;";
    let network = format!("node x {{ logic = {all}; {rates} }}\n{nodes}");
    assert_eq!(
        report(read(&network, "")),
        ["2 rates are not included [rates-dropped]"]
    );
    let network = format!("node x {{ logic = {all}; rate_up = {all}; }}\n{nodes}");
    let network = network.replace("rate_up = n0 &", "rate_up = n1 &");
    assert_eq!(
        report(read(&network, ""))[0],
        "`x`: the update function is from the rates, and the attribute `logic` can be a different \
         function [logic-not-compared]"
    );

    // These sums have too many states.
    let message = "the common model does not have some operators of the function, and the function \
                   is too large to write it without them [function-too-large]";
    for count in [27, 40] {
        let network = format!(
            "node x {{ rate_up = {}; }}\n{nodes}",
            names[..count].join(" + ")
        );
        assert_eq!(reasons(read(&network, "")), [format!("`x`: {message}")]);
    }
    let xor = vec!["n0"; 40].join(" ^ ");
    let error = read(&format!("x : {xor}; n0 : 1;"), "").unwrap_err();
    assert_eq!(error.reasons()[0].code(), "function-too-large");
}

#[test]
fn the_deepest_functions_are_converted() {
    let limit = Expression::MAX_DEPTH;
    // The rates of a node are a part of its function, so they cannot have the highest depth.
    let shorten = |function: String, open: &str| {
        let function = function.replacen(open, "", 6);
        function.replacen(')', "", 6)
    };
    for open in ["!(a & ", "a & !(", "1 + -("] {
        let half = deepest_function(open, ")");
        let count = open.matches(['&', '!', '+', '-']).count();
        let half = half.replacen(open, "", limit - limit / count);
        let half = half.replacen(')', "", limit - limit / count);
        let function = shorten(half, open);
        let model = read(&format!("a : {function};"), "").unwrap().into_value();
        assert_same_behavior(&model, &write_and_read(&model));
    }

    // Each of these conditionals adds two levels to the condition.
    let nested = |depth: usize| {
        let open = "(a ? b : ".repeat(depth);
        format!(
            "a : {open}b{}; b : !{open}a{};",
            ")".repeat(depth),
            ")".repeat(depth)
        )
    };
    assert!(read(&nested(200), "").is_ok());
    let error = read(&nested(limit - 10), "").unwrap_err();
    assert_eq!(error.reasons()[0].code(), "function-too-large");
}

#[test]
fn errors_describe_what_is_not_possible() {
    let network = "node a { rate_up = $u + $v; } node b { rate_up = $u; rate_down = $w * $x; }";
    assert_eq!(
        reasons(read(network, "$x = 1;")),
        [
            "`a`: the parameter `$u` has no value [missing-parameter]",
            "`a`: the parameter `$v` has no value [missing-parameter]",
            "`b`: the parameter `$w` has no value [missing-parameter]",
        ]
    );
    assert_eq!(
        reasons(read("a : 1; a : 0; b : 1; b : a; a : b;", "$x = $y;")),
        [
            "`a`: there are several nodes with this name [repeated-target]",
            "`b`: there are several nodes with this name [repeated-target]",
            "`a`: there are several nodes with this name [repeated-target]",
            "the value of the parameter `$x` is not valid: `$y` has no value [invalid-parameter]",
        ]
    );
    for logic in ["@b", "@logic", "b", "f(a)", "1 / a"] {
        let error = read(
            &format!("node a {{ rate_up = {logic}; logic = @logic; }}"),
            "",
        );
        let error = error.unwrap_err();
        assert_eq!(error.reasons()[0].code(), "invalid-rate");
        assert_eq!(error.reasons()[0].variable(), Some(&name("a")));
    }
    let deep = deepest_function("!(", ")");
    let network = format!("node a {{ logic = {deep}; rate_up = @logic; }}");
    let error = read(&network, "").unwrap_err();
    assert_eq!(error.reasons()[0].code(), "function-too-large");

    let write = |model: &LogicalModel, options: &ConversionOptions| from_logical(model, options);
    check_common_errors(write);
    check_missing_functions(write);
    let f = UpdateFunction::boolean(call("f", &[]));
    let mut model = model(&[("a", 1, Some(f)), ("b", 1, None)]);
    add_regulation(&mut model, "a", "b");
    assert_eq!(
        reasons(from_logical(&model, &ConversionOptions::default())),
        ["`b`: the variable is regulated, but it has no update function [missing-update-function]"]
    );
    model.regulations.clear();
    assert_eq!(
        reasons(from_logical(&model, &ConversionOptions::default())),
        ["`a`: the format has no uninterpreted functions, such as `f` [function-not-expressible]"]
    );
}
