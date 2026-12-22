//! Printing and parsing are inverse, checked on randomly generated expressions and on randomly
//! generated text. The generator is a fixed-seed xorshift (the same pattern as the position
//! property test), so every run is deterministic and a failure is always reproducible; no
//! external property-testing crate is needed.
//!
//! Two properties are checked for every generated expression `e` of a fixture dialect:
//!
//! 1. `parse(print(e))` is structurally equal to `e` (spans may differ; the equality of the
//!    expression layer ignores them);
//! 2. printing is stable: `print(parse(print(e)))` is the same text as `print(e)`.
//!
//! For randomly generated *text* `s` that parses, the same two properties hold for the parsed
//! tree: re-printing and re-parsing give the same tree and the same text. Invalid text must
//! produce a `ParseError`, never a panic.

mod common;

use biodivine_lib_io_core::{
    Dialect, Expression, NumberSpec, Operator, OperatorKind, Span, parse_expression, tokenize,
};

use common::{Rng, aeon_like, bnet_like, many_prefixes, tabularqual_like};

/// The number of generated expressions checked per fixture dialect.
const EXPRESSIONS: usize = 2_000;

/// The number of random texts checked per fixture dialect.
const TEXTS: usize = 5_000;

/// Generates a random expression of depth at most `depth` for `dialect`.
fn random_expression(rng: &mut Rng, dialect: &Dialect, depth: usize) -> Expression {
    let leaf = |rng: &mut Rng| -> Expression {
        if dialect.numbers() != NumberSpec::None && rng.below(4) == 0 {
            let digit = b'0' + u8::try_from(rng.below(3)).expect("below 3 fits in u8");
            Expression::literal(char::from(digit).to_string(), Span::new(0, 0))
        } else {
            let name = "abcd".chars().nth(rng.below(4)).expect("below 4");
            Expression::identifier(name.to_string(), Span::new(0, 0))
        }
    };

    if depth == 0 {
        return leaf(rng);
    }

    let infix: Vec<&Operator> = dialect
        .operators()
        .iter()
        .filter(|op| op.kind() != OperatorKind::Prefix)
        .collect();
    let prefix: Vec<&Operator> = dialect
        .operators()
        .iter()
        .filter(|op| op.kind() == OperatorKind::Prefix)
        .collect();
    let calls = dialect.calls();

    match rng.below(10) {
        0..=3 => leaf(rng),
        4..=7 if !infix.is_empty() => {
            let op = infix[rng.below(infix.len())];
            if op.kind() == OperatorKind::Nary {
                let count = 2 + rng.below(3);
                let operands: Vec<_> = (0..count)
                    .map(|_| random_expression(rng, dialect, depth - 1))
                    .collect();
                return Expression::nary(op.symbol(), operands).expect("there are operands");
            }
            Expression::infix(
                random_expression(rng, dialect, depth - 1),
                op.symbol(),
                random_expression(rng, dialect, depth - 1),
            )
        }
        8 if !prefix.is_empty() => {
            let op = prefix[rng.below(prefix.len())];
            Expression::prefix(op.symbol(), random_expression(rng, dialect, depth - 1))
        }
        _ if calls.is_enabled() => {
            let (name, arity): (String, usize) = if calls.allows_undeclared() {
                let name = "fgh".chars().nth(rng.below(3)).expect("below 3");
                (name.to_string(), rng.below(4))
            } else {
                let functions = calls.functions();
                let function = &functions[rng.below(functions.len())];
                (function.name().to_owned(), function.arity())
            };
            let arguments = (0..arity)
                .map(|_| random_expression(rng, dialect, depth - 1))
                .collect();
            Expression::call(name, arguments, Span::new(0, 0))
        }
        _ => leaf(rng),
    }
}

fn check_expressions(dialect: &Dialect, seed: u64) {
    let mut rng = Rng::new(seed);
    for i in 0..EXPRESSIONS {
        let expression = random_expression(&mut rng, dialect, 5);
        let printed = dialect.print_expression(&expression);
        let reparsed = parse_expression(dialect, &printed)
            .unwrap_or_else(|error| panic!("iteration {i}: `{printed}` does not parse: {error}"))
            .into_value();
        assert_eq!(
            reparsed, expression,
            "iteration {i}: the round trip changed the tree (`{printed}`)"
        );
        let reprint = dialect.print_expression(&reparsed);
        assert_eq!(
            reprint, printed,
            "iteration {i}: printing is not stable (`{printed}` vs `{reprint}`)"
        );
    }
}

