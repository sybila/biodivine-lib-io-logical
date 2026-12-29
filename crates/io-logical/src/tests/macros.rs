use super::{at_least, call, equal, function_name, name};
use crate::ComparisonOperator::{Greater, Less, LessOrEqual};
use crate::{Condition, Level, LevelExpression, condition};

#[test]
fn names_are_created_from_literals() {
    assert_eq!(crate::variable_name!("NF-κB"), name("NF-κB"));
    assert_eq!(crate::function_name!("f"), function_name("f"));
}

#[test]
fn all_comparisons_are_supported() {
    let compare = |operator| Condition::comparison(name("a"), operator, 2);
    assert_eq!(condition!("a" < 2), compare(Less));
    assert_eq!(condition!("a" <= 2), compare(LessOrEqual));
    assert_eq!(condition!("a" == 2), equal("a", 2));
    assert_eq!(condition!("a" != 2), !equal("a", 2));
    assert_eq!(condition!("a" >= 2), at_least("a", 2));
    assert_eq!(condition!("a" > 2), compare(Greater));
    assert_eq!(condition!("a"), at_least("a", 1));
    let level = Level::new(2);
    assert_eq!(condition!("a" >= level), at_least("a", 2));
    assert_eq!(condition!("a" >= level.value() + 1), at_least("a", 3));
}

#[test]
fn operators_have_the_usual_order() {
    let [a, b, c] = ["a", "b", "c"].map(|name| at_least(name, 1));
    let or_of_and = Condition::or([
        a.clone(),
        Condition::and([!b.clone(), c.clone()]),
        at_least("d", 2),
    ]);
    assert_eq!(condition!("a" | !"b" & "c" | "d" >= 2), or_of_and);
    let and_of_or = Condition::and([Condition::or([a.clone(), b]), c]);
    assert_eq!(condition!(("a" | "b") & "c"), and_of_or);
    assert_eq!(condition!(!"a" == 0), !equal("a", 0));
    assert_eq!(condition!(!!("a")), a);
}

#[test]
fn constants_are_evaluated() {
    assert_eq!(condition!(true), Condition::True);
    assert_eq!(condition!("a" & !true), Condition::False);
    assert_eq!(condition!(false | "a"), at_least("a", 1));
}

#[test]
fn identifiers_are_rust_variables() {
    let variable = name("x");
    let reference = &variable;
    let part = at_least("a", 2);
    let both = Condition::and([at_least("x", 1), !at_least("x", 3)]);
    assert_eq!(condition!(variable & !(reference >= 3)), both);
    assert_eq!(condition!(!part), !at_least("a", 2));

    let value = LevelExpression::call(function_name("f"), [part.clone().into()]);
    assert_eq!(condition!(value), call("f", &[part]));
}
