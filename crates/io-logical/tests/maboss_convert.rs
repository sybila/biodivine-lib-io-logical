//! The fixture tests of the MaBoSS converter: what `to_logical` reads and reports, what
//! `from_logical` writes and reports, and the round trips between the two — on hand-written
//! `.bnd` and `.cfg` files and on hand-built common models.
//!
//! The corpus test — all 285 models of the corpus through MaBoSS — is `maboss_corpus.rs`; the
//! acceptance test over the 45 `.bnd` files of the reference repository is
//! `maboss_reference.rs`.

#![cfg(feature = "maboss")]

use std::collections::BTreeMap;
use std::str::FromStr;

use biodivine_lib_io_logical::{
    ComparisonOperator, Condition, ConversionOptions, Dynamics, Level, LogicalModel, Regulation,
    Renaming, Sign, Term, UpdateFunction, Variable, VariableName, maboss,
};
use biodivine_lib_io_maboss::MaBoSSModel;

/// Reads a model from a `.bnd` text with one configuration.
fn read_model(bnd: &str, cfg: &str) -> MaBoSSModel {
    MaBoSSModel::read_parts([
        ("model.bnd".to_owned(), bnd.to_owned()),
        ("model.cfg".to_owned(), cfg.to_owned()),
    ])
    .expect("the fixture reads")
    .into_value()
}

/// Reads a model from a `.bnd` text without a configuration.
fn model_without_config(bnd: &str) -> MaBoSSModel {
    MaBoSSModel::from_str(bnd).expect("the fixture reads")
}

/// The codes of the entries of a conversion error.
fn error_codes(error: &biodivine_lib_io_logical::ConversionError) -> Vec<&str> {
    error.entries().iter().map(|entry| entry.code()).collect()
}

/// The message of the first entry of a conversion error.
fn first_error_message(error: &biodivine_lib_io_logical::ConversionError) -> String {
    error.entries()[0].message().to_owned()
}

/// Whether a model's update functions agree with another's in every state: the two models hold
/// the same variables, and every variable selects the same level in every state — however the
/// two models order their variables. An unknown function is the identity (the encoding of the
/// Boolean formats), so an input of one model and the identity the other writes agree.
fn functions_agree(first: &LogicalModel, second: &LogicalModel) {
    assert_eq!(
        first.variables().len(),
        second.variables().len(),
        "the models hold a different number of variables"
    );
    for variable in first.variables() {
        assert!(
            second.find_variable(variable.identifier()).is_some(),
            "the second model has no `{}`",
            variable.identifier()
        );
    }
    let domains: Vec<usize> = first
        .variables()
        .iter()
        .map(|v| v.max_level().value() as usize + 1)
        .collect();
    let total: usize = domains.iter().product();
    assert!(
        total <= 1 << 16,
        "the fixture models are small; {total} states is not"
    );
    // The levels of one state, by name: the state is given in the order of `first`, and every
    // model reads its own variable's level by name.
    let named: Vec<String> = first
        .variables()
        .iter()
        .map(|variable| variable.identifier().to_string())
        .collect();
    let levels_of = |state: &[usize]| -> BTreeMap<String, u32> {
        let mut levels = BTreeMap::new();
        for (name, value) in named.iter().zip(state) {
            levels.insert(name.clone(), u32::try_from(*value).expect("a level fits"));
        }
        levels
    };
    for state in 0..total {
        let mut assignment: Vec<usize> = Vec::new();
        let mut remaining = state;
        for domain in domains.iter() {
            assignment.push(remaining % domain);
            remaining /= domain;
        }
        let first_levels = levels_of(&assignment);
        let second_levels = levels_of(&assignment);
        for variable in first.variables() {
            let name = variable.identifier();
            let written = select(first, name, &first_levels);
            let back = select(second, name, &second_levels);
            assert_eq!(
                written, back,
                "`{name}` selects another level in the state {first_levels:?}"
            );
        }
    }
}

/// The level `name` selects in a state given as the levels of the variables by name. An unknown
/// function is the identity: the level the variable already has.
fn select(model: &LogicalModel, name: &VariableName, levels: &BTreeMap<String, u32>) -> u32 {
    let function = model
        .find_variable(name)
        .expect("a variable")
        .update_function();
    let UpdateFunction::Specified {
        terms,
        default_level,
    } = function
    else {
        return levels[name.as_str()];
    };
    for term in terms {
        if holds(term.condition(), levels) {
            return term.level().value();
        }
    }
    default_level.value()
}

