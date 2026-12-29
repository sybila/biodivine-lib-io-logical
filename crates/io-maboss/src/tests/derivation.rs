//! Tests of the functions that are computed from the rates.

use super::{config, expression, network};
use crate::{
    AttributeProblem, DerivationError, DerivedNode, DynamicsSource, EvaluationError,
    LogicComparison, dialect, evaluate,
};
use std::collections::BTreeMap;

/// The functions of a network with the parameters `$zero`, `$two` and `$minus`.
fn derive(text: &str) -> Result<Vec<DerivedNode>, DerivationError> {
    let parameters = config("$zero = 0; $two = 2; $minus = -0.5; $large = 1e300;");
    network(text).derive_functions(&parameters.parameter_values()?)
}

/// The next values of the first node of a network with the nodes `A` and `B`, in the states where
/// (A, B) is (0, 0), (1, 0), (0, 1) and (1, 1).
fn table(node: &DerivedNode) -> [bool; 4] {
    [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)].map(|(a, b)| {
        let value = |name: &str| Some(if name == "A" { a } else { b });
        evaluate(node.function(), value).expect("all names are known") != 0.0
    })
}

#[test]
fn functions_follow_the_rates() {
    use DynamicsSource::{Logic, Neither, Rates};
    use LogicComparison::{Absent, Agrees, Disagrees};
    let (no, yes) = (false, true);
    for (attributes, table_expected, source, comparison) in [
        ("", [no, yes, no, yes], Neither, Absent),
        ("logic = \"B\";", [no, yes, no, yes], Neither, Absent),
        ("logic = B;", [no, no, yes, yes], Logic, Agrees),
        ("logic = -B;", [no, no, yes, yes], Logic, Agrees),
        (
            "logic = B; rate_up = @logic ? $two : 0;",
            [no, no, yes, yes],
            Rates,
            Agrees,
        ),
        (
            "logic = B; rate_down = !@logic * 2;",
            [no, no, yes, yes],
            Rates,
            Agrees,
        ),
        (
            "logic = B; rate_up = 1;",
            [yes, no, yes, yes],
            Rates,
            Disagrees,
        ),
        (
            "logic = B; rate_down = 0;",
            [no, yes, yes, yes],
            Rates,
            Disagrees,
        ),
        // Without `logic`, a missing rate is 0.
        ("rate_up = B;", [no, yes, yes, yes], Rates, Absent),
        ("rate_down = B;", [no, yes, no, no], Rates, Absent),
        // A negative rate has the same effect as 0.
        (
            "rate_up = $minus; rate_down = -B;",
            [no, yes, no, yes],
            Rates,
            Absent,
        ),
        // The last expression is valid.
        (
            "rate_up = 1; rate_up = 0; rate_up = \"1\"; rate_down = 1;",
            [no; 4],
            Rates,
            Absent,
        ),
        (
            "x = B; y = @x ^ A; rate_up = @y; rate_down = @y;",
            [no, no, yes, yes],
            Rates,
            Absent,
        ),
    ] {
        let nodes = derive(&format!("node A {{ {attributes} }} node B {{ }}")).expect("valid");
        assert_eq!(nodes[0].name(), "A");
        assert_eq!(table(&nodes[0]), table_expected, "{attributes}");
        assert_eq!(nodes[0].source(), source, "{attributes}");
        assert_eq!(nodes[0].logic_comparison(), comparison, "{attributes}");
    }
}

