//! The fixture tests of the BMA converter: the limit on the function-table enumeration and the
//! error that names an over-limit table, the range shift and the one-level-per-step report, the
//! names the common model cannot keep, the two reading routes and their agreement, the constant
//! and default functions, the export of Boolean and multi-valued models and the equality of the
//! function tables they read back to, and the errors the writing refuses.

#![cfg(feature = "bma")]

mod common;

use std::collections::{BTreeMap, HashMap};

use biodivine_lib_io_bma::{
    BmaLayout, BmaModel, BmaNetwork, BmaRelationship, BmaVariable, RelationshipType,
    update_function::BmaUpdateFunction,
};
use biodivine_lib_io_logical::{
    ComparisonOperator, Condition, ConversionOptions, Level, LogicalModel, Term, UpdateFunction,
    Variable, VariableName, bma,
};
use common::{functions_equal, shared_level_bdds};

/// Compares the update functions of two models under the unary-state constraint: the BDDs of the
/// shared encoding, conjoined with "bit `k` implies bit `k - 1`" for every multi-valued variable.
///
/// The row conditions of a function-table reading compare the levels of a multi-valued variable
/// with exact values, and `[x == 2] or [x == 3]` and `[x >= 2]` are the same function of the
/// *levels* but different BDDs over the free state bits. The two agree exactly on the unary
/// states — the patterns a valid state of the encoding holds — which is the constraint.
fn functions_equal_unary(
    first: &LogicalModel,
    second: &LogicalModel,
) -> Result<Option<String>, String> {
    use biodivine_lib_bdd::Bdd;
    let encoding = shared_level_bdds(first, second).map_err(|error| error.message().to_string())?;
    let mut constraint: Bdd = encoding.variables.mk_true();
    for bits in &encoding.bits {
        for pair in bits.windows(2) {
            let higher = encoding.variables.mk_literal(pair[1], true);
            let lower = encoding.variables.mk_literal(pair[0], true);
            constraint = constraint.and(&higher.imp(&lower));
        }
    }
    let false_bdd = encoding.variables.mk_false();
    for (index, variable) in first.variables().iter().enumerate() {
        for (level, (one, other)) in encoding.first[index]
            .iter()
            .zip(encoding.second[index].iter())
            .enumerate()
        {
            if constraint.and(&one.xor(other)) != false_bdd {
                return Ok(Some(format!(
                    "{} at selected level {}",
                    variable.identifier(),
                    level + 1
                )));
            }
        }
    }
    Ok(None)
}

/// A BMA model from its variables and relationships.
fn model(variables: Vec<BmaVariable>, relationships: Vec<BmaRelationship>) -> BmaModel {
    BmaModel::new(
        BmaNetwork::new(variables, relationships),
        BmaLayout::default(),
        BTreeMap::new(),
    )
}

/// A Boolean variable with the formula `formula`.
fn boolean(id: u32, name: &str, formula: &str) -> BmaVariable {
    BmaVariable::new(
        id,
        name,
        (0, 1),
        Some(BmaUpdateFunction::try_from(formula).expect("the fixture formula parses")),
    )
}

fn name(text: &str) -> VariableName {
    VariableName::new(text).expect("the fixture name is not empty")
}

// --- the limit on the function-table enumeration ------------------------------------------------

/// A formula outside the node-by-node fragment (`+` is arithmetic the fragment does not cover),
/// so the reading enumerates its function table.
fn arithmetic_formula() -> BmaUpdateFunction {
    BmaUpdateFunction::try_from("var(1) + var(2) + var(3)").expect("the fixture formula parses")
}

#[test]
fn a_function_table_over_the_limit_is_an_error_naming_its_size() {
    // Three Boolean regulators: the table has 2^3 = 8 rows. The limit is 4, so the reading is
    // refused with an error that names the size and the limit — not a hang, not an out-of-memory.
    let model = model(
        vec![
            boolean(0, "x", "0"),
            boolean(1, "a", "0"),
            boolean(2, "b", "0"),
            boolean(3, "c", "0"),
            BmaVariable::new(4, "y", (0, 1), Some(arithmetic_formula().clone())),
        ],
        Vec::new(),
    );
    let options = bma::BmaImportOptions::new().with_table_size_limit(4);
    let error = bma::to_logical_with(&model, &options).expect_err("the table is over the limit");
    let entries = error.entries();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].code(), "function-table-too-large");
    let message = entries[0].message();
    assert!(
        message.contains("8 rows"),
        "the error names the size: {message}"
    );
    assert!(
        message.contains("limit 4"),
        "the error names the limit: {message}"
    );
    assert!(
        message.contains("with_table_size_limit"),
        "the error says how to raise the limit: {message}"
    );
}

