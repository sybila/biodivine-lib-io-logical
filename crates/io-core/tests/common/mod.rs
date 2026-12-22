//! Dialect fixtures shared by the integration tests of this crate.
//!
//! The fixtures have the shapes of the real formats:
//!
//! - [`aeon_like`]: `^` binds tighter than `&`, which binds tighter than `|`; `^` groups to the
//!   right; `!` binds tightest; any name can be called with any number of arguments.
//! - [`tabularqual_like`]: `&` binds tighter than `^`, which groups to the left; a comparison
//!   binds tighter than `!` and is non-associative; there are integers and no calls.
//! - [`bnet_like`]: comparisons bind tightest and are non-associative; `!` binds loosest; the only
//!   calls are functions of a fixed arity.
// Every test binary of this directory compiles this module, and each one uses only the part it
// needs; the unused parts of the others are reported as dead code, which is expected here.
#![allow(dead_code)]

use biodivine_lib_io_core::{
    Associativity, CallSpec, CharClass, Dialect, FunctionSpec, IdentifierSpec, NumberSpec, Operator,
};

/// A dialect in the shape of a format where `^` binds tighter than `&`, `^` groups to the
/// right, and any name may be called.
pub fn aeon_like() -> Dialect {
    let unicode = CharClass::ascii_letters()
        .union(CharClass::underscore())
        .union(CharClass::unicode_letters());
    let follow = unicode
        .clone()
        .union(CharClass::ascii_digits())
        .union(CharClass::underscore());
    Dialect::builder()
        .with_identifier_spec(IdentifierSpec::new(unicode, follow))
        .with_numbers(NumberSpec::None)
        .with_calls(CallSpec::any())
        .with_operator(Operator::nary("|", 1))
        .with_operator(Operator::nary("&", 2))
        .with_operator(Operator::binary("^", 3, Associativity::Right))
        .with_operator(Operator::prefix("!", 4))
        .build()
        .expect("the fixture dialect is valid")
}

/// A dialect in the shape of a format where `&` binds tighter than `^`, `^` groups to the
/// left, comparison binds tighter than `!` and is non-associative, and levels are integers.
pub fn tabularqual_like() -> Dialect {
    Dialect::builder()
        .with_numbers(NumberSpec::Integer)
        .with_operator(Operator::binary("^", 1, Associativity::Left))
        .with_operator(Operator::nary("&", 2))
        .with_operator(Operator::binary("<", 3, Associativity::NonAssociative))
        .with_operator(Operator::binary("<=", 3, Associativity::NonAssociative))
        .with_operator(Operator::binary(">", 3, Associativity::NonAssociative))
        .with_operator(Operator::binary(">=", 3, Associativity::NonAssociative))
        .with_operator(Operator::prefix("!", 0))
        .build()
        .expect("the fixture dialect is valid")
}

/// A dialect in the shape of a format whose only calls are functions of fixed arity.
pub fn bnet_like() -> Dialect {
    Dialect::builder()
        .with_numbers(NumberSpec::Integer)
        .with_calls(CallSpec::named([
            FunctionSpec::new("all", 2),
            FunctionSpec::new("any", 2),
            FunctionSpec::new("maj", 3),
        ]))
        .with_operator(Operator::nary("|", 1))
        .with_operator(Operator::nary("&", 2))
        .with_operator(Operator::binary("^", 3, Associativity::Left))
        .with_operator(Operator::binary(">=", 4, Associativity::NonAssociative))
        .with_operator(Operator::prefix("!", 0))
        .build()
        .expect("the fixture dialect is valid")
}

/// A dialect with several prefix operators: looser, tighter, and as tight as the other operators.
/// One of them is also a binary operator, and one is the start of a longer operator.
pub fn many_prefixes() -> Dialect {
    Dialect::builder()
        .with_operator(Operator::nary("|", 1))
        .with_operator(Operator::nary("&", 2))
        .with_operator(Operator::binary("-", 3, Associativity::Left))
        .with_operator(Operator::binary("!=", 4, Associativity::NonAssociative))
        .with_operator(Operator::prefix("^", 0))
        .with_operator(Operator::prefix("!", 2))
        .with_operator(Operator::prefix("-", 5))
        .with_operator(Operator::prefix("!!", 3))
        .build()
        .expect("the fixture dialect is valid")
}

/// xorshift64 with a fixed seed: deterministic, so a failing run is always reproducible.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed | 1) // never zero: xorshift would stay at zero
    }

    pub fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    pub fn below(&mut self, n: usize) -> usize {
        let v = self.next() % u64::try_from(n).expect("n fits in u64");
        usize::try_from(v).expect("v < n, so v fits in usize")
    }
}