#[test]
fn functions_have_the_documented_form() {
    let text = "node A { rate_up = (@x & A) ? $minus : $large; rate_down = $zero; x = A & B; }
                node B { logic = A; } node C { }";
    let nodes = derive(text).expect("valid");
    let functions = nodes.iter().map(|node| node.function());
    let functions: Vec<String> = functions.map(|f| dialect().print_expression(f)).collect();
    let expected = [
        "!A & (A & B & A ? -0.5 : 1e300) > 0 | A & !(0 > 0)",
        "A",
        "C",
    ];
    assert_eq!(functions, expected);
    // The functions are equal to the ones that are read from a file.
    for (node, text) in nodes.iter().zip(expected) {
        assert_eq!(node.function(), &expression(text));
    }
    let rates = nodes.iter().map(|node| {
        let rates = node.rates()?;
        Some(rates.map(|rate| dialect().print_expression(rate)))
    });
    let expected = ["A & B & A ? -0.5 : 1e300", "0"].map(str::to_owned);
    assert_eq!(rates.collect::<Vec<_>>(), [Some(expected), None, None]);

    // A missing rate has its default value.
    let nodes = derive("node A { logic = !A; rate_up = 2; }").expect("valid");
    let rates = nodes[0].rates().expect("the node has a rate");
    let rates = rates.map(|rate| dialect().print_expression(rate));
    assert_eq!(rates, ["2", "!A ? 0 : 1"]);
    assert_eq!(derive(""), Ok(Vec::new()));
}

#[test]
fn problems_name_the_node_and_the_attribute() {
    let text = str::to_owned;
    for (attributes, expected) in [
        (
            "rate_up = $x;",
            AttributeProblem::MissingParameter {
                parameter: text("x"),
            },
        ),
        (
            "x = \"1\"; rate_up = @x;",
            AttributeProblem::UnknownReference {
                reference: text("x"),
            },
        ),
        (
            "rate_up = @x; x = @y; y = !@z; z = @y;",
            AttributeProblem::ReferenceCycle {
                cycle: ["y", "z", "y"].map(text).to_vec(),
            },
        ),
        (
            "rate_up = X;",
            AttributeProblem::UnknownNode { name: text("X") },
        ),
        (
            "rate_up = f(A);",
            AttributeProblem::Evaluation(EvaluationError::UnknownFunction { name: text("f") }),
        ),
        (
            "logic = !A; rate_up = 1 / B;",
            AttributeProblem::InvalidRate {
                state: BTreeMap::from([(text("A"), false), (text("B"), false)]),
                value: f64::INFINITY,
            },
        ),
    ] {
        let error = derive(&format!("node A {{ {attributes} }} node B {{ }}")).unwrap_err();
        let expected = DerivationError::InvalidAttribute {
            node: text("A"),
            attribute: text("rate_up"),
            problem: expected,
        };
        assert_eq!(error, expected);
    }
    let error = derive("node A { } node B { } node A { }").unwrap_err();
    assert_eq!(error, DerivationError::DuplicateNode { name: text("A") });
    let error = derive("A : f(A);").unwrap_err();
    let expected = "the attribute `logic` of `A` cannot be evaluated: the function `f` is not known, \
                    or it has a wrong number of arguments";
    assert_eq!(error.to_string(), expected);
    let error = derive("node A { rate_up = 1 / B; } node B { }").unwrap_err();
    let expected = "the attribute `rate_up` of `A` has the value inf when A = 0, B = 0";
    assert_eq!(error.to_string(), expected);
}

#[test]
fn a_problem_in_logic_matters_only_when_a_rate_uses_it() {
    for logic in ["$x", "X", "f(1)", "@logic"] {
        let derive = |rates: &str| derive(&format!("node A {{ logic = {logic}; {rates} }}"));
        let nodes = derive("rate_up = 1; rate_down = 1;").expect("the rates are valid");
        assert_eq!(nodes[0].logic_comparison(), LogicComparison::NotDecided);
        assert!(derive("rate_up = 1; rate_down = @logic;").is_err());
        assert!(derive("rate_up = 1;").is_err());
        assert!(derive("").is_err());
    }
}

#[test]
fn parameters_can_use_the_ones_before_them() {
    let values = config("$a = 1; $b = $a + 1; $a = TRUE + $b; c = 1;").parameter_values();
    let expected = BTreeMap::from([("a".to_owned(), 3.0), ("b".to_owned(), 2.0)]);
    assert_eq!(values, Ok(expected));
    for text in ["$b = $a; $a = 1;", "$a = f(1);"] {
        let error = config(text).parameter_values().unwrap_err();
        assert!(matches!(error, DerivationError::InvalidParameter { .. }));
    }
    // An infinite value is a problem only when a rate uses it.
    let values = config("$a = 1 / 0;").parameter_values().expect("valid");
    assert!(network("A : 1").derive_functions(&values).is_ok());
    let error = network("A : $a").derive_functions(&values).unwrap_err();
    assert!(matches!(error, DerivationError::InvalidParameter { .. }));
}