fn holds(condition: &Condition, levels: &BTreeMap<String, u32>) -> bool {
    // The evaluation is iterative over an explicit work list: the fixture conditions can be a
    // chain of a hundred thousand operators, and the test must not overflow the stack either.
    // Each work item is a condition and the polarity it is read under; the results of the
    // children combine under the parent's polarity.
    enum Work<'a> {
        Node(&'a Condition),
        Negate,
        And { count: usize },
        Or { count: usize },
    }
    let mut work: Vec<Work<'_>> = vec![Work::Node(condition)];
    let mut values: Vec<bool> = Vec::new();
    while let Some(item) = work.pop() {
        match item {
            Work::Node(node) => match node {
                Condition::True => values.push(true),
                Condition::False => values.push(false),
                Condition::Comparison {
                    variable,
                    operator,
                    level,
                } => {
                    let value = levels.get(variable.as_str()).copied().unwrap_or_else(|| {
                        panic!("the condition names `{variable}`, which the state does not hold")
                    });
                    let bound = level.value();
                    values.push(match operator {
                        ComparisonOperator::Less => value < bound,
                        ComparisonOperator::LessOrEqual => value <= bound,
                        ComparisonOperator::Equal => value == bound,
                        ComparisonOperator::GreaterOrEqual => value >= bound,
                        ComparisonOperator::Greater => value > bound,
                    });
                }
                Condition::And(children) => {
                    work.push(Work::And {
                        count: children.len(),
                    });
                    for child in children {
                        work.push(Work::Node(child));
                    }
                }
                Condition::Or(children) => {
                    work.push(Work::Or {
                        count: children.len(),
                    });
                    for child in children {
                        work.push(Work::Node(child));
                    }
                }
                Condition::Not(inner) => {
                    work.push(Work::Negate);
                    work.push(Work::Node(inner));
                }
                Condition::Call { .. } => panic!("the fixtures hold no calls"),
            },
            Work::Negate => {
                let value = values.pop().expect("the operand is on the stack");
                values.push(!value);
            }
            Work::And { count } => {
                let mut result = true;
                for _ in 0..count {
                    result &= values.pop().expect("the operands are on the stack");
                }
                values.push(result);
            }
            Work::Or { count } => {
                let mut result = false;
                for _ in 0..count {
                    result |= values.pop().expect("the operands are on the stack");
                }
                values.push(result);
            }
        }
    }
    values.pop().expect("the walk leaves one value")
}

/// A two-variable model with `b` following `a`, and `a` an input.
fn two_variable_model() -> LogicalModel {
    let a = VariableName::new("a").unwrap();
    let b = VariableName::new("b").unwrap();
    let mut model = LogicalModel::new();
    model.add_variable(Variable::new(a.clone())).unwrap();
    model.add_variable(Variable::new(b.clone())).unwrap();
    model
        .set_update_function(
            &b,
            UpdateFunction::Specified {
                terms: vec![Term::new(
                    Level::new(1),
                    Condition::comparison(a, ComparisonOperator::GreaterOrEqual, Level::new(1)),
                )],
                default_level: Level::new(0),
            },
        )
        .unwrap();
    model
}

// -------------------------------------------------------------------------------------------------
// The export: the shape of the documentation, and the round trip
// -------------------------------------------------------------------------------------------------

#[test]
fn the_export_writes_the_shape_of_the_documentation_and_reads_back() {
    let model = two_variable_model();
    let conversion = maboss::from_logical(&model, &ConversionOptions::default())
        .expect("the model expresses in MaBoSS");
    let parts = conversion.into_value().write_parts();
    let (bnd_name, bnd) = &parts[0];
    let (cfg_name, cfg) = &parts[1];
    assert_eq!(bnd_name, "model.bnd");
    assert_eq!(cfg_name, "model.cfg");

    // The shape of section 3.9: every node carries its function as `logic` and the two rates
    // that read it through the parameters, and the configuration sets every parameter to 1.
    assert_eq!(
        bnd,
        "node a {\n    logic = a;\n    rate_up = @logic ? $u_a : 0;\n    rate_down = @logic ? 0 : $d_a;\n}\n\
         node b {\n    logic = a;\n    rate_up = @logic ? $u_b : 0;\n    rate_down = @logic ? 0 : $d_b;\n}\n"
    );
    assert_eq!(cfg, "$u_a = 1;\n$d_a = 1;\n$u_b = 1;\n$d_b = 1;\n");

    // The written parts read back as a model, and the functions survive the round trip.
    let reread = MaBoSSModel::read_parts(parts)
        .expect("the written parts read")
        .into_value();
    let back = maboss::to_logical(&reread)
        .expect("the written model converts")
        .into_value();
    functions_agree(&model, &back);
}