#[test]
fn raising_the_limit_lets_the_same_table_be_read() {
    // The same model, read with the limit raised above its 8 rows: the table is evaluated, and
    // the function is the one the formula states — `a + b + c`, rounded into the range 0..1, so
    // level 1 exactly when at least one regulator holds.
    let model = model(
        vec![
            boolean(0, "x", "0"),
            boolean(1, "a", "0"),
            boolean(2, "b", "0"),
            boolean(3, "c", "0"),
            BmaVariable::new(4, "y", (0, 1), Some(arithmetic_formula())),
        ],
        Vec::new(),
    );
    let options = bma::BmaImportOptions::new().with_table_size_limit(8);
    let conversion = bma::to_logical_with(&model, &options).expect("the table fits the limit");
    let y = conversion
        .value()
        .find_variable(&name("y"))
        .expect("the variable is there");
    let terms = y.update_function().terms().expect("y has a function");
    assert_eq!(terms.len(), 1);
    assert_eq!(terms[0].level(), Level::new(1));
    // The condition is the disjunction of the seven rows that select level 1.
    let Condition::Or(rows) = &terms[0].condition() else {
        panic!(
            "the condition is the disjunction of the rows: {:?}",
            terms[0].condition()
        );
    };
    assert_eq!(rows.len(), 7);
    assert_eq!(conversion.report().entries().len(), 0);
}

#[test]
fn a_table_of_a_thousand_regulators_is_refused_without_enumerating() {
    // A formula mentioning 60 Boolean variables has 2^60 rows: the reading refuses it with the
    // size named, promptly — the product saturates, and no row is evaluated.
    let mut variables: Vec<BmaVariable> = (0..60)
        .map(|id| boolean(id, &format!("v{id}"), "0"))
        .collect();
    let references: Vec<String> = (0..60).map(|id| format!("var({id})")).collect();
    let formula = references.join(" + ");
    variables.push(BmaVariable::new(
        60,
        "y",
        (0, 1),
        Some(BmaUpdateFunction::try_from(formula.as_str()).expect("the fixture parses")),
    ));
    let model = model(variables, Vec::new());
    let error = bma::to_logical(&model).expect_err("the table is astronomically large");
    assert_eq!(error.entries()[0].code(), "function-table-too-large");
}

/// The operand bookkeeping of the formula analysis: every node replaces the values of its
/// children on the operand stack with its own, so a formula of any shape — a binary operation, a
/// multi-argument aggregation, a mix — leaves exactly one value, and the reading succeeds. A
/// leak of one value per binary node was invisible in a release build (the root value is unused
/// when the formula is outside the fragment) and tripped the invariant in a debug build; the
/// test asserts the reading both succeeds and reads the function the formula states.
#[test]
fn a_formula_of_any_shape_is_read_to_the_function_it_states() {
    // `+` is binary arithmetic outside the fragment and `avg` a multi-argument aggregation, so
    // all three formulas go through the evaluation reading. With the ranges 0..=1 everywhere
    // the normalization is the identity and the rounding clamps: `a` is `b or c`, `b` is
    // `a or c` and `c` is `a or b` (an average of levels rounds up unless every value is 0).
    let variables = vec![
        boolean(1, "a", "var(2) + var(3)"),
        boolean(2, "b", "avg(var(1), var(3), 1)"),
        boolean(3, "c", "var(1) + var(2)"),
    ];
    let read = bma::to_logical(&model(variables, Vec::new()))
        .expect("the reading succeeds for every formula shape")
        .into_value();

    let mut expected = LogicalModel::new();
    let at_least_one = |other: &str| {
        Condition::comparison(
            name(other),
            ComparisonOperator::GreaterOrEqual,
            Level::new(1),
        )
    };
    for (variable, condition) in [
        (
            "a",
            Condition::or(vec![at_least_one("b"), at_least_one("c")]),
        ),
        (
            "b",
            Condition::or(vec![at_least_one("a"), at_least_one("c")]),
        ),
        (
            "c",
            Condition::or(vec![at_least_one("a"), at_least_one("b")]),
        ),
    ] {
        let mut variable = Variable::new(name(variable));
        variable
            .set_update_function(UpdateFunction::Specified {
                terms: vec![Term::new(Level::new(1), condition)],
                default_level: Level::new(0),
            })
            .expect("the level fits the variable");
        expected.add_variable(variable).expect("the name is new");
    }

    let difference = functions_equal(&read, &expected).expect("the models are comparable");
    assert!(
        difference.is_none(),
        "the reading differs from the stated function at `{}`",
        difference.unwrap_or_default()
    );
}

// --- the two reading routes agree --------------------------------------------------------------

#[test]
fn the_node_by_node_route_agrees_with_the_evaluation_route() {
    // The same formula read both ways: through the node-by-node mapping (a Boolean target in the
    // fragment) and through the evaluation of every row (the limit raised, the formula forced out
    // of the fragment by a redundant `avg` of one argument, which the fragment does not cover).
    let formula = "max(min(var(0), (1 - var(1))), var(2))";
    let symbolic_model = model(
        vec![
            boolean(0, "a", "0"),
            boolean(1, "b", "0"),
            boolean(2, "c", "0"),
            boolean(3, "y", formula),
        ],
        Vec::new(),
    );
    let symbolic = bma::to_logical(&symbolic_model)
        .expect("the symbolic reading succeeds")
        .into_value();

    let evaluated_model = model(
        vec![
            boolean(0, "a", "0"),
            boolean(1, "b", "0"),
            boolean(2, "c", "0"),
            BmaVariable::new(
                3,
                "y",
                (0, 1),
                Some(
                    BmaUpdateFunction::try_from(format!("avg({formula})").as_str())
                        .expect("the fixture formula parses"),
                ),
            ),
        ],
        Vec::new(),
    );
    let evaluated = bma::to_logical(&evaluated_model)
        .expect("the evaluation reading succeeds")
        .into_value();

    let difference = functions_equal(&symbolic, &evaluated).expect("the models are comparable");
    assert!(
        difference.is_none(),
        "the two routes disagree at `{}`",
        difference.unwrap_or_default()
    );
}

