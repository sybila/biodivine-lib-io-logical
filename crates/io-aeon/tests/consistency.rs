//! The cross-line checks of the format and the error recovery of the reader: duplicates, the
//! variable/function clash, the arity consistency, the legacy constants as warnings, and all
//! diagnostics of one file together with their positions.

use biodivine_lib_io_aeon::AeonModel;

fn parse_error_codes(source: &str) -> Vec<String> {
    AeonModel::parse(source)
        .expect_err("must not parse")
        .diagnostics()
        .iter()
        .map(|d| d.code().to_owned())
        .collect()
}

#[test]
fn duplicate_regulations_are_refused() {
    let codes = parse_error_codes("a -> b\na -| b\n");
    assert_eq!(codes, vec!["duplicate-regulation".to_owned()]);
    // The first one is kept out of the model; the error names the pair.
    let error = AeonModel::parse("a -> b\na -| b\n").unwrap_err();
    assert!(error.first().message().contains('b'));
    assert!(error.first().message().contains('a'));
}

#[test]
fn duplicate_functions_are_refused() {
    let codes = parse_error_codes("$a: b\n$a: c\n");
    assert_eq!(codes, vec!["duplicate-function".to_owned()]);
}

#[test]
fn a_variable_cannot_be_called_as_a_function() {
    // `a` is a variable (it is regulated), so `a()` clashes.
    let codes = parse_error_codes("a -> b\n$b: a & a()\n");
    assert_eq!(codes, vec!["variable-function-clash".to_owned()]);

    // A name that is not a variable may be called; that is a function, not a clash.
    AeonModel::parse("a -> b\n$b: a & f()\n").expect("`f` is a function name, no clash");
}

#[test]
fn every_use_of_a_function_name_takes_the_same_number_of_arguments() {
    // `p` bare (0 arguments) and `p(a)` (1 argument) clash.
    let codes = parse_error_codes("a -> b\n$b: p & p(a)\n");
    assert_eq!(codes, vec!["inconsistent-function-arity".to_owned()]);

    // Two different arities clash.
    assert!(
        parse_error_codes("$b: p(a) & p(a, b)\n")
            .contains(&"inconsistent-function-arity".to_owned())
    );

    // Consistent uses are fine, whatever the arity.
    AeonModel::parse("$b: p(a, b) & q(c, d)\n").expect("consistent");
    AeonModel::parse("$b: p & q\n").expect("two 0-ary functions");
}

#[test]
fn the_legacy_constants_warn_and_survive() {
    let parsed = AeonModel::parse("$a: True | !False\n").expect("valid");
    assert_eq!(parsed.warnings().len(), 2);
    assert!(
        parsed
            .warnings()
            .iter()
            .all(|w| w.code() == "constant-outside-grammar")
    );
    let model = parsed.into_value();
    // The spelling is kept, so the model round-trips with the legacy constants.
    assert_eq!(model.to_string(), "$a: True | !False\n");
    let again = AeonModel::parse(&model.to_string()).expect("still valid");
    assert_eq!(again.warnings().len(), 2);
    assert_eq!(again.into_value(), model);
}

#[test]
fn one_file_yields_all_its_diagnostics_with_positions() {
    // Section 3.6: a parser recovers at the next line and returns all diagnostics together.
    let source = "\
a -> b
this is not a regulation
$c: a & & b
d -> 
$e: (a
";
    let error = AeonModel::parse(source).unwrap_err();
    let codes: Vec<_> = error
        .diagnostics()
        .iter()
        .map(|d| d.code().to_owned())
        .collect();
    // Line 2 is two names where one and the arrow belong, line 3 a bad expression, line 4 a
    // missing target, line 5 an unclosed parenthesis.
    assert_eq!(
        codes,
        vec![
            "invalid-regulation".to_owned(),
            "unexpected-end-of-input".to_owned(),
            "invalid-regulation".to_owned(),
            "expected-closing-parenthesis".to_owned(),
        ]
    );

    // Every diagnostic has a position on its own line.
    for diagnostic in error.diagnostics() {
        assert!(diagnostic.position().line() >= 1);
        assert!(diagnostic.position().column() >= 1);
    }
    // The positions are the lines of the problems, in order.
    let lines: Vec<usize> = error
        .diagnostics()
        .iter()
        .map(|d| d.position().line())
        .collect();
    assert_eq!(lines, vec![2, 3, 4, 5], "lines: {lines:?}");
}

#[test]
fn unknown_content_is_never_skipped_silently() {
    // A line that is none of the four kinds is an error, not a comment.
    assert!(parse_error_codes("just some text\n").contains(&"invalid-regulation".to_owned()));
    // `=>` belongs to the expression grammar, not to the line grammar; a bare `=>` line fails.
    assert!(parse_error_codes("=> b\n").contains(&"invalid-name".to_owned()));
    // A `#` without a following space is still a comment, and a `#!` line is an annotation;
    // neither is ever skipped silently as unknown content.
    let model = AeonModel::parse("#\n#!\n").expect("valid").into_value();
    assert_eq!(model.comments().count(), 1);
    assert_eq!(model.annotations().count(), 1);
}