#[test]
fn the_round_trip_keeps_the_functions_of_a_richer_model() {
    // An input, a variable with a display name, an initial level, a regulation, annotations.
    let a = VariableName::new("a").unwrap();
    let b = VariableName::new("b").unwrap();
    let mut model = LogicalModel::new();
    let mut a_variable = Variable::new(a.clone());
    a_variable.set_initial_level(Level::new(1)).unwrap();
    model.add_variable(a_variable).unwrap();
    let mut b_variable = Variable::new(b.clone());
    b_variable.set_display_name("B gene");
    model.add_variable(b_variable).unwrap();
    model
        .add_regulation(Regulation::new(a.clone(), b.clone()).with_sign(Sign::Negative))
        .unwrap();
    model
        .set_update_function(
            &b,
            UpdateFunction::Specified {
                terms: vec![
                    Term::new(
                        Level::new(1),
                        Condition::comparison(a.clone(), ComparisonOperator::Equal, Level::new(0)),
                    ),
                    Term::new(Level::new(0), Condition::True),
                ],
                default_level: Level::new(0),
            },
        )
        .unwrap();

    let conversion = maboss::from_logical(&model, &ConversionOptions::default())
        .expect("the model expresses in MaBoSS");
    // The content the format cannot write is reported, never dropped silently.
    let codes: Vec<&str> = conversion
        .report()
        .entries()
        .iter()
        .map(|entry| entry.code())
        .collect();
    assert!(codes.contains(&"initial-level-dropped"));
    assert!(codes.contains(&"display-name-dropped"));
    assert!(codes.contains(&"regulation-not-expressible"));

    let reread = MaBoSSModel::read_parts(conversion.into_value().write_parts())
        .expect("the written parts read")
        .into_value();
    let back = maboss::to_logical(&reread)
        .expect("the written model converts")
        .into_value();
    functions_agree(&model, &back);
}

#[test]
fn an_input_is_written_as_the_identity_and_reads_back_as_one() {
    let model = two_variable_model();
    let written = maboss::from_logical(&model, &ConversionOptions::default())
        .expect("the model expresses in MaBoSS")
        .into_value();
    // `a` is an input; the written network gives it the identity function.
    let network = written.network();
    let a = network.find_node("a").expect("the node a");
    assert!(
        a.attribute("logic")
            .expect("the logic attribute")
            .value()
            .as_expression()
            .is_some()
    );
    let reread = MaBoSSModel::read_parts(written.write_parts())
        .expect("the written parts read")
        .into_value();
    let back = maboss::to_logical(&reread)
        .expect("the written model converts")
        .into_value();
    functions_agree(&model, &back);
    // The input of the model reads back as the identity function the encoding writes.
    let a_back = back
        .find_variable(&VariableName::new("a").unwrap())
        .unwrap();
    assert!(matches!(
        a_back.update_function(),
        UpdateFunction::Specified { .. }
    ));
}

// -------------------------------------------------------------------------------------------------
// The import: what it reads, and what it reports
// -------------------------------------------------------------------------------------------------

#[test]
fn the_rates_define_the_function_and_their_loss_is_reported() {
    // The node `x` has a `logic` that disagrees with its rates: the rates win.
    let model = read_model("node x { logic = 0; rate_up = 1; rate_down = 0; }\n", "");
    let conversion = maboss::to_logical(&model).expect("the model converts");
    let codes: Vec<&str> = conversion
        .report()
        .entries()
        .iter()
        .map(|entry| entry.code())
        .collect();
    assert!(codes.contains(&"rates-dropped"));
    assert!(codes.contains(&"logic-disagrees"));
    // The derived function is the constant true: (!x & 1 > 0) | (x & !(0 > 0)).
    let back = conversion.into_value();
    let x = back
        .find_variable(&VariableName::new("x").unwrap())
        .expect("the variable x");
    assert!(matches!(
        x.update_function(),
        UpdateFunction::Specified { .. }
    ));
    // Every state selects level 1.
    functions_agree(&back, &constant_model("x", 1));
}

/// A one-variable model whose variable selects the constant level.
fn constant_model(name: &str, level: u32) -> LogicalModel {
    let name = VariableName::new(name).unwrap();
    let mut model = LogicalModel::new();
    model.add_variable(Variable::new(name.clone())).unwrap();
    model
        .set_update_function(
            &name,
            UpdateFunction::Specified {
                terms: vec![],
                default_level: Level::new(level),
            },
        )
        .unwrap();
    model
}