#[test]
fn a_deep_formula_is_read_without_recursion() {
    // A formula nesting 2,000 `max` groups — deeper than the inline evaluation limit, and in the
    // node-by-node fragment, so the reading walks it on an explicit stack and never recurses.
    let depth = 2_000;
    let mut formula = String::from("var(0)");
    for _ in 0..depth {
        formula = format!("max(var(0), ({formula}))");
    }
    let model = model(
        vec![
            boolean(0, "a", "0"),
            BmaVariable::new(
                1,
                "y",
                (0, 1),
                Some(BmaUpdateFunction::try_from(formula.as_str()).expect("the fixture parses")),
            ),
        ],
        Vec::new(),
    );
    let conversion = bma::to_logical(&model).expect("the deep formula is read");
    let y = conversion.value().find_variable(&name("y")).unwrap();
    assert!(y.update_function().terms().is_some());
}

#[test]
fn a_deep_formula_outside_the_fragment_is_evaluated_on_a_large_stack() {
    // The same depth, but the formula is outside the fragment (`+`), so the reading evaluates it
    // in every row — recursively, on the dedicated thread the conversion spawns. The walk of the
    // test itself stays on an explicit stack.
    let depth = 300;
    let mut formula = String::from("var(0) + var(1)");
    for _ in 0..depth {
        formula = format!("max(var(0), ({formula}))");
    }
    let model = model(
        vec![
            boolean(0, "a", "0"),
            boolean(1, "b", "0"),
            BmaVariable::new(
                2,
                "y",
                (0, 1),
                Some(BmaUpdateFunction::try_from(formula.as_str()).expect("the fixture parses")),
            ),
        ],
        Vec::new(),
    );
    let conversion = bma::to_logical(&model).expect("the deep formula is evaluated");
    let y = conversion.value().find_variable(&name("y")).unwrap();
    let terms = y.update_function().terms().expect("y has a function");
    // `max(a, a + b)` over Boolean values: level 1 exactly when `a` holds or `b` holds... a is
    // always 0 in the table's first regulator, so the level follows `b` alone when `a` is 0 —
    // the single term is the disjunction of the rows selecting 1.
    assert_eq!(terms.len(), 1);
}

// --- the range shift and the one-level-per-step report ------------------------------------------

#[test]
fn a_range_that_does_not_start_at_zero_is_shifted_and_reported() {
    // The variable `y` holds 2, 3, 4. The common model holds levels 0, 1, 2, and the condition
    // of a term compares the shifted levels.
    let model = model(
        vec![
            boolean(0, "a", "0"),
            BmaVariable::new(
                1,
                "y",
                (2, 4),
                Some(BmaUpdateFunction::try_from("var(0)").expect("the fixture parses")),
            ),
        ],
        Vec::new(),
    );
    let conversion = bma::to_logical(&model).expect("the shifted range is read");
    let y = conversion.value().find_variable(&name("y")).unwrap();
    assert_eq!(y.max_level(), Level::new(2));

    let shifted: Vec<&_> = conversion
        .report()
        .entries()
        .iter()
        .filter(|entry| entry.code() == "range-shifted")
        .collect();
    assert_eq!(shifted.len(), 1);
    assert_eq!(shifted[0].variable(), Some(&name("y")));

    // The function: the normalized value of `a` (range 0..1) in the range 2..4 is 2 + 2a, which
    // rounds to 2 or 4 — the levels 0 and 2 of the shifted variable. The term at level 2 holds
    // exactly when `a` holds.
    let terms = y.update_function().terms().expect("y has a function");
    assert_eq!(terms.len(), 1);
    assert_eq!(terms[0].level(), Level::new(2));
    // The row condition is the conjunction of equalities: `a == 1` at the shifted level.
    assert!(matches!(
        &terms[0].condition(),
        Condition::Comparison { variable, operator: ComparisonOperator::Equal, level }
            if variable.as_str() == "a" && *level == Level::new(1)
    ));
}

#[test]
fn the_node_by_node_route_reads_a_regulator_whose_range_does_not_start_at_zero() {
    // The target `y` is Boolean and the formula is in the fragment, so the reading is node by
    // node — and the regulator `x` holds 2, 3, 4. The normalization maps the range 2..4 into
    // 0..1, so `x >= 3` in the levels of the format is `x >= 1` in the levels of the common
    // model, and the condition of the term is the comparison of the shifted level.
    let model = model(
        vec![
            BmaVariable::new(0, "x", (2, 4), None),
            BmaVariable::new(
                1,
                "y",
                (0, 1),
                Some(
                    BmaUpdateFunction::try_from("max(var(0), var(0))").expect("the fixture parses"),
                ),
            ),
        ],
        Vec::new(),
    );
    let conversion = bma::to_logical(&model).expect("the model is read");
    let y = conversion.value().find_variable(&name("y")).unwrap();
    let terms = y.update_function().terms().expect("y has a function");
    assert_eq!(terms.len(), 1);
    assert_eq!(terms[0].level(), Level::new(1));
    // `max(x, x)` selects 1 exactly when the normalized `x` is at least 1/2 — the shifted level
    // 1 of `x`, its middle.
    assert!(matches!(
        &terms[0].condition(),
        Condition::Comparison { variable, operator: ComparisonOperator::GreaterOrEqual, level }
            if variable.as_str() == "x" && *level == Level::new(1)
    ));
    let shifted: Vec<&_> = conversion
        .report()
        .entries()
        .iter()
        .filter(|entry| entry.code() == "range-shifted")
        .collect();
    assert_eq!(shifted.len(), 1);
    assert_eq!(shifted[0].variable(), Some(&name("x")));
}

