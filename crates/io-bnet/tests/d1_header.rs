//! Defect D1: the header `targets , factors` (any spacing, any case; `functions` also
//! accepted) is recognized as a header, never as a variable `targets` regulated by `factors`.

use biodivine_lib_io_bnet::BnetModel;

fn parse(input: &str) -> BnetModel {
    BnetModel::parse(input).expect("valid input").into_value()
}

#[test]
fn test_d1_header_is_recognized_with_any_spacing_and_case() {
    let headers = [
        "targets,factors",
        "targets , factors",
        "targets  ,  factors",
        "TARGETS,FACTORS",
        "Targets , Factors",
        "tArGeTs , fAcToRs",
        // The prose of the same documentation page also records this spelling:
        "targets, functions",
        "TARGETS , FUNCTIONS",
        // And a probabilistic file may declare the third column:
        "targets, factors, probabilities",
        "Targets , Functions , Probabilities",
    ];
    for header in headers {
        let model = parse(&format!("{header}\nA, B\n"));
        let names: Vec<_> = model.variables().map(|v| v.as_str()).collect();
        assert_eq!(names, ["A"], "header {header:?} must not become a variable");
        assert_eq!(model.rules().count(), 1, "header {header:?}");
        // The old readers turned `targets , factors` into the rule `targets := factors`; the
        // model must not contain a rule with the target `targets` …
        assert!(
            model
                .rules_for(&"targets".parse().unwrap())
                .next()
                .is_none(),
            "header {header:?} became a rule"
        );
        // … and the printed file starts with a header again.
        let text = model.to_string();
        let first_line = text.lines().next().expect("a header line");
        assert!(
            first_line.eq_ignore_ascii_case("targets, factors")
                || first_line.eq_ignore_ascii_case("targets, functions")
                || first_line.eq_ignore_ascii_case("targets, factors, probabilities")
                || first_line.eq_ignore_ascii_case("targets, functions, probabilities"),
            "header {header:?} printed as {first_line:?}"
        );
        let again = parse(&text);
        assert_eq!(again, model, "round trip of header {header:?}");
    }
}

#[test]
fn test_d1_a_misspelled_header_is_an_error_not_a_rule() {
    let error = BnetModel::parse("targets, foo\nA, B\n").unwrap_err();
    assert_eq!(error.diagnostics().len(), 1);
    assert_eq!(error.diagnostics()[0].code(), "invalid-header");
    assert_eq!(error.diagnostics()[0].position().to_string(), "1:1");
}

#[test]
fn test_d1_a_file_without_a_header_is_an_error() {
    let error = BnetModel::parse("A, B\n").unwrap_err();
    assert!(
        error
            .diagnostics()
            .iter()
            .any(|d| d.code() == "missing-header"),
        "got {:?}",
        error.diagnostics()
    );
    // The empty file has no header either.
    let error = BnetModel::parse("").unwrap_err();
    assert_eq!(error.diagnostics()[0].code(), "missing-header");
}