#[test]
fn the_logic_attribute_that_agrees_is_not_reported() {
    // `x` reads its rates from `@logic`; the rates derive the logic, and the comparison agrees.
    let model = read_model(
        "\
node x { logic = y; rate_up = @logic ? 1 : 0; rate_down = @logic ? 0 : 1; }
node y { logic = 1; }
",
        "",
    );
    let conversion = maboss::to_logical(&model).expect("the model converts");
    let codes: Vec<&str> = conversion
        .report()
        .entries()
        .iter()
        .map(|entry| entry.code())
        .collect();
    // `x` loses its rates; `y` has none to lose — its dynamics are the logic.
    assert_eq!(codes.iter().filter(|c| **c == "rates-dropped").count(), 1);
    assert!(!codes.contains(&"logic-disagrees"));
    let back = conversion.into_value();
    // The function of `x` is `y`: true exactly when `y` is. (`y` is always true, and the
    // comparison reads every state of the two variables.)
    functions_agree(&back, &model_x_follows_y());
}

/// The two-variable model the comparison expects: `y` always true, `x` following `y`.
fn model_x_follows_y() -> LogicalModel {
    let mut model = LogicalModel::new();
    let x = VariableName::new("x").unwrap();
    let y = VariableName::new("y").unwrap();
    model.add_variable(Variable::new(y.clone())).unwrap();
    model.add_variable(Variable::new(x.clone())).unwrap();
    model
        .set_update_function(
            &y,
            UpdateFunction::Specified {
                terms: vec![],
                default_level: Level::new(1),
            },
        )
        .unwrap();
    model
        .set_update_function(
            &x,
            UpdateFunction::Specified {
                terms: vec![Term::new(
                    Level::new(1),
                    Condition::comparison(y, ComparisonOperator::GreaterOrEqual, Level::new(1)),
                )],
                default_level: Level::new(0),
            },
        )
        .unwrap();
    model
}

#[test]
fn a_node_with_neither_rates_nor_logic_is_an_input() {
    let model = read_model(
        "\
node i { }
node x { logic = i; }
",
        "",
    );
    let back = maboss::to_logical(&model)
        .expect("the model converts")
        .into_value();
    let i = back
        .find_variable(&VariableName::new("i").unwrap())
        .expect("the variable i");
    assert!(
        i.update_function().is_unknown(),
        "the node with neither rates nor logic is the input of the common model"
    );
    assert!(back.is_input(&VariableName::new("i").unwrap()));
    // `x` follows `i`: the function of `x` is true exactly when `i` is.
    assert!(
        back.find_variable(&VariableName::new("x").unwrap())
            .is_some()
    );
    let mut expected = LogicalModel::new();
    expected
        .add_variable(Variable::new(VariableName::new("i").unwrap()))
        .unwrap();
    expected
        .add_variable(Variable::new(VariableName::new("x").unwrap()))
        .unwrap();
    expected
        .set_update_function(
            &VariableName::new("x").unwrap(),
            UpdateFunction::Specified {
                terms: vec![Term::new(
                    Level::new(1),
                    Condition::comparison(
                        VariableName::new("i").unwrap(),
                        ComparisonOperator::GreaterOrEqual,
                        Level::new(1),
                    ),
                )],
                default_level: Level::new(0),
            },
        )
        .unwrap();
    // The input of `back` is the identity for the comparison.
    functions_agree(&back, &expected);
}

#[test]
fn the_arithmetic_of_a_rate_is_read_by_evaluating_the_function() {
    // `($k + 1) * y` is outside the syntactic fragment (`$k + 1` is not a value of 0 or 1), so
    // the function is read by evaluating it in every state. With `$k = 2` the upward transition
    // fires exactly when `y` does, and the downward one never: the function of `x` is
    // `!x & y`.
    let model = read_model(
        "\
node y { logic = 1; }
node x { logic = 0; rate_up = ($k + 1) * y; rate_down = 1; }
",
        "$k = 2;\n",
    );
    let conversion = maboss::to_logical(&model).expect("the model converts");
    let codes: Vec<&str> = conversion
        .report()
        .entries()
        .iter()
        .map(|entry| entry.code())
        .collect();
    assert!(
        codes.contains(&"logic-disagrees"),
        "the logic of `x` is 0 and the rates derive !x & y"
    );
    let back = conversion.into_value();
    let expected = model_with_arithmetic();
    functions_agree(&back, &expected);
}

/// `!x & y` over `x` and `y`, as a common model; `y` is the constant true.
fn model_with_arithmetic() -> LogicalModel {
    let mut model = LogicalModel::new();
    let x = VariableName::new("x").unwrap();
    let y = VariableName::new("y").unwrap();
    model.add_variable(Variable::new(y.clone())).unwrap();
    model.add_variable(Variable::new(x.clone())).unwrap();
    model
        .set_update_function(
            &y,
            UpdateFunction::Specified {
                terms: vec![],
                default_level: Level::new(1),
            },
        )
        .unwrap();
    model
        .set_update_function(
            &x,
            UpdateFunction::Specified {
                terms: vec![Term::new(
                    Level::new(1),
                    Condition::and(vec![
                        Condition::Not(Box::new(Condition::comparison(
                            x.clone(),
                            ComparisonOperator::GreaterOrEqual,
                            Level::new(1),
                        ))),
                        Condition::comparison(y, ComparisonOperator::GreaterOrEqual, Level::new(1)),
                    ]),
                )],
                default_level: Level::new(0),
            },
        )
        .unwrap();
    model
}