#[test]
fn a_multivalued_variable_reports_the_one_level_at_a_time_behaviour() {
    let model = model(
        vec![
            boolean(0, "a", "0"),
            BmaVariable::new(
                1,
                "y",
                (0, 3),
                Some(BmaUpdateFunction::try_from("var(0) * 3").expect("the fixture parses")),
            ),
        ],
        Vec::new(),
    );
    let conversion = bma::to_logical(&model).expect("the multivalued variable is read");
    let one_level: Vec<&_> = conversion
        .report()
        .entries()
        .iter()
        .filter(|entry| entry.code() == "one-level-per-step")
        .collect();
    assert_eq!(one_level.len(), 1);
    assert_eq!(one_level[0].variable(), Some(&name("y")));

    // The function: `a * 3` normalizes to 3a — the levels 0 and 3, so the term at level 3 holds
    // exactly when `a` does, and the levels 1 and 2 are never selected.
    let y = conversion.value().find_variable(&name("y")).unwrap();
    let terms = y.update_function().terms().expect("y has a function");
    assert_eq!(terms.len(), 1);
    assert_eq!(terms[0].level(), Level::new(3));
}

// --- the names the common model cannot keep ------------------------------------------------------

#[test]
fn empty_and_repeated_names_are_rewritten_injectively_and_reported() {
    let model = model(
        vec![
            boolean(0, "", "0"),
            boolean(1, "a", "0"),
            boolean(2, "a", "0"),
            boolean(3, "var_0", "0"),
            boolean(4, "", "0"),
        ],
        Vec::new(),
    );
    let conversion = bma::to_logical(&model).expect("the names are rewritten");
    let names: Vec<String> = conversion
        .value()
        .variables()
        .iter()
        .map(|variable| variable.identifier().to_string())
        .collect();
    // The first `a` is kept; the second becomes `a_2` (`var_0` is held by the third variable, so
    // the generated name of the first empty variable cannot take it either). The empty names
    // become `var_0`-style names that collide with nothing.
    let mut sorted = names.clone();
    sorted.sort();
    let mut distinct: Vec<&String> = sorted.iter().collect();
    distinct.dedup();
    assert_eq!(
        distinct.len(),
        names.len(),
        "the names are distinct: {names:?}"
    );
    assert!(names.contains(&"a".to_string()));
    assert!(names.iter().any(|n| n == "a_2"));

    let renamed: Vec<&_> = conversion
        .report()
        .entries()
        .iter()
        .filter(|entry| entry.code() == "renamed")
        .collect();
    assert_eq!(renamed.len(), 4, "every rewrite is reported: {names:?}");
    for entry in renamed {
        assert!(entry.variable().is_some());
    }
}

// --- the constant and the default function ------------------------------------------------------

#[test]
fn a_constant_variable_is_reported_and_held_at_level_zero() {
    let model = model(vec![BmaVariable::new(0, "k", (3, 3), None)], Vec::new());
    let conversion = bma::to_logical(&model).expect("the constant is read");
    let k = conversion.value().find_variable(&name("k")).unwrap();
    assert_eq!(k.max_level(), Level::new(0));
    assert!(
        k.update_function()
            .terms()
            .is_some_and(|terms| terms.is_empty())
    );
    let entries: Vec<&_> = conversion
        .report()
        .entries()
        .iter()
        .filter(|entry| entry.code() == "constant-variable")
        .collect();
    assert_eq!(entries.len(), 1);
}

#[test]
fn a_variable_without_a_formula_takes_the_default_function_and_reports_it() {
    // `y` has no formula and one activator `a` and one inhibitor `b`: the default function is
    // avg(a) - avg(b) = a - b, which over Boolean values normalizes into the range 0..1 as the
    // level 1 exactly when `a` holds and `b` does not.
    let model = model(
        vec![
            boolean(0, "a", "0"),
            boolean(1, "b", "0"),
            BmaVariable::new(2, "y", (0, 1), None),
        ],
        vec![
            BmaRelationship::new_activator(0, 0, 2),
            BmaRelationship::new_inhibitor(1, 1, 2),
        ],
    );
    let conversion = bma::to_logical(&model).expect("the default function is read");
    let y = conversion.value().find_variable(&name("y")).unwrap();
    let terms = y.update_function().terms().expect("y has a function");
    assert_eq!(terms.len(), 1);
    assert_eq!(terms[0].level(), Level::new(1));

    let entries: Vec<&_> = conversion
        .report()
        .entries()
        .iter()
        .filter(|entry| entry.code() == "default-update-function")
        .collect();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].variable(), Some(&name("y")));
}

