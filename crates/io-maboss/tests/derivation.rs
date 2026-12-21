//! The derivation of the Boolean function from the rates: the errors that name the offender,
//! the report data of a conversion, and the shapes the reference engine's own semantics decide.
//!
//! Every expected result here comes from the reference: the grammars
//! (`engine/src/parsers/BooleanGrammar.{l,y}`, `RunConfigGrammar.{l,y}`), the engine's rate
//! evaluation (`engine/src/Node.cc`), its alias resolution (`AliasExpression` in
//! `engine/src/Expressions.h`) and its transition sampling
//! (`engine/src/engines/StochasticSimulationEngine.cc`); the derivations in `decisions.md`
//! record the evidence.

mod common;

use biodivine_lib_io_core::Expression;
use biodivine_lib_io_maboss::{
    BndModel, DerivationError, DerivationOptions, DerivedNode, DynamicsSource, LogicComparison,
    ParameterValues, dialect,
};
use common::{eval_core, flag};

/// Parses a `.bnd` fixture, failing with the diagnostics.
fn bnd(text: &str) -> BndModel {
    BndModel::parse(text)
        .unwrap_or_else(|error| panic!("the fixture parses: {error}"))
        .into_value()
}

/// The values with the parameters `name = value`.
fn values(entries: &[(&str, f64)]) -> ParameterValues {
    let mut values = ParameterValues::new();
    for (name, value) in entries {
        values.insert(*name, *value);
    }
    values
}

// ---------------------------------------------------------------------------
// The errors that name the offender.
// ---------------------------------------------------------------------------

#[test]
fn a_parameter_without_a_value_is_an_error_naming_it() {
    let model = bnd("node x { rate_up = $missing; rate_down = 0; }\n");
    let error = model
        .derive_functions(&ParameterValues::new(), &DerivationOptions::new())
        .expect_err("the parameter has no value");
    assert_eq!(
        error,
        DerivationError::MissingParameter {
            node: "x".to_owned(),
            attribute: "rate_up".to_owned(),
            parameter: "missing".to_owned(),
        }
    );
    let message = error.to_string();
    assert!(
        message.contains("$missing"),
        "the message names it: {message}"
    );
    assert!(
        message.contains('x'),
        "the message names the node: {message}"
    );
}