#[test]
fn the_xor_operator_of_a_rate_is_expanded_and_reported() {
    let model = read_model("node x { logic = y ^ 1; }\nnode y { logic = 1; }\n", "");
    let conversion = maboss::to_logical(&model).expect("the model converts");
    let codes: Vec<&str> = conversion
        .report()
        .entries()
        .iter()
        .map(|entry| entry.code())
        .collect();
    assert!(codes.contains(&"operator-expanded"));
    let back = conversion.into_value();
    // `y ^ 1` is the negation of `y`: the function of `x` is `!y`.
    let mut expected = LogicalModel::new();
    let x = VariableName::new("x").unwrap();
    let y = VariableName::new("y").unwrap();
    expected.add_variable(Variable::new(x.clone())).unwrap();
    expected.add_variable(Variable::new(y.clone())).unwrap();
    expected
        .set_update_function(
            &y,
            UpdateFunction::Specified {
                terms: vec![],
                default_level: Level::new(1),
            },
        )
        .unwrap();
    expected
        .set_update_function(
            &x,
            UpdateFunction::Specified {
                terms: vec![Term::new(
                    Level::new(1),
                    Condition::Not(Box::new(Condition::comparison(
                        y,
                        ComparisonOperator::GreaterOrEqual,
                        Level::new(1),
                    ))),
                )],
                default_level: Level::new(0),
            },
        )
        .unwrap();
    functions_agree(&back, &expected);
}

#[test]
fn the_content_of_the_configuration_and_of_the_file_is_reported() {
    let model = MaBoSSModel::read_parts([
        (
            "model.bnd".to_owned(),
            "// a comment\nSINGLE_EXPRESSION a & b;\ntargets , factors;\nnode x { logic = 1; }\n"
                .to_owned(),
        ),
        (
            "model.cfg".to_owned(),
            "// another comment\nmax_time = 100;\nx.istate = 1;\nx.rate = 1: 2, 2: 1;\n[x].istate = 0.5[0], 0.5[1];\n$unused = 3;\n".to_owned(),
        ),
        (
            "extra.cfg".to_owned(),
            "$other = 4;\n".to_owned(),
        ),
    ])
    .expect("the fixture reads")
    .into_value();
    let conversion = maboss::to_logical(&model).expect("the model converts");
    let entries: Vec<(&str, String)> = conversion
        .report()
        .entries()
        .iter()
        .map(|entry| (entry.code(), entry.message().to_owned()))
        .collect();
    let count = |code: &str| entries.iter().filter(|(c, _)| *c == code).count();
    assert_eq!(count("comments-dropped"), 2, "the comments of both files");
    assert_eq!(
        count("element-not-expressible"),
        2,
        "the single expression and the header"
    );
    assert_eq!(
        count("config-content-dropped"),
        5,
        "the run setting, the node attribute, the schedule, the group and the second configuration"
    );
}

// -------------------------------------------------------------------------------------------------
// The import: the errors that name their offender
// -------------------------------------------------------------------------------------------------

#[test]
fn a_parameter_without_a_value_is_an_error_that_names_it() {
    let model = read_model("node x { rate_up = $k; rate_down = 0; }\n", "");
    let error = maboss::to_logical(&model).expect_err("the parameter has no value");
    assert_eq!(error_codes(&error), vec!["missing-parameter"]);
    let message = first_error_message(&error);
    assert!(
        message.contains("$k"),
        "the error names the parameter: {message}"
    );
    assert!(message.contains('x'), "the error names the node: {message}");
}

#[test]
fn a_rate_that_is_not_decidable_is_an_error_that_names_it() {
    // `$k / $z` with `$z = 0` is an infinity in every state: its sign is not a number.
    let model = read_model(
        "node x { rate_up = $k / $z; rate_down = 0; }\n",
        "$k = 1;\n$z = 0;\n",
    );
    let error = maboss::to_logical(&model).expect_err("the rate is not decidable");
    assert_eq!(error_codes(&error), vec!["rate-not-decidable"]);
    let message = first_error_message(&error);
    assert!(message.contains('x'), "the error names the node: {message}");
}

