//! Defect D22: deterministic iteration.
//!
//! The older readers collected the variables of a model in a hash map and iterated it, so the
//! order of the rules of a converted model depended on the hash seed. This crate keeps the order
//! of the file everywhere, and the workspace lint `iter_over_hash_type` rejects iterating a hash
//! container; these tests pin the order down from the outside.

use biodivine_lib_io_booleannet::BooleannetModel;

fn name(s: &str) -> biodivine_lib_io_booleannet::VariableName {
    s.parse().expect("a valid name")
}

#[test]
fn test_d22_variables_keep_the_file_order() {
    // Targets in reverse alphabetical order stay in the order of the file.
    let input = "zeta* = alpha\nmu* = beta\nalpha* = zeta\n";
    let model = BooleannetModel::parse(input).expect("valid").into_value();
    let names: Vec<_> = model.variables().map(|v| v.as_str().to_owned()).collect();
    assert_eq!(names, ["zeta", "mu", "alpha"]);
    // The rules keep the file order too.
    let targets: Vec<_> = model
        .rules()
        .map(|r| r.target().as_str().to_owned())
        .collect();
    assert_eq!(targets, ["zeta", "mu", "alpha"]);
}

#[test]
fn test_d22_the_order_of_first_appearance_decides() {
    // A variable that occurs inside a function first, and is targeted later, is a variable at
    // the position of its target; a variable that only occurs inside a function is not a
    // variable at all.
    let input = "A* = B\nB* = A\n";
    let model = BooleannetModel::parse(input).expect("valid").into_value();
    let names: Vec<_> = model.variables().map(|v| v.as_str().to_owned()).collect();
    assert_eq!(names, ["A", "B"]);
}

#[test]
fn test_d22_initial_values_keep_the_file_order() {
    let input = "z = True\na = b = False\nm = Random\n";
    let model = BooleannetModel::parse(input).expect("valid").into_value();
    let names: Vec<_> = model
        .initial_values()
        .map(|(n, _)| n.as_str().to_owned())
        .collect();
    assert_eq!(names, ["z", "a", "b", "m"]);
    // The chained statement contributes both of its variables, in the order written.
    let variables: Vec<_> = model.variables().map(|v| v.as_str().to_owned()).collect();
    assert_eq!(variables, ["z", "a", "b", "m"]);
}

#[test]
fn test_d22_rules_for_one_target_keep_the_file_order() {
    let input = "A* = B\nA* = C\nA* = D\n";
    let model = BooleannetModel::parse(input).expect("valid").into_value();
    // The three rules for `A` come back in the order the file wrote them: `B` at offset 5,
    // `C` at 12 and `D` at 19.
    let starts: Vec<usize> = model
        .rules_for(&name("A"))
        .map(|rule| rule.function().span().start())
        .collect();
    assert_eq!(starts, [5, 12, 19]);
}

#[test]
fn test_d22_printing_is_stable_across_repeats() {
    // One hundred parses of the same input give one hundred equal printings. The hash seed of a
    // process varies, so an order that depended on a hash container would show up here.
    let input = "zeta* = alpha and mu\nmu* = not zeta\nalpha* = zeta or mu\nA = B = True\n";
    let first = BooleannetModel::parse(input)
        .expect("valid")
        .into_value()
        .to_string();
    for _ in 0..100 {
        let again = BooleannetModel::parse(input).expect("valid").into_value();
        assert_eq!(again.to_string(), first);
        assert_eq!(
            again,
            BooleannetModel::parse(input).expect("valid").into_value()
        );
    }
}