// --- the reading of a model with relationships ---------------------------------------------------

#[test]
fn relationships_become_regulations_and_an_unknown_type_keeps_an_unknown_sign() {
    let model = model(
        vec![boolean(0, "a", "0"), boolean(1, "b", "0")],
        vec![
            BmaRelationship::new_activator(0, 0, 1),
            BmaRelationship::new_inhibitor(1, 1, 0),
            BmaRelationship::new(2, 0, 1, RelationshipType::Unknown("Stimulus".to_string())),
        ],
    );
    let conversion = bma::to_logical(&model).expect("the relationships are read");
    let regulations = conversion.value().regulations();
    assert_eq!(regulations.len(), 3);
    assert_eq!(
        regulations[0].sign(),
        biodivine_lib_io_logical::Sign::Positive
    );
    assert_eq!(
        regulations[1].sign(),
        biodivine_lib_io_logical::Sign::Negative
    );
    assert_eq!(
        regulations[2].sign(),
        biodivine_lib_io_logical::Sign::Unknown
    );
    let entries: Vec<&_> = conversion
        .report()
        .entries()
        .iter()
        .filter(|entry| entry.code() == "invalid-sign")
        .collect();
    assert_eq!(entries.len(), 1);
}

// --- the export ----------------------------------------------------------------------------------

/// A Boolean model: `b` follows `a` and `c`, `c` is an input.
fn boolean_model() -> LogicalModel {
    let a = name("a");
    let b = name("b");
    let c = name("c");
    let mut model = LogicalModel::new();
    model.add_variable(Variable::new(a.clone())).unwrap();
    let mut b_variable = Variable::new(b.clone());
    b_variable.set_max_level(Level::new(1)).unwrap();
    model.add_variable(b_variable).unwrap();
    model.add_variable(Variable::new(c.clone())).unwrap();
    model
        .add_regulation(
            biodivine_lib_io_logical::Regulation::new(a, b.clone())
                .with_sign(biodivine_lib_io_logical::Sign::Positive),
        )
        .unwrap();
    model
        .set_update_function(
            &b,
            UpdateFunction::Specified {
                terms: vec![Term::new(
                    Level::new(1),
                    Condition::and(vec![
                        Condition::comparison(
                            name("a"),
                            ComparisonOperator::GreaterOrEqual,
                            Level::new(1),
                        ),
                        Condition::or(vec![
                            Condition::comparison(
                                name("b"),
                                ComparisonOperator::GreaterOrEqual,
                                Level::new(1),
                            ),
                            Condition::comparison(
                                name("c"),
                                ComparisonOperator::GreaterOrEqual,
                                Level::new(1),
                            ),
                        ]),
                    ]),
                )],
                default_level: Level::new(0),
            },
        )
        .unwrap();
    model
}

#[test]
fn a_boolean_model_writes_and_reads_back_with_equal_functions() {
    let model = boolean_model();
    let conversion = bma::from_logical(&model, &ConversionOptions::default())
        .expect("the Boolean model is written");

    // The two inputs are written with the identity formula, and the report says so.
    let inputs: Vec<&_> = conversion
        .report()
        .entries()
        .iter()
        .filter(|entry| entry.code() == "input-as-identity")
        .collect();
    assert_eq!(inputs.len(), 2);
    assert!(
        inputs
            .iter()
            .any(|entry| entry.variable() == Some(&name("a")))
    );
    assert!(
        inputs
            .iter()
            .any(|entry| entry.variable() == Some(&name("c")))
    );

    // The formula of `b` is arithmetic, and it reads back as the function the model states.
    let json = conversion
        .value()
        .to_json_string()
        .expect("the model writes as JSON");
    let read_back = BmaModel::from_json_string(&json).expect("the JSON reads");
    let reread = bma::to_logical(&read_back).expect("the written model reads");
    let difference = functions_equal(&model, reread.value()).expect("the models are comparable");
    assert!(
        difference.is_none(),
        "the round trip differs at `{}`",
        difference.unwrap_or_default()
    );
}

#[test]
fn a_multivalued_model_writes_and_reads_back_with_equal_functions() {
    // `y` with levels 0..3: level 3 when `a` and `b` hold, level 2 when `a` holds and `b` does
    // not, level 1 when `c` holds, and level 0 otherwise. The terms overlap (the first match
    // wins), and the export makes them disjoint.
    let a = name("a");
    let b = name("b");
    let c = name("c");
    let y = name("y");
    let mut model = LogicalModel::new();
    for variable in [&a, &b, &c] {
        let mut v = Variable::new(variable.clone());
        v.set_max_level(Level::new(1)).unwrap();
        model.add_variable(v).unwrap();
    }
    let mut y_variable = Variable::new(y.clone());
    y_variable.set_max_level(Level::new(3)).unwrap();
    model.add_variable(y_variable).unwrap();
    let ge = |variable: VariableName| {
        Condition::comparison(variable, ComparisonOperator::GreaterOrEqual, Level::new(1))
    };
    model
        .set_update_function(
            &y,
            UpdateFunction::Specified {
                terms: vec![
                    Term::new(
                        Level::new(3),
                        Condition::and(vec![ge(a.clone()), ge(b.clone())]),
                    ),
                    Term::new(
                        Level::new(2),
                        Condition::and(vec![
                            ge(a.clone()),
                            Condition::Not(Box::new(ge(b.clone()))),
                        ]),
                    ),
                    Term::new(Level::new(1), ge(c.clone())),
                ],
                default_level: Level::new(0),
            },
        )
        .unwrap();

    let conversion = bma::from_logical(&model, &ConversionOptions::default())
        .expect("the multivalued model is written");

    // The one-level-per-step behaviour of the format is reported for the multivalued variable.
    let one_level: Vec<&_> = conversion
        .report()
        .entries()
        .iter()
        .filter(|entry| entry.code() == "one-level-per-step")
        .collect();
    assert_eq!(one_level.len(), 1);
    assert_eq!(one_level[0].variable(), Some(&y));

    let json = conversion
        .value()
        .to_json_string()
        .expect("the model writes as JSON");
    let read_back = BmaModel::from_json_string(&json).expect("the JSON reads");
    let reread = bma::to_logical(&read_back).expect("the written model reads");
    let difference = functions_equal(&model, reread.value()).expect("the models are comparable");
    assert!(
        difference.is_none(),
        "the round trip differs at `{}`",
        difference.unwrap_or_default()
    );
}