#[test]
fn a_user_function_is_an_error_that_names_it() {
    let model = read_model("node x { rate_up = test(x); rate_down = 0; }\n", "");
    let error = maboss::to_logical(&model).expect_err("the function is not in the file");
    assert_eq!(error_codes(&error), vec!["unknown-function"]);
    assert!(first_error_message(&error).contains("test"));
}

#[test]
fn the_built_in_functions_are_errors_that_name_the_rate_and_the_node() {
    // `log` and `exp` are the two functions the reference interprets; the common model holds
    // only uninterpreted calls, so the conversion refuses them.
    let model = read_model(
        "node x { logic = 1; rate_up = @logic ? 1 : log(1.0, 2); rate_down = 0; }\n",
        "",
    );
    let error = maboss::to_logical(&model).expect_err("the call is interpreted");
    assert_eq!(error_codes(&error), vec!["rate-call-not-expressible"]);
    let message = first_error_message(&error);
    assert!(
        message.contains("rate_up"),
        "the error names the rate: {message}"
    );
    assert!(message.contains('x'), "the error names the node: {message}");
    assert!(
        message.contains("log"),
        "the error names the function: {message}"
    );

    let model = read_model(
        "node x { logic = 1; rate_up = 1; rate_down = exp(0); }\n",
        "",
    );
    let error = maboss::to_logical(&model).expect_err("the call is interpreted");
    let message = first_error_message(&error);
    assert!(
        message.contains("rate_down"),
        "the error names the rate: {message}"
    );
}

#[test]
fn an_unknown_alias_a_cycle_an_unknown_node_and_a_duplicate_are_errors() {
    let model = read_model("node x { rate_up = @nope; rate_down = 0; }\n", "");
    let error = maboss::to_logical(&model).expect_err("the alias is unknown");
    assert_eq!(error_codes(&error), vec!["unknown-alias"]);

    let model = read_model(
        "node x { rate_up = @a; a = @rate_up; rate_down = 0; }\n",
        "",
    );
    let error = maboss::to_logical(&model).expect_err("the aliases cycle");
    assert_eq!(error_codes(&error), vec!["alias-cycle"]);

    let model = read_model("node x { rate_up = nope; rate_down = 0; }\n", "");
    let error = maboss::to_logical(&model).expect_err("the node is unknown");
    assert_eq!(error_codes(&error), vec!["unknown-node"]);
    assert!(first_error_message(&error).contains("nope"));

    let model = read_model(
        "node x { rate_up = 1; rate_down = 0; }\nnode x { logic = 0; }\n",
        "",
    );
    let error = maboss::to_logical(&model).expect_err("the node is declared twice");
    assert_eq!(error_codes(&error), vec!["duplicate-node"]);
}

#[test]
fn a_configuration_that_does_not_denote_a_number_is_an_error() {
    let model = read_model("node x { logic = 1; }\n", "$k = foo;\n");
    let error = maboss::to_logical(&model).expect_err("the assignment is not a number");
    assert_eq!(error_codes(&error), vec!["unresolvable-parameter"]);
    assert!(first_error_message(&error).contains('k'));
}

#[test]
fn a_function_that_mentions_too_many_variables_is_an_error_that_names_it() {
    // Twenty variables plus the node itself: the state-enumeration reading holds twenty.
    let mut bnd = String::new();
    for index in 0..20 {
        bnd.push_str(&format!("node n{index} {{ logic = 1; }}\n"));
    }
    let mentions: Vec<String> = (0..20).map(|index| format!("n{index}")).collect();
    bnd.push_str(&format!(
        "node x {{ logic = 0; rate_up = $k * ({}); rate_down = 0; }}\n",
        mentions.join(" | ")
    ));
    let model = read_model(&bnd, "$k = 2.5;\n");
    let error = maboss::to_logical(&model).expect_err("the function mentions 21 variables");
    assert_eq!(error_codes(&error), vec!["function-state-space-too-large"]);
    let message = first_error_message(&error);
    assert!(
        message.contains("21"),
        "the error names the count: {message}"
    );
    assert!(message.contains('x'), "the error names the node: {message}");
}

#[test]
fn a_function_whose_evaluation_is_too_large_is_an_error() {
    // Twenty nodes: the states fit the limit, but the expression is large, and the product of
    // the two exceeds the work limit.
    let mut bnd = String::new();
    for index in 0..19 {
        bnd.push_str(&format!("node n{index} {{ logic = 1; }}\n"));
    }
    let terms: Vec<String> = (0..40)
        .map(|index| format!("$k * n{}", index % 19))
        .collect();
    bnd.push_str(&format!(
        "node x {{ logic = 0; rate_up = {}; rate_down = 0; }}\n",
        terms.join(" + ")
    ));
    let model = read_model(&bnd, "$k = 2.5;\n");
    let error = maboss::to_logical(&model).expect_err("the evaluation is too large");
    assert_eq!(error_codes(&error), vec!["function-evaluation-too-large"]);
    assert!(first_error_message(&error).contains('x'));
}

