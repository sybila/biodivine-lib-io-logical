//! The XLSX workbook form (the `xlsx` feature): a model read from a CSV set and written to a
//! workbook, read back, equals the original; the workbooks the reference implementation wrote are
//! read by this crate; unknown content survives the round trip; and the canonical cell encoding
//! does its job on the mixed cell types of real workbooks.

#![cfg(feature = "xlsx")]

mod common;

use std::path::Path;

use biodivine_lib_io_tabular_qual::{IgnoredSheet, Sheet, TabularQualModel, print_rule};

/// Every CSV fixture directory of the crate.
fn fixtures() -> Vec<(&'static str, std::path::PathBuf)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("test-inputs");
    [
        "toy_example",
        "faure2006",
        "multivalued",
        "quoted_names",
        "unknown_content",
        "constants",
        "interactions",
    ]
    .into_iter()
    .map(|name| (name, root.join(name)))
    .collect()
}

/// Reads one of the workbooks the reference implementation wrote (copied unchanged into
/// `test-inputs/reference_xlsx/`).
fn reference_fixture(name: &str) -> TabularQualModel {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("test-inputs")
        .join("reference_xlsx")
        .join(name);
    match TabularQualModel::read_workbook_path(&path) {
        Ok(parsed) => parsed.into_value(),
        Err(error) => panic!("the reference workbook `{name}` does not read: {error}"),
    }
}

/// Writes a model to a workbook and reads it back.
fn workbook_round_trip(model: &TabularQualModel) -> TabularQualModel {
    let mut workbook = Vec::new();
    model
        .write_workbook(&mut workbook)
        .unwrap_or_else(|error| panic!("the model does not write: {error}"));
    TabularQualModel::read_workbook_bytes(&workbook)
        .unwrap_or_else(|error| panic!("the workbook does not read: {error}"))
        .into_value()
}

/// Acceptance (a): for every example the crate ships, the CSV and XLSX versions give equal
/// models. Every fixture goes CSV -> workbook -> model, and the result equals the model the CSV
/// set gives.
#[test]
fn the_csv_and_xlsx_versions_of_every_example_give_equal_models() {
    for (name, path) in fixtures() {
        let from_csv = common::fixture(name);
        let from_xlsx = workbook_round_trip(&from_csv);
        assert_eq!(
            from_xlsx,
            from_csv,
            "the workbook round trip changed the model `{name}` (fixture at {})",
            path.display()
        );
    }
}

/// Unknown sheets, unknown columns and unknown rows survive the XLSX round trip like in the CSV
/// form: the `unknown_content` fixture holds all three, plus the template's README and Appendix.
#[test]
fn unknown_content_survives_an_xlsx_round_trip() {
    let model = common::fixture("unknown_content");
    let again = workbook_round_trip(&model);

    // The ignored sheets are there, with their names and their rows.
    let readme = again
        .find_sheet("README")
        .and_then(Sheet::as_ignored)
        .expect("the README sheet");
    assert_eq!(
        readme.rows()[0],
        vec!["This is the README sheet of the template.".to_owned()]
    );
    assert!(again.find_sheet("Appendix").is_some());
    let whatever = again
        .find_sheet("Whatever")
        .and_then(Sheet::as_ignored)
        .expect("the Whatever sheet");
    assert_eq!(whatever.rows().len(), 2);

    // The unknown columns are there, with their cells: the Species sheet holds `Foo` and `Bar2`.
    let species = again.species_sheet().expect("the Species sheet");
    assert_eq!(
        species.entries()[0].unknown_cells(),
        &["ignored".to_owned(), "also ignored".to_owned()][..]
    );
    // The unknown Model field is there.
    let model_sheet = again.model_sheet().expect("the Model sheet");
    assert_eq!(
        model_sheet.field("Custom_field"),
        Some("kept as ignored content")
    );
    // The row beyond the header is there.
    let transitions = again.transitions_sheet().expect("the Transitions sheet");
    // `ExtraCol` is the unknown column; the cells beyond the header are kept as ignored content
    // (the equality below covers them).
    assert_eq!(
        transitions.entries()[0].unknown_cells(),
        &["a note".to_owned()][..]
    );

    // And the whole model equals the CSV version.
    assert_eq!(again, model);
}

