//! The order of variables and regulations is the order of the source, and nothing about the
//! public iteration order depends on a hash map.

use biodivine_lib_io_logical::{
    ComparisonOperator, Condition, Level, LogicalModel, Regulation, Sign, Term, UpdateFunction,
    Variable, VariableName,
};

fn name(text: &str) -> VariableName {
    VariableName::new(text).unwrap()
}

#[test]
fn variables_keep_the_order_they_were_added_in() {
    let mut model = LogicalModel::new();
    for identifier in ["zeta", "alpha", "mid"] {
        model.add_variable(Variable::new(name(identifier))).unwrap();
    }
    let order: Vec<&str> = model
        .variables()
        .iter()
        .map(|v| v.identifier().as_str())
        .collect();
    assert_eq!(order, ["zeta", "alpha", "mid"]);

    // A clone keeps the order, and two models built the same way are equal.
    let cloned = model.clone();
    assert_eq!(cloned, model);
    let order: Vec<&str> = cloned
        .variables()
        .iter()
        .map(|v| v.identifier().as_str())
        .collect();
    assert_eq!(order, ["zeta", "alpha", "mid"]);

    // The same variables in a different order are a different model: the order is part of it.
    let mut reordered = LogicalModel::new();
    for identifier in ["alpha", "mid", "zeta"] {
        reordered
            .add_variable(Variable::new(name(identifier)))
            .unwrap();
    }
    assert_ne!(reordered, model);
}

#[test]
fn regulations_keep_the_order_they_were_added_in() {
    let mut model = LogicalModel::new();
    for identifier in ["a", "b", "c"] {
        model.add_variable(Variable::new(name(identifier))).unwrap();
    }
    model
        .add_regulation(Regulation::new(name("c"), name("a")))
        .unwrap();
    model
        .add_regulation(Regulation::new(name("a"), name("b")).with_sign(Sign::Negative))
        .unwrap();
    model
        .add_regulation(Regulation::new(name("b"), name("c")))
        .unwrap();

    let order: Vec<(String, String)> = model
        .regulations()
        .iter()
        .map(|r| (r.source().to_string(), r.target().to_string()))
        .collect();
    assert_eq!(
        order,
        [
            ("c".to_owned(), "a".to_owned()),
            ("a".to_owned(), "b".to_owned()),
            ("b".to_owned(), "c".to_owned()),
        ]
    );

    // The regulations of one target keep their order too.
    let of_a: Vec<String> = model
        .regulations_of(&name("a"))
        .map(|r| r.source().to_string())
        .collect();
    assert_eq!(of_a, ["c"]);
}

#[test]
fn update_functions_keep_the_order_of_their_terms() {
    let mut model = LogicalModel::new();
    let mut x = Variable::new(name("x"));
    x.set_max_level(Level::new(3)).unwrap();
    model.add_variable(x).unwrap();
    model.add_variable(Variable::new(name("y"))).unwrap();
    model
        .set_update_function(
            &name("x"),
            UpdateFunction::Specified {
                terms: vec![
                    Term::new(
                        Level::new(3),
                        Condition::comparison(
                            name("y"),
                            ComparisonOperator::GreaterOrEqual,
                            Level::new(2),
                        ),
                    ),
                    Term::new(
                        Level::new(2),
                        Condition::comparison(
                            name("y"),
                            ComparisonOperator::GreaterOrEqual,
                            Level::new(1),
                        ),
                    ),
                ],
                default_level: Level::new(0),
            },
        )
        .unwrap();

    let x = model.find_variable(&name("x")).unwrap();
    let levels: Vec<u32> = x
        .update_function()
        .terms()
        .unwrap()
        .iter()
        .map(|t| t.level().value())
        .collect();
    // Not sorted by level: the first matching term wins, whatever its level.
    assert_eq!(levels, [3, 2]);

    // The order survives a clone and a round trip through equality.
    assert_eq!(model.clone(), model);
}
