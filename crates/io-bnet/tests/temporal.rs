//! Temporal syntax of the extended BoolNet format is recognized and rejected with its own
//! diagnostic code `temporal-syntax`.

use biodivine_lib_io_bnet::BnetModel;

fn temporal_codes(input: &str) -> Vec<String> {
    match BnetModel::parse(input) {
        Ok(parsed) => panic!("expected an error for {input:?}, got {parsed:?}"),
        Err(error) => error
            .diagnostics()
            .iter()
            .filter(|d| d.code() == "temporal-syntax")
            .map(|d| d.position().to_string())
            .collect(),
    }
}

#[test]
fn temporal_syntax_is_rejected_with_its_own_code() {
    // Time delays on a variable.
    assert_eq!(
        temporal_codes("targets, factors\nA[-1], B\n"),
        vec!["2:2".to_owned()]
    );
    // The temporal operators.
    assert_eq!(
        temporal_codes("targets, factors\nA, timeis(1)\n"),
        vec!["2:4".to_owned()]
    );
    assert_eq!(
        temporal_codes("targets, factors\nA, timelt(3) & timegt(1)\n"),
        vec!["2:4".to_owned(), "2:16".to_owned()]
    );
    // Temporal iterators on a function.
    assert!(temporal_codes("targets, factors\nA, all[i=1..2](B, C)\n").len() == 1);
    // The `timeStep` setting and a bare `time` line.
    assert!(!temporal_codes("targets, factors\ntimeStep\n").is_empty());
    assert!(!temporal_codes("targets, factors\ntime\n").is_empty());
}

#[test]
fn temporal_lines_do_not_stop_the_rest_of_the_file() {
    // Recovery at the next line: a temporal line among good ones yields exactly its diagnostic.
    let error = BnetModel::parse("targets, factors\nA, B[-1]\nB, C\nC, A\n").unwrap_err();
    assert_eq!(error.diagnostics().len(), 1);
    assert_eq!(error.diagnostics()[0].code(), "temporal-syntax");
    assert_eq!(error.diagnostics()[0].position().to_string(), "2:5");
}
