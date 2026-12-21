//! A chain of 100,000 operators parses, prints, compares, clones and drops — on an ordinary
//! thread stack, with no `RUST_MIN_STACK` and no spawned big-stack thread. The test runs
//! unconditionally in every `cargo test` invocation, so `make verify` proves the property.
//!
//! The right-associative chain produces a tree 100,000 levels deep: derived `PartialEq`,
//! recursive `Clone`, recursive `Drop` and recursive `Display` would all overflow the stack on
//! such a tree, which is why the expression layer implements all of them iteratively.

mod common;

use std::fmt::Write;
use std::hash::{Hash, Hasher};

use biodivine_lib_io_core::parse_expression;

use common::{aeon_like, tabularqual_like};

const CHAIN: usize = 100_000;

fn flat_chain(join: &str) -> String {
    let mut input = String::with_capacity((join.len() + 2) * CHAIN);
    input.push('a');
    for _ in 1..CHAIN {
        input.push(' ');
        input.push_str(join);
        input.push(' ');
        input.push('a');
    }
    input
}

/// A writer that counts bytes and keeps none, so that formatting a huge tree proves the walk
/// without allocating the output.
struct Counter(usize);

impl Write for Counter {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        self.0 += s.len();
        Ok(())
    }
}

#[test]
fn a_chain_of_100_000_right_associative_operators_survives_the_whole_pipeline() {
    let dialect = aeon_like(); // `&` groups to the right: the tree is 100,000 levels deep
    let input = flat_chain("&");

    // Parse.
    let tree = parse_expression(&dialect, &input)
        .expect("a flat chain nests at depth one and parses")
        .into_value();

    // Print: the minimal printing of the chain is the chain itself.
    let printed = dialect.print_expression(&tree);
    assert_eq!(printed, input);

    // Re-parse and compare: the round trip preserves the tree.
    let reparsed = parse_expression(&dialect, &printed)
        .expect("the printed chain parses")
        .into_value();
    assert_eq!(tree, reparsed);

    // Clone, compare, hash and drop — all without recursion.
    let cloned = tree.clone();
    assert_eq!(cloned, tree);
    assert_eq!(cloned, reparsed);

    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    tree.hash(&mut hasher);
    let tree_hash = hasher.finish();
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    cloned.hash(&mut hasher);
    assert_eq!(tree_hash, hasher.finish(), "equal trees hash equally");

    let _ = tree.span();

    let mut counter = Counter(0);
    write!(counter, "{tree:?}").expect("formatting the deep tree writes");
    assert!(counter.0 > CHAIN, "the debug form covers the whole chain");

    drop(cloned);
    drop(tree);
    drop(reparsed);
}

#[test]
fn a_chain_of_100_000_left_associative_operators_survives_the_whole_pipeline() {
    let dialect = tabularqual_like(); // `&` groups to the left
    let input = flat_chain("&");

    let tree = parse_expression(&dialect, &input)
        .expect("a flat chain parses under a left-associative dialect too")
        .into_value();
    let printed = dialect.print_expression(&tree);
    assert_eq!(printed, input);
    let reparsed = parse_expression(&dialect, &printed)
        .expect("the printed chain parses")
        .into_value();
    assert_eq!(tree, reparsed);
    let cloned = tree.clone();
    assert_eq!(cloned, tree);
    drop(cloned);
    drop(tree);
    drop(reparsed);
}