#[test]
fn a_model_without_a_configuration_names_the_parameters_it_meets() {
    // The derivation reports one offender at a time, in a deterministic order: the nodes in
    // file order, and within a node the logic, then rate_up, then rate_down. Giving the first
    // parameter a value surfaces the next — every parameter the rates reference is named in
    // turn.
    let model = bnd("\
node a { rate_up = $alpha; rate_down = 0; }
node b { rate_up = 0; rate_down = $beta; }
");
    let error = model
        .derive_functions(&ParameterValues::new(), &DerivationOptions::new())
        .expect_err("no parameter has a value");
    assert_eq!(
        error,
        DerivationError::MissingParameter {
            node: "a".to_owned(),
            attribute: "rate_up".to_owned(),
            parameter: "alpha".to_owned(),
        }
    );

    let error = model
        .derive_functions(&values(&[("alpha", 1.0)]), &DerivationOptions::new())
        .expect_err("the second parameter has no value");
    assert_eq!(
        error,
        DerivationError::MissingParameter {
            node: "b".to_owned(),
            attribute: "rate_down".to_owned(),
            parameter: "beta".to_owned(),
        }
    );

    // With both values the derivation runs.
    let derivation = model
        .derive_functions(
            &values(&[("alpha", 1.0), ("beta", 2.0)]),
            &DerivationOptions::new(),
        )
        .expect("the derivation");
    assert_eq!(derivation.nodes().len(), 2);
}

#[test]
fn a_rate_that_is_not_decidable_from_zero_tests_is_an_error_naming_it() {
    // The division by zero: with `$z = 1` the denominator is zero in every state, and the
    // arithmetic of the machine gives an infinity — the sign of the rate is not a number.
    let model = bnd("node x { rate_up = 1 / ($z - 1); rate_down = 0; }\n");
    let error = model
        .derive_functions(&values(&[("z", 1.0)]), &DerivationOptions::new())
        .expect_err("the rate divides by zero");
    match &error {
        DerivationError::RateNotDecidable {
            node,
            attribute,
            state,
            value,
        } => {
            assert_eq!(node, "x");
            assert_eq!(attribute, "rate_up");
            assert!(value.is_infinite(), "the value is an infinity: {value}");
            assert_eq!(state.len(), 1, "one node: the state holds one bit");
        }
        other => panic!("the rate is not decidable: {other}"),
    }
    let message = error.to_string();
    assert!(
        message.contains("rate_up") && message.contains('x'),
        "the message names the rate and the node: {message}"
    );

    // The same rate in another state: the error names the state where it fails.
    let model = bnd("node x { rate_up = 0; rate_down = (x > 0) ? 0 : 1 / ($z - 2); }\n");
    let error = model
        .derive_functions(&values(&[("z", 2.0)]), &DerivationOptions::new())
        .expect_err("the rate divides by zero when x is false");
    match &error {
        DerivationError::RateNotDecidable {
            attribute, state, ..
        } => {
            assert_eq!(attribute, "rate_down");
            assert_eq!(state, &vec![false], "the state where x is false");
        }
        other => panic!("the rate is not decidable: {other}"),
    }
}

#[test]
fn an_unknown_alias_is_an_error_naming_it() {
    let model = bnd("node x { rate_up = @nope; rate_down = 0; }\n");
    let error = model
        .derive_functions(&ParameterValues::new(), &DerivationOptions::new())
        .expect_err("the node has no attribute `nope`");
    assert_eq!(
        error,
        DerivationError::UnknownAlias {
            node: "x".to_owned(),
            attribute: "rate_up".to_owned(),
            alias: "nope".to_owned(),
        }
    );
}

#[test]
fn aliases_that_reference_each_other_in_a_cycle_are_an_error_naming_the_cycle() {
    let model = bnd("node x { rate_up = @a; a = @rate_up; rate_down = 0; }\n");
    let error = model
        .derive_functions(&ParameterValues::new(), &DerivationOptions::new())
        .expect_err("the aliases cycle");
    match &error {
        DerivationError::AliasCycle {
            node,
            attribute,
            cycle,
        } => {
            assert_eq!(node, "x");
            assert_eq!(attribute, "rate_up");
            assert_eq!(
                cycle,
                &vec!["a".to_owned(), "rate_up".to_owned(), "a".to_owned()]
            );
        }
        other => panic!("the aliases cycle: {other}"),
    }

    // An attribute that is its own alias.
    let model = bnd("node x { rate_up = @rate_up; rate_down = 0; }\n");
    let error = model
        .derive_functions(&ParameterValues::new(), &DerivationOptions::new())
        .expect_err("the rate is its own alias");
    assert!(
        matches!(error, DerivationError::AliasCycle { .. }),
        "{error}"
    );
}

#[test]
fn a_node_that_is_not_declared_is_an_error_naming_it() {
    let model = bnd("node x { rate_up = zzz; rate_down = 0; }\n");
    let error = model
        .derive_functions(&ParameterValues::new(), &DerivationOptions::new())
        .expect_err("the network does not declare `zzz`");
    assert_eq!(
        error,
        DerivationError::UnknownNode {
            node: "x".to_owned(),
            attribute: "rate_up".to_owned(),
            name: "zzz".to_owned(),
        }
    );
}

#[test]
fn a_call_of_a_function_is_an_error_naming_it() {
    let model = bnd("node x { rate_up = f(x); rate_down = 0; }\n");
    let error = model
        .derive_functions(&ParameterValues::new(), &DerivationOptions::new())
        .expect_err("the meaning of `f` is not in the file");
    assert_eq!(
        error,
        DerivationError::UnknownFunction {
            node: "x".to_owned(),
            attribute: "rate_up".to_owned(),
            function: "f".to_owned(),
        }
    );
}

#[test]
fn the_two_builtin_functions_are_evaluated_as_the_reference_evaluates_them() {
    // `log` and `exp` are the two functions the reference implementation builds in
    // (`engine/src/BuiltinFunctions.cc`): their values are numbers, and the derivation reads
    // them. `log(8, 2)` is 3, `exp(0)` is 1: both rates fire, and the node becomes true.
    let model = bnd("\
node x { rate_up = log(8, 2); rate_down = 0; }
");
    let derivation = model
        .derive_functions(&ParameterValues::new(), &DerivationOptions::new())
        .expect("the derivation");
    let x = derivation.find("x").expect("the node");
    let resolve = |leaf: &str| -> Option<f64> {
        assert_eq!(leaf, "x");
        Some(0.0)
    };
    assert_eq!(
        eval_core(x.function(), &resolve),
        1.0,
        "log(8, 2) > 0 fires the rate"
    );

    let model = bnd("node x { rate_up = exp(0); rate_down = 0; }\n");
    let derivation = model
        .derive_functions(&ParameterValues::new(), &DerivationOptions::new())
        .expect("the derivation");
    let x = derivation.find("x").expect("the node");
    let resolve = |leaf: &str| -> Option<f64> {
        assert_eq!(leaf, "x");
        Some(0.0)
    };
    assert_eq!(
        eval_core(x.function(), &resolve),
        1.0,
        "exp(0) > 0 fires the rate"
    );

    // The domain errors are the ones of the machine, and they make the rate undecidable: the
    // error names it.
    let model = bnd("node x { rate_up = log(0); rate_down = 0; }\n");
    let error = model
        .derive_functions(&ParameterValues::new(), &DerivationOptions::new())
        .expect_err("log(0) is an infinity");
    assert!(
        matches!(&error, DerivationError::RateNotDecidable { attribute, .. } if attribute == "rate_up"),
        "the error names the rate: {error}"
    );

    let model = bnd("node x { rate_up = log(-1); rate_down = 0; }\n");
    let error = model
        .derive_functions(&ParameterValues::new(), &DerivationOptions::new())
        .expect_err("log of a negative number is a NaN");
    assert!(
        matches!(&error, DerivationError::RateNotDecidable { .. }),
        "the error names it: {error}"
    );

    // A call that is not one of the two built-ins is a user function: the error names it.
    let model = bnd("node x { rate_up = sqrt(4); rate_down = 0; }\n");
    let error = model
        .derive_functions(&ParameterValues::new(), &DerivationOptions::new())
        .expect_err("`sqrt` is not built in");
    assert!(
        matches!(&error, DerivationError::UnknownFunction { function, .. } if function == "sqrt"),
        "the error names the function: {error}"
    );

    // The built-ins with the wrong number of arguments are not the built-ins either.
    let model = bnd("node x { rate_up = log(1, 2, 3); rate_down = 0; }\n");
    let error = model
        .derive_functions(&ParameterValues::new(), &DerivationOptions::new())
        .expect_err("log takes one or two arguments");
    assert!(
        matches!(&error, DerivationError::UnknownFunction { .. }),
        "the error names it: {error}"
    );
}

#[test]
fn a_node_declared_twice_is_an_error_naming_it() {
    let model = bnd("node x { rate_up = 0; rate_down = 0; }\nnode x { rate_up = 1; }\n");
    let error = model
        .derive_functions(&ParameterValues::new(), &DerivationOptions::new())
        .expect_err("the node is declared twice");
    assert_eq!(
        error,
        DerivationError::DuplicateNode {
            name: "x".to_owned()
        }
    );
}

#[test]
fn a_configuration_parameter_that_does_not_denote_a_number_is_an_error_naming_it() {
    // A parameter reading one no earlier assignment defines: the reference implementation
    // throws `symbol … is not defined`.
    let config = biodivine_lib_io_maboss::RunConfigModel::parse("$a = $b;\n$b = 1;\n")
        .expect("the configuration parses")
        .into_value();
    let error =
        ParameterValues::from_config(&config).expect_err("`$b` has no value when `$a` is read");
    assert!(
        matches!(&error, DerivationError::UnresolvableParameter { parameter, .. } if parameter == "a"),
        "the error names the parameter: {error}"
    );
    assert!(
        error.to_string().contains("$b"),
        "the message names it: {error}"
    );

    // A call is not a number either.
    let config = biodivine_lib_io_maboss::RunConfigModel::parse("$a = f(1);\n")
        .expect("the configuration parses")
        .into_value();
    let error = ParameterValues::from_config(&config).expect_err("`f` is not known");
    assert!(
        matches!(&error, DerivationError::UnresolvableParameter { parameter, .. } if parameter == "a"),
        "the error names the parameter: {error}"
    );
}

// ---------------------------------------------------------------------------
// The report data of a conversion.
// ---------------------------------------------------------------------------

#[test]
fn the_loss_of_the_rates_is_report_data() {
    // A conversion to a Boolean model loses the rates of every node that writes one; the
    // source of the dynamics is that report entry.
    let model = bnd("\
node x { rate_up = $k; rate_down = 0; }
node y { logic = x; }
node z { }
");
    let derivation = model
        .derive_functions(&values(&[("k", 1.0)]), &DerivationOptions::new())
        .expect("the derivation");
    assert_eq!(
        derivation.find("x").expect("x").source(),
        DynamicsSource::Rates
    );
    assert_eq!(
        derivation.find("y").expect("y").source(),
        DynamicsSource::Logic
    );
    assert_eq!(
        derivation.find("z").expect("z").source(),
        DynamicsSource::Neither
    );
}

#[test]
fn a_logic_attribute_that_disagrees_is_report_data_and_the_rates_win() {
    // The rates say: false becomes true when `$k > 0`, and a true node stays true (`rate_down`
    // is 0). The logic says: the node follows `p` alone. In the state `x = 1, p = 0` the two
    // differ; the derived function follows the rates.
    let model = bnd("\
node p { rate_up = 0; rate_down = 0; }
node x {
    logic = p;
    rate_up = $k ? 1.0 : 0.0;
    rate_down = 0.0;
}
");
    let derivation = model
        .derive_functions(&values(&[("k", 1.0)]), &DerivationOptions::new())
        .expect("the derivation");
    let x = derivation.find("x").expect("the node");
    assert_eq!(x.source(), DynamicsSource::Rates);
    assert_eq!(x.logic_comparison(), LogicComparison::Disagrees);

    // The derived function in the state `x = 1, p = 0`: true — the rates keep it.
    let names = ["x", "p"];
    let evaluate = |function: &Expression, bits: Vec<bool>| -> bool {
        let resolve = |leaf: &str| -> Option<f64> {
            names
                .iter()
                .position(|name| *name == leaf)
                .map(|at| flag(bits[at]))
        };
        eval_core(function, &resolve) != 0.0
    };
    let bits = |x: bool, p: bool| vec![x, p]; // declaration order: x, p
    assert!(
        evaluate(x.function(), bits(true, false)),
        "the rates keep `x` true"
    );
    assert!(
        evaluate(x.function(), bits(false, true)),
        "and let it become true when `$k` holds — the rate reads `$k`, not `p`"
    );
    assert!(
        evaluate(x.function(), bits(false, false)),
        "and `p` makes no difference to the rates"
    );

    // With `$k = 0` the node never becomes true: the rate reads the parameter.
    let derivation = model
        .derive_functions(&values(&[("k", 0.0)]), &DerivationOptions::new())
        .expect("the derivation");
    let x = derivation.find("x").expect("the node");
    assert!(
        !evaluate(x.function(), bits(false, true)),
        "with `$k = 0` the upward rate cannot fire"
    );

    // The logic attribute, as the file writes it, is report data too.
    assert!(x.logic().is_some());
}

#[test]
fn a_logic_attribute_that_agrees_is_reported_as_agreeing() {
    // The rates and the logic denote the same function: `rate_up = @logic`, `rate_down = 0`
    // gives next(x) = (!x & L) | (x & 1) — hmm, that is not L alone; make them agree exactly:
    // `rate_up = @logic ? 1 : 0`, `rate_down = @logic ? 0 : 1` gives next(x) = (!x & L) |
    // (x & L) = L.
    let model = bnd("\
node p { rate_up = 0; rate_down = 0; }
node x {
    logic = p;
    rate_up = @logic ? 1.0 : 0.0;
    rate_down = @logic ? 0.0 : 1.0;
}
");
    let derivation = model
        .derive_functions(&ParameterValues::new(), &DerivationOptions::new())
        .expect("the derivation");
    let x = derivation.find("x").expect("the node");
    assert_eq!(x.source(), DynamicsSource::Rates);
    assert_eq!(x.logic_comparison(), LogicComparison::Agrees);
}

#[test]
fn a_node_without_rates_or_logic_is_an_input_and_its_function_is_the_identity() {
    let model = bnd("node a { }\nnode x { rate_up = 0; rate_down = 0; }\n");
    let derivation = model
        .derive_functions(&ParameterValues::new(), &DerivationOptions::new())
        .expect("the derivation");
    let a = derivation.find("a").expect("the node");
    assert_eq!(a.source(), DynamicsSource::Neither);
    assert_eq!(a.logic_comparison(), LogicComparison::Absent);
    assert_eq!(
        a.function(),
        &Expression::identifier("a", biodivine_lib_io_core::Span::new(0, 0)),
        "the identity"
    );

    // A node with rates that are always zero never changes either, but its source is the
    // rates: the file wrote them.
    let x = derivation.find("x").expect("the node");
    assert_eq!(x.source(), DynamicsSource::Rates);
    assert_eq!(x.logic_comparison(), LogicComparison::Absent);
}

#[test]
fn a_node_with_rates_but_no_logic_needs_no_logic() {
    // Five models of the reference repository have rates but no `logic` (the `Four_cycle` and
    // `ToyMod4FP` toy models, `example.bnd`); the derivation must not fail for want of one.
    let model = bnd("\
node T { rate_up = 0.0; rate_down = ((NOT A) AND (NOT B)) ? 1 : 0; }
node A { rate_up = (T AND (NOT B)) ? 2 : 0; rate_down = B ? 1 : 0; }
node B { rate_up = A ? 2 : 0; rate_down = A ? 0 : 1; }
");
    let derivation = model
        .derive_functions(&ParameterValues::new(), &DerivationOptions::new())
        .expect("the derivation");
    for node in derivation.nodes() {
        assert_eq!(node.source(), DynamicsSource::Rates);
        assert_eq!(node.logic_comparison(), LogicComparison::Absent);
        assert!(node.logic().is_none());
    }
}

#[test]
fn a_logic_alone_node_follows_its_logic() {
    // A compact declaration is a node whose logic is its expression; the engine's fallbacks
    // make its dynamics the logic: rate_up = (L != 0), rate_down = (L == 0).
    let model = bnd("node y { rate_up = 0; rate_down = 0; }\nx : y | $k;\n");
    let derivation = model
        .derive_functions(&values(&[("k", 1.0)]), &DerivationOptions::new())
        .expect("the derivation");
    let x = derivation.find("x").expect("the node");
    assert_eq!(x.source(), DynamicsSource::Logic);
    assert_eq!(x.logic_comparison(), LogicComparison::Agrees);

    // The function equals the logic in every state.
    let logic = x.logic().expect("the logic");
    for step in 0..4usize {
        let bits = vec![(step & 1) == 1, (step >> 1) & 1 == 1]; // x, y
        let resolve = |leaf: &str| -> Option<f64> {
            match leaf {
                "x" => Some(flag(bits[0])),
                "y" => Some(flag(bits[1])),
                "$k" => Some(1.0),
                other => panic!("the leaf {other}"),
            }
        };
        let derived = eval_core(x.function(), &resolve) != 0.0;
        let declared = eval_core(logic, &resolve) != 0.0;
        assert_eq!(derived, declared, "the state {bits:?}");
    }
}

// ---------------------------------------------------------------------------
// The shapes the reference decides.
// ---------------------------------------------------------------------------

#[test]
fn a_negative_rate_does_not_enable_its_transition() {
    // Section 3.9: a rate greater than zero enables the transition it is attached to. The
    // reference engine's sampling checks `!= 0` and would add a negative rate to the total
    // rate — a degenerate model; the derivation follows the specification.
    let model = bnd("node x { rate_up = -1; rate_down = 0; }\n");
    let derivation = model
        .derive_functions(&ParameterValues::new(), &DerivationOptions::new())
        .expect("the derivation");
    let x = derivation.find("x").expect("the node");
    // next(x) = (!x & false) | (x & true) = x: the node never becomes true.
    for step in 0..2usize {
        let bits = [(step & 1) == 1];
        let resolve = |leaf: &str| -> Option<f64> {
            assert_eq!(leaf, "x");
            Some(flag(bits[0]))
        };
        assert_eq!(eval_core(x.function(), &resolve) != 0.0, bits[0]);
    }
}

#[test]
fn the_last_assignment_of_an_attribute_wins() {
    // The reference engine keeps the last assignment of an expression attribute; a string
    // assignment never replaces an expression.
    let model = bnd("\
node x {
    rate_up = 1;
    rate_up = 0;
    rate_down = 0;
}
");
    let derivation = model
        .derive_functions(&ParameterValues::new(), &DerivationOptions::new())
        .expect("the derivation");
    let x = derivation.find("x").expect("the node");
    // rate_up = 0: the node never becomes true; rate_down = 0: once true it stays.
    for step in 0..2usize {
        let resolve = |leaf: &str| -> Option<f64> {
            assert_eq!(leaf, "x");
            Some(flag((step & 1) == 1))
        };
        assert_eq!(eval_core(x.function(), &resolve) != 0.0, (step & 1) == 1);
    }

    // A string assignment after an expression leaves the expression in place.
    let model = bnd("\
node x {
    rate_up = 1;
    rate_up = \"a description\";
    rate_down = 0;
}
");
    let derivation = model
        .derive_functions(&ParameterValues::new(), &DerivationOptions::new())
        .expect("the derivation");
    let x = derivation.find("x").expect("the node");
    let resolve = |leaf: &str| -> Option<f64> {
        assert_eq!(leaf, "x");
        Some(0.0)
    };
    assert!(eval_core(x.function(), &resolve) != 0.0);
}

#[test]
fn only_the_nodes_are_derived() {
    // The `targets , factors` header, the single expressions and the comments are not nodes.
    let model = bnd("\
targets , factors
// a comment
SINGLE_EXPRESSION x & y ;
node x { rate_up = y; rate_down = 0; }
node y { rate_up = 0; rate_down = 0; }
");
    let derivation = model
        .derive_functions(&ParameterValues::new(), &DerivationOptions::new())
        .expect("the derivation");
    let names: Vec<&str> = derivation.nodes().iter().map(|node| node.name()).collect();
    assert_eq!(names, vec!["x", "y"]);
}

#[test]
fn the_state_space_limit_leaves_the_comparison_undecided() {
    // Five nodes: 32 states. With a limit of 16 the zero tests and the comparison do not run;
    // the function is still derived.
    let model = bnd("\
node a { rate_up = 0; rate_down = 0; }
node b { rate_up = 0; rate_down = 0; }
node c { rate_up = 0; rate_down = 0; }
node d { rate_up = 0; rate_down = 0; }
node e { logic = a; rate_up = @logic ? 1.0 : 0.0; rate_down = 0.0; }
");
    let small = DerivationOptions::new().with_state_space_limit(16);
    let derivation = model
        .derive_functions(&ParameterValues::new(), &small)
        .expect("the derivation");
    let e = derivation.find("e").expect("the node");
    assert_eq!(e.logic_comparison(), LogicComparison::NotDecided);
    assert_eq!(e.source(), DynamicsSource::Rates);

    // With the default limit the comparison runs and finds the disagreement (rate_down is 0:
    // the node stays true once true, the logic follows `a`).
    let derivation = model
        .derive_functions(&ParameterValues::new(), &DerivationOptions::new())
        .expect("the derivation");
    assert_eq!(
        derivation.find("e").expect("the node").logic_comparison(),
        LogicComparison::Disagrees
    );
}

#[test]
fn a_problem_with_the_logic_alone_leaves_the_comparison_undecided() {
    // The logic references a parameter no rate reaches: the dynamics do not depend on it, so
    // the derivation runs and the comparison is not decided.
    let model = bnd("\
node x {
    logic = $nowhere;
    rate_up = 1;
    rate_down = 0;
}
");
    let derivation = model
        .derive_functions(&ParameterValues::new(), &DerivationOptions::new())
        .expect("the derivation");
    let x = derivation.find("x").expect("the node");
    assert_eq!(x.logic_comparison(), LogicComparison::NotDecided);
    assert!(x.logic().is_some(), "the attribute is still report data");

    // But when a rate reads the logic with `@logic`, the problem fails the derivation: the
    // reference engine evaluates the attribute then, and throws.
    let model = bnd("\
node x {
    logic = $nowhere;
    rate_up = @logic ? 1.0 : 0.0;
    rate_down = 0;
}
");
    let error = model
        .derive_functions(&ParameterValues::new(), &DerivationOptions::new())
        .expect_err("the rate reaches the logic");
    assert!(
        matches!(&error, DerivationError::MissingParameter { parameter, attribute, .. }
            if parameter == "nowhere" && attribute == "rate_up"),
        "the error names the parameter: {error}"
    );
}

#[test]
fn a_missing_rate_falls_back_on_a_declared_logic_even_when_it_cannot_be_prepared() {
    // The engine's fallback is per rate and reaches the `logic` attribute itself: a node with
    // `rate_down` and a `logic` the derivation cannot prepare fails — the reference engine
    // evaluates the attribute for the missing rate, and throws. It does not silently read the
    // rate 0.
    let model = bnd("\
node x {
    rate_down = 0;
    logic = $nowhere;
}
");
    let error = model
        .derive_functions(&ParameterValues::new(), &DerivationOptions::new())
        .expect_err("the fallback reads the logic");
    assert!(
        matches!(&error, DerivationError::MissingParameter { parameter, attribute, .. }
            if parameter == "nowhere" && attribute == "logic"),
        "the error names the parameter and the attribute: {error}"
    );
}

#[test]
fn the_derived_functions_print_and_parse_back() {
    // The derived functions hold the operators of the format; printing them with the dialect
    // and reading the printing back gives the same tree.
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/test-inputs");
    let bnd_text = std::fs::read_to_string(format!("{root}/p53_Mdm2.bnd")).expect("reads");
    let cfg_text = std::fs::read_to_string(format!("{root}/p53_Mdm2_runcfg.cfg")).expect("reads");
    let model = biodivine_lib_io_maboss::MaBoSSModel::read_parts([
        ("p53_Mdm2.bnd".to_owned(), bnd_text),
        ("p53_Mdm2_runcfg.cfg".to_owned(), cfg_text),
    ])
    .expect("the parts parse")
    .into_value();
    let values = ParameterValues::from_config(model.configs()[0].config()).expect("the values");
    let derivation = model
        .network()
        .derive_functions(&values, &DerivationOptions::new())
        .expect("the derivation");
    for node in derivation.nodes() {
        check_print_round_trip(node);
    }
}

/// Prints one derived function with the dialect of the format and reads the printing back
/// through the format's own parser — a `SINGLE_EXPRESSION` declaration, which holds an
/// expression of the format and nothing else.
fn check_print_round_trip(node: &DerivedNode) {
    let written = dialect().print_expression(node.function());
    let file = format!("SINGLE_EXPRESSION {written} ;\n");
    let model = bnd(&file);
    let parsed = model
        .elements()
        .iter()
        .find_map(|element| match element {
            biodivine_lib_io_maboss::Element::SingleExpression(single) => Some(single.expression()),
            _ => None,
        })
        .unwrap_or_else(|| {
            panic!(
                "the printing of `{}` holds one expression:\n{written}",
                node.name()
            )
        });
    assert_eq!(
        parsed,
        node.function(),
        "the printing of `{}` reads back as the same tree",
        node.name()
    );
}

#[test]
fn an_empty_network_derives_nothing() {
    let model = bnd("");
    let derivation = model
        .derive_functions(&ParameterValues::new(), &DerivationOptions::new())
        .expect("the derivation");
    assert!(derivation.nodes().is_empty());
}