/// The negative zero is a separate value, because it changes the result of a division.
#[test]
fn parameters_keep_the_sign_of_zero() {
    let values = BTreeMap::from([("a".to_owned(), -0.0)]);
    let nodes = network("node A { rate_up = 1 > 1 / $a; }").derive_functions(&values);
    assert!(table(&nodes.expect("the rate is finite")[0])[0]);
}

#[test]
fn large_networks_are_compared_but_the_time_is_limited() {
    // A node with `count` inputs.
    let node = |count: usize| {
        let inputs: Vec<String> = (0..count).map(|index| format!("N{index}")).collect();
        let logic = inputs.join(" AND ");
        format!("node N0 {{ logic = {logic}; rate_up = @logic ? 1 : 0; rate_down = !@logic; }}\n")
    };
    let inputs: String = (1..100)
        .map(|index| format!("node N{index} {{ }}\n"))
        .collect();
    for (count, expected) in [
        (12, LogicComparison::Agrees),
        (70, LogicComparison::NotDecided),
        (40, LogicComparison::NotDecided),
    ] {
        let nodes = derive(&(node(count) + &inputs)).expect("valid");
        assert_eq!(nodes[0].logic_comparison(), expected);
        assert_eq!(nodes[1].logic_comparison(), LogicComparison::Absent);
    }
}

#[test]
fn references_cannot_make_a_function_too_large() {
    let chain = |operator: &str, count: usize| {
        let mut text = "node A { x0 = A; ".to_owned();
        for index in 1..count {
            let previous = index - 1;
            text += &format!(
                "x{index} = {};",
                operator.replace('x', &format!("@x{previous}"))
            );
        }
        text + &format!("rate_up = @x{}; }}", count - 1)
    };
    let expected = DerivationError::FunctionTooLarge {
        node: "A".to_owned(),
    };
    // The first one has many parts, and the other ones are too deep.
    assert_eq!(derive(&chain("x ^ x", 60)), Err(expected.clone()));
    assert_eq!(derive(&chain("!x", 1000)), Err(expected.clone()));
    let depth = crate::Expression::MAX_DEPTH;
    assert_eq!(
        derive(&format!("node A {{ rate_up = {}A; }}", "!".repeat(depth))),
        Err(expected)
    );
    assert!(derive(&format!("A : {}A", "!".repeat(depth))).is_ok());
    assert!(derive(&chain("!x", 100)).is_ok());
}

/// In this model of MaBoSS, the node `p53` becomes inactive only when `p53_h` is also inactive,
/// which is not a part of its `logic`.
#[test]
fn the_rates_of_a_published_model_differ_from_its_logic() {
    let network = network(include_str!("../../tests/data/p53_Mdm2.bnd"));
    let config = config(include_str!("../../tests/data/p53_Mdm2_runcfg.cfg"));
    assert_eq!(config.settings().count(), 8);
    assert_eq!(config.node_attributes().count(), 4);
    let parameters = config.parameter_values().expect("all values are known");
    assert_eq!(parameters.len(), 6);

    let nodes = network.derive_functions(&parameters).expect("valid");
    let comparisons = nodes
        .iter()
        .map(|node| (node.name(), node.logic_comparison()));
    let expected = [
        ("p53", LogicComparison::Disagrees),
        ("p53_h", LogicComparison::Disagrees),
        ("Mdm2C", LogicComparison::Disagrees),
        ("Mdm2N", LogicComparison::Absent),
    ];
    assert_eq!(comparisons.collect::<Vec<_>>(), expected);

    let stays_active = expression("p53 & (Mdm2N & !p53_h ? 0 : 1) | !p53 & !Mdm2N");
    for state in 0..8 {
        let value = |name: &str| {
            let index = ["p53", "p53_h", "Mdm2N"].iter().position(|n| *n == name)?;
            Some(f64::from((state >> index) & 1))
        };
        let function = evaluate(nodes[0].function(), value);
        assert_eq!(function, evaluate(&stays_active, value));
    }
}
