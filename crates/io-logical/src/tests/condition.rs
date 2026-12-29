use crate::{Condition, condition};

#[test]
fn derived_operators_have_the_right_values() {
    let constant = |value| {
        if value {
            Condition::True
        } else {
            Condition::False
        }
    };
    for (a, b) in [(false, false), (false, true), (true, false), (true, true)] {
        let apply =
            |operator: fn(Condition, Condition) -> Condition| operator(constant(a), constant(b));
        assert_eq!(apply(Condition::implies), constant(!a || b));
        assert_eq!(apply(Condition::iff), constant(a == b));
        assert_eq!(apply(Condition::xor), constant(a != b));
    }
}

#[test]
fn derived_operators_are_simple_when_one_side_is_constant() {
    let a = || condition!("a");
    assert_eq!(Condition::implies(Condition::True, a()), a());
    assert_eq!(Condition::implies(a(), Condition::False), !a());
    assert_eq!(Condition::iff(a(), Condition::True), a());
    assert_eq!(Condition::iff(Condition::False, a()), !a());
    assert_eq!(Condition::xor(a(), Condition::False), a());
    assert_eq!(Condition::xor(Condition::True, a()), !a());
}
