//! Round trips and warnings: printing and re-parsing give the same model, and the syntax that
//! older readers accepted but the grammar does not know (`=>`) is accepted with a warning.

use biodivine_lib_io_bnet::BnetModel;

fn parse(input: &str) -> BnetModel {
    BnetModel::parse(input).expect("valid input").into_value()
}

#[test]
fn roundtrip_of_the_documentation_example() {
    let text = include_str!("../test-inputs/example-network.bnet");
    let model = parse(text);
    assert_eq!(parse(&model.to_string()), model);
    // The example is already canonical, so the printing is the input itself.
    assert_eq!(model.to_string(), text);
}

#[test]
fn comments_survive_a_round_trip() {
    let text = include_str!("../test-inputs/comments.bnet");
    let model = parse(text);
    let comments: Vec<_> = model.comments().collect();
    assert_eq!(
        comments,
        [
            " the first comment",
            " a comment between rules",
            " a trailing comment",
        ]
    );
    let again = parse(&model.to_string());
    assert_eq!(again, model);
    assert_eq!(again.comments().collect::<Vec<_>>(), comments);
}

#[test]
fn a_comment_before_the_header_is_kept() {
    // The grammar puts comments after the header; older readers skipped comments anywhere. The
    // model keeps it instead of dropping it silently.
    let model = parse("# a leading comment\ntargets, factors\nA, B\n");
    assert_eq!(model.comments().collect::<Vec<_>>(), [" a leading comment"]);
    assert_eq!(parse(&model.to_string()), model);
}

#[test]
fn whitespace_and_redundant_parentheses_may_be_lost() {
    let model = parse("targets,factors\nA,((B|C))& !D\nB,A\n");
    assert_eq!(
        model.to_string(),
        "targets, factors\nA, (B | C) & !D\nB, A\n"
    );
    assert_eq!(parse(&model.to_string()), model);
}

#[test]
fn implies_is_accepted_with_a_warning_and_written_back() {
    let parsed = BnetModel::parse("targets, factors\nA, B => C\n").expect("accepted");
    assert_eq!(parsed.warnings().len(), 1);
    assert_eq!(parsed.warnings()[0].code(), "operator-outside-grammar");
    assert_eq!(parsed.warnings()[0].position().to_string(), "2:6");
    let model = parsed.into_value();
    // The operator is part of the model and is written back as read.
    assert_eq!(model.to_string(), "targets, factors\nA, B => C\n");
    let again = BnetModel::parse(&model.to_string()).expect("accepted again");
    assert_eq!(again.warnings().len(), 1);
    assert_eq!(again.into_value(), model);
}

#[test]
fn from_str_parses_without_the_warnings() {
    use std::str::FromStr;
    let model = BnetModel::from_str("targets, factors\nA, B\n").expect("valid");
    assert_eq!(model.rules().count(), 1);
    assert!(BnetModel::from_str("targets, foo\n").is_err());
}

#[test]
fn a_deep_chain_does_not_overflow_the_stack() {
    // The same requirement as for the shared expression layer: a chain of 100,000 operators is
    // parsed, printed, compared and dropped without relying on the call stack.
    let chain = "a & ".repeat(100_000);
    let chain = format!("targets, factors\nx, {chain}a\n");
    let model = parse(&chain);
    let text = model.to_string();
    let again = parse(&text);
    assert_eq!(again, model);
    assert_eq!(again.to_string(), text);
}

#[test]
fn deeply_nested_parentheses_parse_and_round_trip() {
    // Real .bnet models nest tens of thousands of parentheses deep: six models of the
    // reference corpus of 285 reach 8,500 to 53,000. The parser is iterative, so the depth
    // costs memory proportional to the file, never the stack.
    let depth = 60_000;
    let expr = "(".repeat(depth) + "a" + &")".repeat(depth);
    let model = parse(&format!("targets, factors\nx, {expr}\n"));
    // Redundant parentheses are lost, and the constant work stays constant.
    assert_eq!(model.to_string(), "targets, factors\nx, a\n");
    assert_eq!(parse(&model.to_string()), model);
}