#[test]
fn a_shifted_range_is_written_from_zero() {
    // The common model always holds levels from 0, and the export writes the range 0..=max.
    let mut model = LogicalModel::new();
    let x = name("x");
    let mut x_variable = Variable::new(x.clone());
    x_variable.set_max_level(Level::new(2)).unwrap();
    model.add_variable(x_variable).unwrap();
    model
        .set_update_function(
            &x,
            UpdateFunction::Specified {
                terms: vec![Term::new(
                    Level::new(2),
                    Condition::comparison(x.clone(), ComparisonOperator::Equal, Level::new(2)),
                )],
                default_level: Level::new(0),
            },
        )
        .unwrap();
    let conversion =
        bma::from_logical(&model, &ConversionOptions::default()).expect("the model is written");
    let written = conversion
        .value()
        .network()
        .find_variable(0)
        .expect("the variable");
    assert_eq!(written.range(), (0, 2));
}

#[test]
fn a_partially_specified_variable_is_refused() {
    let a = name("a");
    let b = name("b");
    let mut model = LogicalModel::new();
    model.add_variable(Variable::new(a.clone())).unwrap();
    model.add_variable(Variable::new(b.clone())).unwrap();
    model
        .add_regulation(biodivine_lib_io_logical::Regulation::new(a, b))
        .unwrap();
    // `b` has no update function and something regulates it: partially specified.
    let error = bma::from_logical(&model, &ConversionOptions::default())
        .expect_err("the partially specified variable is refused");
    assert_eq!(error.entries()[0].code(), "update-function-missing");
}

#[test]
fn a_call_of_an_uninterpreted_function_is_refused() {
    let a = name("a");
    let b = name("b");
    let mut model = LogicalModel::new();
    model.add_variable(Variable::new(a.clone())).unwrap();
    model.add_variable(Variable::new(b.clone())).unwrap();
    model
        .set_update_function(
            &b,
            UpdateFunction::Specified {
                terms: vec![Term::new(
                    Level::new(1),
                    Condition::call(
                        "f",
                        vec![Condition::comparison(
                            a,
                            ComparisonOperator::GreaterOrEqual,
                            Level::new(1),
                        )],
                    ),
                )],
                default_level: Level::new(0),
            },
        )
        .unwrap();
    let error =
        bma::from_logical(&model, &ConversionOptions::default()).expect_err("the call is refused");
    assert_eq!(error.entries()[0].code(), "call-not-expressible");
}

#[test]
fn a_condition_naming_an_unknown_variable_is_refused() {
    let mut model = LogicalModel::new();
    let b = name("b");
    let mut b_variable = Variable::new(b.clone());
    b_variable.set_max_level(Level::new(1)).unwrap();
    model.add_variable(b_variable).unwrap();
    model
        .set_update_function(
            &b,
            UpdateFunction::Specified {
                terms: vec![Term::new(
                    Level::new(1),
                    Condition::comparison(
                        name("ghost"),
                        ComparisonOperator::GreaterOrEqual,
                        Level::new(1),
                    ),
                )],
                default_level: Level::new(0),
            },
        )
        .unwrap();
    let error = bma::from_logical(&model, &ConversionOptions::default())
        .expect_err("the unknown name is refused");
    assert_eq!(error.entries()[0].code(), "unknown-variable");
}

#[test]
fn a_condition_above_the_maximum_level_is_refused() {
    let mut model = LogicalModel::new();
    let a = name("a");
    let b = name("b");
    model.add_variable(Variable::new(a.clone())).unwrap();
    let mut b_variable = Variable::new(b.clone());
    b_variable.set_max_level(Level::new(1)).unwrap();
    model.add_variable(b_variable).unwrap();
    model
        .set_update_function(
            &b,
            UpdateFunction::Specified {
                terms: vec![Term::new(
                    Level::new(1),
                    Condition::comparison(a, ComparisonOperator::GreaterOrEqual, Level::new(5)),
                )],
                default_level: Level::new(0),
            },
        )
        .unwrap();
    let error =
        bma::from_logical(&model, &ConversionOptions::default()).expect_err("the level is refused");
    assert_eq!(error.entries()[0].code(), "level-out-of-range");
}