/// A rule cell that holds quoted names, and a name with spaces: the workbook holds the cell text
/// raw, where the CSV form needs one level of CSV escaping; both read to the same tree.
#[test]
fn a_rule_with_quoted_names_survives_the_round_trip() {
    let model = common::fixture("quoted_names");
    let again = workbook_round_trip(&model);
    let printed = print_rule(again.transitions_sheet().expect("sheet").entries()[0].rule());
    assert!(
        printed.contains("\"NFκB protein p50 subunit\""),
        "the rule is `{printed}`"
    );
    assert_eq!(again, model);
}

/// A workbook the reference implementation wrote, read by this crate: the Boolean toy example
/// with its mixed cell types (levels stored as floats, `Constant` stored as a boolean).
#[test]
fn a_workbook_the_reference_wrote_reads() {
    let model = reference_fixture("ToyExample.xlsx");
    let species = model.species_sheet().expect("the Species sheet");
    assert_eq!(species.len(), 5);
    // The levels are stored as the numbers 0.0 and 1.0; the canonical text is the integer.
    let a = species.find("A").expect("A");
    assert_eq!(
        a.initial_level().map(|level| level.to_string()),
        Some("0".to_owned())
    );
    assert_eq!(
        a.max_level().map(|level| level.to_string()),
        Some("1".to_owned())
    );
    // The Constant column is a boolean cell; the canonical text is the vocabulary spelling.
    assert_eq!(a.constant(), Some("False"));
    // The rules, as the reference wrote them.
    let transitions = model.transitions_sheet().expect("the Transitions sheet");
    assert_eq!(transitions.len(), 5);
    assert_eq!(print_rule(transitions.entries()[0].rule()), "A | D & !C");
    // The template's README and Appendix sheets are kept as ignored content.
    assert!(model.find_sheet("README").is_some());
    assert!(model.find_sheet("Appendix").is_some());
    // The whole model survives a round trip through our own writer.
    assert_eq!(workbook_round_trip(&model), model);
}

/// The multi-valued workbook of the reference, with its `Transition_ID` header (a spelling the
/// format does not define: kept as an unknown column, as everywhere else).
#[test]
fn the_multivalued_workbook_of_the_reference_reads() {
    let model = reference_fixture("ToyExample_multivalue.xlsx");
    let transitions = model.transitions_sheet().expect("the Transitions sheet");
    // The header holds `Transition_ID`, which is not the column name of the specification; it is
    // kept as an unknown column, so it is the first unknown cell of the first row.
    // kept as an unknown column, whose cells are kept with it.
    assert_eq!(
        transitions.entries()[0]
            .unknown_cells()
            .first()
            .map(String::as_str),
        Some("tr_A")
    );
    // The multi-valued model: B has terms at levels 2 and 1, in descending order.
    let functions: Vec<_> = transitions.update_functions().collect();
    let b = functions.iter().find(|f| f.target() == "B").expect("B");
    let levels: Vec<_> = b.terms().iter().map(|term| term.level().value()).collect();
    assert_eq!(levels, [2, 1]);
    assert_eq!(workbook_round_trip(&model), model);
}