// -------------------------------------------------------------------------------------------------
// The export: the errors
// -------------------------------------------------------------------------------------------------

#[test]
fn a_multi_valued_model_is_refused_even_when_the_options_allow_a_change_of_dynamics() {
    let a = VariableName::new("a").unwrap();
    let mut model = LogicalModel::new();
    let mut a_variable = Variable::new(a.clone());
    a_variable.set_max_level(Level::new(2)).unwrap();
    model.add_variable(a_variable).unwrap();
    let options = ConversionOptions::default().with_dynamics(Dynamics::Allow);
    let error = maboss::from_logical(&model, &options)
        .expect_err("the MaBoSS format is Boolean and the encoding is not applied here");
    assert_eq!(error_codes(&error), vec!["multi-level-variable"]);

    // A comparison above level 1 is refused too, and so is a call of an uninterpreted function.
    let mut model = LogicalModel::new();
    let a = VariableName::new("a").unwrap();
    model.add_variable(Variable::new(a.clone())).unwrap();
    model
        .set_update_function(
            &a,
            UpdateFunction::Specified {
                terms: vec![Term::new(
                    Level::new(1),
                    Condition::comparison(
                        a.clone(),
                        ComparisonOperator::GreaterOrEqual,
                        Level::new(2),
                    ),
                )],
                default_level: Level::new(0),
            },
        )
        .unwrap();
    let error = maboss::from_logical(&model, &ConversionOptions::default())
        .expect_err("the comparison is above level 1");
    assert_eq!(error_codes(&error), vec!["multi-level-variable"]);

    let mut model = LogicalModel::new();
    let a = VariableName::new("a").unwrap();
    model.add_variable(Variable::new(a.clone())).unwrap();
    model
        .set_update_function(
            &a,
            UpdateFunction::Specified {
                terms: vec![Term::new(
                    Level::new(1),
                    Condition::Call {
                        function: "f".to_owned(),
                        arguments: vec![Condition::True],
                    },
                )],
                default_level: Level::new(0),
            },
        )
        .unwrap();
    let error = maboss::from_logical(&model, &ConversionOptions::default())
        .expect_err("the call has no syntax");
    assert_eq!(error_codes(&error), vec!["call-not-expressible"]);
}

#[test]
fn an_unknown_name_in_a_condition_and_a_partially_specified_variable_are_errors() {
    let a = VariableName::new("a").unwrap();
    let mut model = LogicalModel::new();
    model.add_variable(Variable::new(a.clone())).unwrap();
    model
        .set_update_function(
            &a,
            UpdateFunction::Specified {
                terms: vec![Term::new(
                    Level::new(1),
                    Condition::comparison(
                        VariableName::new("ghost").unwrap(),
                        ComparisonOperator::GreaterOrEqual,
                        Level::new(1),
                    ),
                )],
                default_level: Level::new(0),
            },
        )
        .unwrap();
    let error = maboss::from_logical(&model, &ConversionOptions::default())
        .expect_err("the condition names a variable the model does not define");
    assert_eq!(error_codes(&error), vec!["unknown-variable"]);

    // A variable that something regulates and nothing defines is partially specified.
    let a = VariableName::new("a").unwrap();
    let b = VariableName::new("b").unwrap();
    let mut model = LogicalModel::new();
    model.add_variable(Variable::new(a.clone())).unwrap();
    model.add_variable(Variable::new(b.clone())).unwrap();
    model
        .add_regulation(Regulation::new(a, b.clone()))
        .expect("the regulation");
    let error = maboss::from_logical(&model, &ConversionOptions::default())
        .expect_err("every node of a network has a function");
    assert_eq!(error_codes(&error), vec!["update-function-missing"]);
}

// -------------------------------------------------------------------------------------------------
// The names
// -------------------------------------------------------------------------------------------------