fn check_texts(dialect: &Dialect, seed: u64) {
    let alphabet = [
        'a', 'b', 'c', 'd', '0', '1', '2', '&', '|', '^', '!', '(', ')', ',', '<', '=', '>', ' ',
        '\t', '\n',
    ];
    let mut rng = Rng::new(seed);
    for i in 0..TEXTS {
        let length = rng.below(40);
        let mut text = String::with_capacity(length);
        for _ in 0..length {
            text.push(alphabet[rng.below(alphabet.len())]);
        }
        let parsed = match parse_expression(dialect, &text) {
            Ok(parsed) => parsed.into_value(),
            // Invalid text must fail with a diagnostic, never panic; reaching here is the test.
            Err(_) => continue,
        };
        let printed = dialect.print_expression(&parsed);
        let reparsed = parse_expression(dialect, &printed)
            .unwrap_or_else(|error| {
                panic!(
                    "iteration {i}: `{text}` parsed, but its printing `{printed}` does not: {error}"
                )
            })
            .into_value();
        assert_eq!(
            reparsed, parsed,
            "iteration {i}: `{text}` round trip changed the tree",
        );
        let reprint = dialect.print_expression(&reparsed);
        assert_eq!(
            reprint, printed,
            "iteration {i}: printing is not stable for `{text}`"
        );
    }
}

#[test]
fn printing_and_parsing_are_inverse_for_generated_expressions() {
    check_expressions(&aeon_like(), 0x0a30_1e00_0000_0001);
    check_expressions(&tabularqual_like(), 0x0a30_1e00_0000_0002);
    check_expressions(&bnet_like(), 0x0a30_1e00_0000_0003);
    check_expressions(&many_prefixes(), 0x0a30_1e00_0000_0004);
}

#[test]
fn printing_and_parsing_are_inverse_for_random_text() {
    check_texts(&aeon_like(), 0x0a30_1e00_0000_0101);
    check_texts(&tabularqual_like(), 0x0a30_1e00_0000_0102);
    check_texts(&bnet_like(), 0x0a30_1e00_0000_0103);
    check_texts(&many_prefixes(), 0x0a30_1e00_0000_0104);
}

#[test]
fn the_tokenizer_agrees_with_the_parser_on_random_text() {
    // If the tokenizer accepts a text, the parser must not report a lexical problem about it:
    // the two must not disagree about what the text is.
    let dialect = tabularqual_like();
    let alphabet = [
        'a', 'b', 'c', 'd', '0', '1', '2', '&', '|', '^', '!', '(', ')', ',', '<', '=', '>', ' ',
        '\t', '\n',
    ];
    let mut rng = Rng::new(0x0a30_1e00_0000_0201);
    for _ in 0..TEXTS {
        let length = rng.below(40);
        let mut text = String::with_capacity(length);
        for _ in 0..length {
            text.push(alphabet[rng.below(alphabet.len())]);
        }
        if tokenize(&dialect, &text).is_ok()
            && let Err(error) = parse_expression(&dialect, &text)
        {
            assert!(
                !error
                    .diagnostics()
                    .iter()
                    .any(|d| d.code() == "unexpected-character"),
                "`{text}` tokenized but the parser reported a lexical problem: {error}",
            );
        }
    }
}

/// A word-like prefix operator (`not`, as the BooleanNet format writes it) must be printed
/// separated from a name operand, or `not a` prints as `nota`, which is one name.
#[test]
fn word_like_prefix_operators_stay_separated() {
    let dialect = Dialect::builder()
        .with_operator(Operator::nary("or", 1))
        .with_operator(Operator::nary("and", 2))
        .with_operator(Operator::prefix("not", 3))
        .with_numbers(NumberSpec::None)
        .with_calls(biodivine_lib_io_core::CallSpec::none())
        .build()
        .expect("valid");
    for text in [
        "not a",
        "not not a",
        "not a and b",
        "not (a or b)",
        "not a or b",
        "notch or not nota and orb",
    ] {
        let tree = parse_expression(&dialect, text)
            .unwrap_or_else(|e| panic!("{text:?}: {e}"))
            .into_value();
        let printed = dialect.print_expression(&tree);
        let again = parse_expression(&dialect, &printed)
            .unwrap_or_else(|e| panic!("{text:?} printed as {printed:?}: {e}"))
            .into_value();
        assert_eq!(again, tree);
        assert_eq!(dialect.print_expression(&again), printed);
    }
}

/// A prefix operator is separated from its operand when the two would be read as a longer operator.
#[test]
fn a_prefix_operator_does_not_merge_into_a_longer_one() {
    let dialect = Dialect::builder()
        .with_operator(Operator::binary(
            "--",
            1,
            biodivine_lib_io_core::Associativity::Left,
        ))
        .with_operator(Operator::prefix("-", 2))
        .build()
        .expect("valid");
    let tree = parse_expression(&dialect, "- - a -- -b").expect("valid");
    let printed = dialect.print_expression(tree.value());
    assert_eq!(printed, "- -a -- -b");
    let again = parse_expression(&dialect, &printed).expect("valid");
    assert_eq!(again.value(), tree.value());
}

/// The time to report many problems on one long line grows with the number of problems, not with
/// its square. (With the square, this test would take minutes.)
#[test]
fn many_problems_on_one_line_are_reported_quickly() {
    let dialect = aeon_like();
    for text in ["$".repeat(300_000), "(".repeat(300_000) + "a"] {
        let error = parse_expression(&dialect, &text).expect_err("invalid");
        assert_eq!(error.diagnostics().len(), 300_000);
    }
}