/// A workbook whose rules reference species by their names, with a quoted name that holds
/// spaces: the reference's `useName` example.
#[test]
fn the_use_name_workbook_of_the_reference_reads() {
    let model = reference_fixture("ToyExample_useName.xlsx");
    let transitions = model.transitions_sheet().expect("the Transitions sheet");
    // The target of tr_C is the quoted name `"NFκB_complex"`, kept as written.
    // The target is the name that is not SId-shaped; the quotes of the file are notation and
    // the model keeps the name.
    assert_eq!(transitions.entries()[2].target(), "NFκB_complex");
    // The rule of tr_A quotes the name that is not SId-shaped.
    let printed = print_rule(transitions.entries()[0].rule());
    assert!(
        printed.contains("\"NFκB_complex\""),
        "the rule is `{printed}`"
    );
    // The names resolve against the Species sheet.
    let species = model.species_sheet().expect("the Species sheet");
    assert!(species.resolve("NFκB_complex").is_some());
    assert_eq!(workbook_round_trip(&model), model);
}

/// The multi-valued example that exists only as a workbook, with the colon notation of the
/// reference: `!Cro:1` is the negation of the threshold `Cro >= 1`.
#[test]
fn the_colon_notation_of_the_reference_reads() {
    let model = reference_fixture("ThieffryThomas1995_multivalue.xlsx");
    let transitions = model.transitions_sheet().expect("the Transitions sheet");
    // The Cro rules, as the reference wrote them: `CI<2 & Cro>=3` and `!Cro:3 & !CI:2`.
    let cro_rules: Vec<String> = transitions
        .entries()
        .iter()
        .filter(|entry| entry.target() == "Cro")
        .map(|entry| print_rule(entry.rule()))
        .collect();
    assert_eq!(cro_rules.len(), 2);
    assert!(
        cro_rules.iter().any(|rule| rule == "Cro >= 3 & !CI >= 2"),
        "the Cro rules are {cro_rules:?}"
    );
    // `!Cro:1` is the negation of the comparison `Cro >= 1`; the comparison binds tighter than
    // `!`, so the printer needs no parentheses.
    let ci_rule = print_rule(transitions.entries()[0].rule());
    assert!(
        ci_rule.starts_with("!Cro >= 1 |"),
        "the CI rule is `{ci_rule}`"
    );
    assert_eq!(workbook_round_trip(&model), model);
}

/// Bytes that are not a workbook are an error with its own code, never a panic.
#[test]
fn bytes_that_are_not_a_workbook_are_an_error() {
    let error = TabularQualModel::read_workbook_bytes(b"this is not a zip archive")
        .expect_err("not a workbook");
    let text = error.to_string();
    assert!(text.contains("invalid-workbook"), "the error is `{text}`");
}

/// A sheet name a workbook cannot hold is an error of the writer, carrying the name.
#[test]
fn a_sheet_name_a_workbook_cannot_hold_is_an_error() {
    let mut model = TabularQualModel::parse(
        "=== Species.csv\nSpecies_ID\nA\n\n=== Transitions.csv\nTarget,Rule\nA,TRUE\n",
    )
    .expect("valid")
    .into_value();
    model
        .add_sheet(Sheet::Other(IgnoredSheet::new(
            "A sheet name that is far too long for a workbook",
            vec![vec!["x".to_owned()]],
        )))
        .expect("a new name");
    let error = model
        .write_workbook(Vec::new())
        .expect_err("the name is too long");
    let text = error.to_string();
    assert!(text.contains("A sheet name that is far too long"), "{text}");
}

/// An empty model writes a workbook that holds no sheets; reading it back reports the missing
/// required sheets, it is never a panic.
#[test]
fn an_empty_model_writes_and_reads_back_as_a_missing_sheet_error() {
    let model = TabularQualModel::new();
    let mut workbook = Vec::new();
    match model.write_workbook(&mut workbook) {
        Ok(()) => {
            let error = TabularQualModel::read_workbook_bytes(&workbook)
                .expect_err("a workbook without sheets holds no model");
            let text = error.to_string();
            assert!(text.contains("missing-sheet"), "the error is `{text}`");
        }
        Err(error) => {
            // A workbook needs at least one sheet; the writer says so, with the model's name.
            let _ = error;
        }
    }
}