#[test]
fn a_condition_nesting_beyond_the_formats_parser_is_refused() {
    // The parser of the format reads formulas nesting up to 20,000 groups; a condition deeper
    // than that cannot be written, and the conversion refuses it with the depth named.
    let mut model = LogicalModel::new();
    let a = name("a");
    let b = name("b");
    model.add_variable(Variable::new(a.clone())).unwrap();
    let mut b_variable = Variable::new(b.clone());
    b_variable.set_max_level(Level::new(1)).unwrap();
    model.add_variable(b_variable).unwrap();
    let mut condition = Condition::comparison(a, ComparisonOperator::GreaterOrEqual, Level::new(1));
    for _ in 0..20_001 {
        condition = Condition::Not(Box::new(condition));
    }
    model
        .set_update_function(
            &b,
            UpdateFunction::Specified {
                terms: vec![Term::new(Level::new(1), condition)],
                default_level: Level::new(0),
            },
        )
        .unwrap();
    let error = bma::from_logical(&model, &ConversionOptions::default())
        .expect_err("the deep condition is refused");
    assert_eq!(error.entries()[0].code(), "formula-too-deep");
}

// --- the errors of the reading -------------------------------------------------------------------

#[test]
fn an_invalid_formula_is_an_error_naming_the_variable() {
    let model = model(
        vec![BmaVariable::from_parts(
            0,
            "y".to_string(),
            (0, 1),
            Some(biodivine_lib_io_bma::Formula::Invalid(
                biodivine_lib_io_bma::update_function::InvalidBmaExpression::new(
                    "var(0 +",
                    6,
                    "an unbalanced group",
                ),
            )),
        )],
        Vec::new(),
    );
    let error = bma::to_logical(&model).expect_err("the invalid formula is refused");
    assert_eq!(error.entries()[0].code(), "invalid-formula");
    assert!(error.entries()[0].message().contains("unbalanced group"));
}

#[test]
fn a_formula_naming_an_unknown_variable_is_an_error() {
    let model = model(vec![boolean(0, "y", "var(7)")], Vec::new());
    let error = bma::to_logical(&model).expect_err("the unknown reference is refused");
    assert_eq!(error.entries()[0].code(), "unknown-variable");
}

#[test]
fn a_duplicate_variable_id_is_an_error() {
    let model = model(vec![boolean(0, "a", "0"), boolean(0, "b", "0")], Vec::new());
    let error = bma::to_logical(&model).expect_err("the duplicate id is refused");
    assert_eq!(error.entries()[0].code(), "duplicate-variable-id");
}

#[test]
fn an_inverted_range_is_an_error() {
    let model = model(vec![BmaVariable::new(0, "y", (3, 1), None)], Vec::new());
    let error = bma::to_logical(&model).expect_err("the inverted range is refused");
    assert_eq!(error.entries()[0].code(), "invalid-range");
}

#[test]
fn a_division_by_zero_in_a_function_is_an_error_naming_the_variable() {
    // `var(0) / (var(1) - 1)`: the row with `b = 1` divides by zero.
    let model = model(
        vec![
            boolean(0, "a", "0"),
            boolean(1, "b", "0"),
            BmaVariable::new(
                2,
                "y",
                (0, 1),
                Some(
                    BmaUpdateFunction::try_from("var(0) / (var(1) - 1)")
                        .expect("the fixture formula parses"),
                ),
            ),
        ],
        Vec::new(),
    );
    let error = bma::to_logical(&model).expect_err("the division by zero is refused");
    assert_eq!(error.entries()[0].code(), "table-evaluation-failed");
    assert!(error.entries()[0].message().contains("y"));
}

// --- the multivalued indicator of the export ------------------------------------------------------

#[test]
fn the_indicator_of_a_comparison_selects_exactly_the_threshold() {
    // The export of a multivalued variable writes `1 - min(max(Q - var * K, 0), 1)` for a
    // comparison of a non-Boolean regulator; the test evaluates the written formula of a model
    // whose function is one comparison, in every state, and compares the selected levels.
    let mut model = LogicalModel::new();
    let x = name("x");
    let y = name("y");
    let mut x_variable = Variable::new(x.clone());
    x_variable.set_max_level(Level::new(3)).unwrap();
    model.add_variable(x_variable).unwrap();
    let mut y_variable = Variable::new(y.clone());
    y_variable.set_max_level(Level::new(1)).unwrap();
    model.add_variable(y_variable).unwrap();
    // `x` keeps its level: the identity function, written as the terms `[x >= k]`, in the
    // descending order the first match wins. (A multi-valued *input* would not do here: the round
    // trip writes the identity function, and the two agree only on the unary states, while the
    // comparison runs over every bit assignment.)
    let identity_terms: Vec<Term> = (1..=3u32)
        .rev()
        .map(|k| {
            Term::new(
                Level::new(k),
                Condition::comparison(x.clone(), ComparisonOperator::GreaterOrEqual, Level::new(k)),
            )
        })
        .collect();
    model
        .set_update_function(
            &x,
            UpdateFunction::Specified {
                terms: identity_terms,
                default_level: Level::new(0),
            },
        )
        .unwrap();
    model
        .set_update_function(
            &y,
            UpdateFunction::Specified {
                terms: vec![Term::new(
                    Level::new(1),
                    Condition::comparison(
                        x.clone(),
                        ComparisonOperator::GreaterOrEqual,
                        Level::new(2),
                    ),
                )],
                default_level: Level::new(0),
            },
        )
        .unwrap();

    let conversion =
        bma::from_logical(&model, &ConversionOptions::default()).expect("the model is written");
    let json = conversion
        .value()
        .to_json_string()
        .expect("the JSON writes");
    let read_back = BmaModel::from_json_string(&json).expect("the JSON reads");

    // The written formula, evaluated through the network's own entry point in every state of
    // `x`: the level of `y` is 1 exactly from the threshold 2 on, whatever the range
    // normalization of the formula does.
    for level in 0..=3u32 {
        let mut valuation = BTreeMap::new();
        valuation.insert(0u32, level);
        let output = read_back
            .network()
            .evaluate(1, &valuation)
            .expect("the evaluation");
        assert_eq!(
            output,
            u32::from(level >= 2),
            "the written formula selects the wrong level at {level}"
        );
    }

    // The function tables of the written model and of the common model agree in every state.
    let reread = bma::to_logical(&read_back).expect("the written model reads");
    let difference =
        functions_equal_unary(&model, reread.value()).expect("the models are comparable");
    assert!(
        difference.is_none(),
        "the indicator differs: {difference:?}"
    );
}

