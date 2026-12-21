//! The round-trip guarantee: for every model `m`, `parse(m.to_string()) == m`.
//!
//! Only whitespace, redundant parentheses and the spelling of equivalent operators may be lost;
//! names with `+` and `-`, ranks, initial values (including chains and `Random`), comments and
//! the order of the file all survive.

use biodivine_lib_io_booleannet::BooleannetModel;

/// Parses, prints, parses again, and checks that the two models are equal and that printing is
/// stable (printing an already-printed model gives the same text).
fn assert_round_trip(input: &str) {
    let model = BooleannetModel::parse(input)
        .unwrap_or_else(|error| panic!("the model does not parse: {error}"))
        .into_value();
    let printed = model.to_string();
    let again = BooleannetModel::parse(&printed)
        .unwrap_or_else(|error| panic!("the printing of `{printed}` does not parse: {error}"))
        .into_value();
    assert_eq!(
        again, model,
        "the round trip changed the model of `{input}`"
    );
    assert_eq!(
        again.to_string(),
        printed,
        "printing is not stable for `{input}`"
    );
}

#[test]
fn round_trip_of_hand_written_models() {
    for input in [
        // rules, spacing, markers
        "A* = B\nB* = A and B\n",
        "A*= B\nB *=A and B\nC *  =  not C\n",
        // ranks
        "5: A* = B\n10: B* = A\n1: C* = A or B\n",
        // initial values: single, chained, Random
        "A = True\nB = B = False\nC = Random\n",
        "A = B = C = True\nD* = not A\n",
        // comments: whole-line, trailing, empty
        "# a model\nA* = B  # why not\n#\nB* = not A\n",
        // names with +, -, _, digits, and reserved-word prefixes
        "Ca2+c* = H+ATPase and not IL-2\nIL-2* = Ca2+c or _x\nandy* = nor and notx\n_x* = +y and -z\n",
        // expressions: precedence, parentheses, not chains
        "A* = not not B\nB* = (A or C) and not A\nC* = A or B and C\nD* = not (A and B)\n",
        // a bare number keeps its text (with the warning the parser gives)
        "A* = 1\nB* = 12.5\n",
        // the identity of an input
        "u* = u\nv* = u and v\n",
        // CRLF line ends
        "A* = B\r\nB* = A\r\n",
        // a leading byte-order mark is removed, and the rest parses
        "\u{feff}A* = B\nB* = A\n",
    ] {
        assert_round_trip(input);
    }
}

#[test]
fn precedence_survives_the_round_trip() {
    // `not` binds tightest, then `and`, then `or`: the printed form keeps the grouping with the
    // smallest number of parentheses, and parses back to the same tree.
    let model = BooleannetModel::parse("A* = not B and C or D\n")
        .expect("valid")
        .into_value();
    // ((not B) and C) or D
    assert_eq!(model.to_string(), "A* = not B and C or D\n");
    let model = BooleannetModel::parse("A* = not (B and C) or D\n")
        .expect("valid")
        .into_value();
    assert_eq!(model.to_string(), "A* = not (B and C) or D\n");
    let model = BooleannetModel::parse("A* = not B and (C or D)\n")
        .expect("valid")
        .into_value();
    assert_eq!(model.to_string(), "A* = not B and (C or D)\n");
    for input in [
        "A* = not B and C or D\n",
        "A* = not (B and C) or D\n",
        "A* = not B and (C or D)\n",
        "A* = ((A))\n",
        "A* = (A or B) and (C or D)\n",
    ] {
        assert_round_trip(input);
    }
}

#[test]
fn a_deep_expression_round_trips() {
    // A right-deep chain, the shape a right-associative source format prints: one parenthesis
    // per term. Ten thousand terms parse, print back in the same minimal shape, and round-trip.
    let terms = 10_000;
    // `x0 or (x1 or (x2 or (... (xn-2 or xn-1))))`: the innermost pair is flat, every level
    // above it is parenthesised.
    let mut expression = String::new();
    for index in 0..terms - 2 {
        expression.push_str(&format!("x{index} or ("));
    }
    expression.push_str(&format!("x{} or x{}", terms - 2, terms - 1));
    for _ in 0..terms - 2 {
        expression.push(')');
    }
    let input = format!("A* = {expression}\n");
    let model = BooleannetModel::parse(&input)
        .expect("a deep expression parses")
        .into_value();
    assert_same_text(&model.to_string(), &input);
    let again = BooleannetModel::parse(&model.to_string())
        .expect("the printing parses")
        .into_value();
    assert_eq!(again, model);
}

/// Compares two texts and reports the first difference, without dumping megabytes.
fn assert_same_text(left: &str, right: &str) {
    if left == right {
        return;
    }
    let offset = left
        .bytes()
        .zip(right.bytes())
        .position(|(a, b)| a != b)
        .unwrap_or_else(|| left.len().min(right.len()));
    let context = 60;
    let lo = offset.saturating_sub(context);
    panic!(
        "the texts differ at byte {offset}:\n  left:  {:?}\n  right: {:?}",
        &left[lo..(offset + context).min(left.len())],
        &right[lo..(offset + context).min(right.len())]
    );
}

#[test]
fn a_wide_expression_round_trips() {
    // A flat chain of a hundred thousand `and`s: the parser is a loop, the tree prints flat.
    let terms = 100_000;
    let chain = (0..terms)
        .map(|index| format!("x{index}"))
        .collect::<Vec<_>>()
        .join(" and ");
    let input = format!("A* = {chain}\n");
    let model = BooleannetModel::parse(&input)
        .expect("a wide expression parses")
        .into_value();
    assert_eq!(model.to_string(), input);
}

#[test]
fn nesting_beyond_the_limit_is_a_diagnostic() {
    // The limit is one million; an expression beyond it is an error, not a stack overflow.
    let depth = 1_000_001;
    let input = format!("A* = {}A{}\n", "(".repeat(depth), ")".repeat(depth));
    let error = BooleannetModel::parse(&input).expect_err("too deep");
    assert_eq!(error.first().code(), "nesting-too-deep");
}

#[test]
fn an_empty_file_is_an_empty_model() {
    let model = BooleannetModel::parse("").expect("valid").into_value();
    assert_eq!(model.variables().count(), 0);
    assert_eq!(model.to_string(), "");
    let model = BooleannetModel::parse("# only a comment\n")
        .expect("valid")
        .into_value();
    assert_eq!(model.comments().count(), 1);
    assert_eq!(model.to_string(), "# only a comment\n");
}