#[test]
fn a_name_the_grammar_cannot_hold_is_refused_or_rewritten_injectively() {
    // `a-b` is not an identifier, `1` starts with a digit, `and` is a keyword, and `a_b` and
    // `_1` are taken: the rewriting must find names that collide with nothing.
    let names = ["a-b", "a_b", "1", "_1", "and", "x+y"];
    let mut model = LogicalModel::new();
    for name in names {
        model
            .add_variable(Variable::new(VariableName::new(name).unwrap()))
            .expect("the name");
    }
    let error = maboss::from_logical(&model, &ConversionOptions::default())
        .expect_err("the names are refused by default");
    assert!(
        error_codes(&error)
            .iter()
            .all(|code| *code == "invalid-name"),
        "every refused name is the error `invalid-name`: {:?}",
        error_codes(&error)
    );
    assert_eq!(error.entries().len(), 4, "the four invalid names");

    let options = ConversionOptions::default().with_renaming(Renaming::Allow);
    let conversion = maboss::from_logical(&model, &options).expect("the rewriting succeeds");
    let renamed: Vec<_> = conversion
        .report()
        .entries()
        .iter()
        .filter(|entry| entry.code() == "renamed")
        .collect();
    assert_eq!(
        renamed.len(),
        4,
        "the four names are rewritten and reported"
    );

    // The written network reads back, its names are identifiers the grammar holds, and no two
    // variables share one.
    let reread = MaBoSSModel::read_parts(conversion.into_value().write_parts())
        .expect("the written parts read")
        .into_value();
    let network = reread.network();
    let mut seen: Vec<String> = Vec::new();
    for node in network.nodes() {
        let name = node.name().to_owned();
        assert!(
            name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                && name
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
                && !matches!(
                    name.to_ascii_lowercase().as_str(),
                    "node" | "single_expression" | "not" | "and" | "or" | "xor"
                ),
            "the name `{name}` is not an identifier of the grammar"
        );
        assert!(!seen.contains(&name), "the name `{name}` appears twice");
        seen.push(name);
    }
    assert_eq!(seen.len(), names.len());
}

// -------------------------------------------------------------------------------------------------
// Stack safety: a chain of a hundred thousand operators
// -------------------------------------------------------------------------------------------------

#[test]
fn a_chain_of_a_hundred_thousand_operators_survives_both_directions() {
    // The export: a condition a hundred thousand deep, built and written on the default thread
    // stack, and the written network reads back and converts.
    let leaf = Condition::comparison(
        VariableName::new("x").unwrap(),
        ComparisonOperator::GreaterOrEqual,
        Level::new(1),
    );
    let mut deep = leaf.clone();
    for _ in 0..100_000 {
        deep = Condition::And(vec![leaf.clone(), deep]);
    }
    let mut model = LogicalModel::new();
    let x = VariableName::new("x").unwrap();
    model.add_variable(Variable::new(x.clone())).unwrap();
    model
        .set_update_function(
            &x,
            UpdateFunction::Specified {
                terms: vec![Term::new(Level::new(1), deep)],
                default_level: Level::new(0),
            },
        )
        .unwrap();
    let written = maboss::from_logical(&model, &ConversionOptions::default())
        .expect("the export carries the deep condition")
        .into_value();
    let parts = written.write_parts();
    let reread = MaBoSSModel::read_parts(parts)
        .expect("the written parts read")
        .into_value();
    let back = maboss::to_logical(&reread)
        .expect("the deep function converts")
        .into_value();
    // The function of `x` is `x & x & … & x`, which is `x`.
    functions_agree(&model, &back);

    // The import: a rate a hundred thousand negations deep reads on the default thread stack.
    let bnd = format!(
        "node x {{ rate_up = {}x; rate_down = 0; }}\n",
        "!".repeat(100_000)
    );
    let model = model_without_config(&bnd);
    let back = maboss::to_logical(&model)
        .expect("the deep rate converts")
        .into_value();
    assert!(back.find_variable(&x).is_some());
}

#[test]
fn input_handling_omit_writes_the_node_without_attributes() {
    use biodivine_lib_io_logical::InputHandling;

    let model = two_variable_model();
    let options = ConversionOptions::new().with_input_handling(InputHandling::Omit);
    let written = maboss::from_logical(&model, &options)
        .expect("the model expresses in MaBoSS")
        .into_value();
    // `a` is an input; under Omit the format's own encoding stands: a node with no attributes.
    let network = written.network();
    let a = network.find_node("a").expect("the node a");
    assert!(
        a.attributes().next().is_none(),
        "the input node must hold no attributes: {:?}",
        a.items()
    );
    let reread = MaBoSSModel::read_parts(written.write_parts())
        .expect("the written parts read")
        .into_value();
    let back = maboss::to_logical(&reread)
        .expect("the written model converts")
        .into_value();
    functions_agree(&model, &back);
    // The input reads back as an input: unknown function, nothing regulating it.
    let a_back = back
        .find_variable(&VariableName::new("a").unwrap())
        .unwrap();
    assert!(back.is_input(a_back.identifier()));
    // The identity handling is unchanged: the input gets the identity function.
    let identity = maboss::from_logical(&model, &ConversionOptions::default())
        .expect("the model expresses in MaBoSS")
        .into_value();
    assert!(
        identity
            .network()
            .find_node("a")
            .expect("the node a")
            .attribute("logic")
            .is_some()
    );
}