// --- the model-level report entries ---------------------------------------------------------------

#[test]
fn the_layout_metadata_and_name_of_a_read_model_are_reported() {
    let mut model = model(vec![boolean(0, "a", "0")], Vec::new());
    model.network_mut().set_name("the name");
    model
        .metadata_mut()
        .insert("biocheck_version".to_string(), "1.0".to_string());
    let conversion = bma::to_logical(&model).expect("the model is read");
    let codes: Vec<&str> = conversion
        .report()
        .entries()
        .iter()
        .map(biodivine_lib_io_logical::ReportEntry::code)
        .collect();
    assert!(codes.contains(&"model-name-dropped"));
    assert!(codes.contains(&"model-metadata-dropped"));
}

#[test]
fn the_ids_map_of_a_written_model_covers_every_variable() {
    // A sanity check of the export's id mapping: the written network holds one variable per
    // variable of the model, with the ids in the order of the model.
    let model = boolean_model();
    let conversion = bma::from_logical(&model, &ConversionOptions::default()).unwrap();
    let written = conversion.value().network();
    assert_eq!(written.variables().len(), model.variables().len());
    let ids: HashMap<u32, ()> = written
        .variables()
        .iter()
        .map(|variable| (variable.id(), ()))
        .collect();
    assert_eq!(ids.len(), written.variables().len());
    for (index, variable) in written.variables().iter().enumerate() {
        assert_eq!(variable.id(), u32::try_from(index).unwrap());
        assert_eq!(
            variable.name(),
            model.variables()[index].identifier().to_string()
        );
    }
}

/// A function of many terms writes a formula of many terms, not of an exponential: the disjoint
/// conditions are conjoined with one running disjunction of the original conditions, because
/// negating the disjointed conditions instead embeds every earlier condition inside every later
/// one and doubles the size per term — a function of 24 terms would otherwise write a formula of
/// hundreds of megabytes (the ginsim models of the corpus, whose merged functions hold up to a
/// few dozen terms, hit this).
#[test]
fn a_function_of_many_terms_writes_a_formula_of_many_terms() {
    let mut model = LogicalModel::new();
    let target = name("t");
    model.add_variable(Variable::new(target.clone())).unwrap();
    // The terms cycle through four regulators: the construction that blows up is syntactic (the
    // disjoint conditions double per term), and four regulators keep the function table the
    // reading enumerates small.
    let mut terms = Vec::new();
    for index in 0..4 {
        model
            .add_variable(Variable::new(name(&format!("v{index}"))))
            .unwrap();
    }
    for index in 0..24 {
        let regulator = name(&format!("v{}", index % 4));
        terms.push(Term::new(
            Level::new(1),
            Condition::comparison(regulator, ComparisonOperator::GreaterOrEqual, Level::new(1)),
        ));
    }
    model
        .set_update_function(
            &target,
            UpdateFunction::Specified {
                terms,
                default_level: Level::new(0),
            },
        )
        .unwrap();

    let conversion =
        bma::from_logical(&model, &ConversionOptions::default()).expect("the model writes");
    let json = conversion
        .value()
        .to_json_string()
        .expect("the model writes as JSON");
    // The written model is small: 24 indicators over 24 regulators, with one shared negation of
    // a 24-way disjunction in each. An exponential construction would write hundreds of
    // megabytes here.
    assert!(
        json.len() < 200_000,
        "the written JSON holds {} bytes — the formula grew with the number of terms, not \
         exponentially",
        json.len()
    );

    let read_back = BmaModel::from_json_string(&json).expect("the JSON reads");
    let reread = bma::to_logical(&read_back).expect("the written model reads");
    let difference = functions_equal(&model, reread.value()).expect("the models are comparable");
    assert!(
        difference.is_none(),
        "the round trip differs at `{}`",
        difference.unwrap_or_default()
    );
}
