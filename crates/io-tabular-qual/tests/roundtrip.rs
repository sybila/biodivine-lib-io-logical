//! The round-trip law of the plan: `parse(m.to_string()) == m` for every fixture, unknown
//! content included, and the two file forms carry the same model.

mod common;

use biodivine_lib_io_tabular_qual::TabularQualModel;

const FIXTURES: &[&str] = &[
    "toy_example",
    "faure2006",
    "multivalued",
    "quoted_names",
    "unknown_content",
    "constants",
    "interactions",
];

/// Every fixture survives `parse(m.to_string()) == m`.
#[test]
fn every_fixture_round_trips_through_the_text_form() {
    for name in FIXTURES {
        let model = common::fixture(name);
        let text = model.to_string();
        let again = TabularQualModel::parse(&text)
            .unwrap_or_else(|error| panic!("the fixture `{name}` does not parse back: {error}"))
            .into_value();
        assert_eq!(
            again, model,
            "the fixture `{name}` changed on the round trip"
        );
    }
}

/// Every fixture survives the file-system form: `read_path` → `write_parts` → `read_parts`.
#[test]
fn every_fixture_round_trips_through_the_file_form() {
    for name in FIXTURES {
        let model = common::fixture(name);
        let parts = model.write_parts();
        let again = TabularQualModel::read_parts(parts)
            .unwrap_or_else(|error| panic!("the fixture `{name}` does not read back: {error}"))
            .into_value();
        assert_eq!(
            again, model,
            "the fixture `{name}` changed on the file round trip"
        );
    }
}

/// The text form and the file form carry the same model.
#[test]
fn the_two_forms_agree() {
    for name in FIXTURES {
        let model = common::fixture(name);
        let from_text = TabularQualModel::parse(&model.to_string())
            .expect("valid")
            .into_value();
        let from_parts = TabularQualModel::read_parts(model.write_parts())
            .expect("valid")
            .into_value();
        assert_eq!(
            from_text, from_parts,
            "the fixture `{name}` differs between the forms"
        );
    }
}

/// `read_path` and `write_path` agree with the in-memory forms, on a directory of our own.
#[test]
fn the_file_system_form_round_trips() {
    let dir = std::env::temp_dir().join("biodivine-io-tabular-qual-roundtrip");
    let _ = std::fs::remove_dir_all(&dir);
    let model = common::fixture("multivalued");
    model.write_path(&dir).expect("write");
    let again = TabularQualModel::read_path(&dir)
        .expect("read")
        .into_value();
    assert_eq!(again, model);
    std::fs::remove_dir_all(&dir).ok();
}

/// Unknown sheets, columns, fields and rows survive a round trip of every fixture that holds
/// them, and the warnings name them.
#[test]
fn unknown_content_survives_and_is_reported() {
    let parsed = TabularQualModel::read_path(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("test-inputs/unknown_content"),
    )
    .expect("valid");
    let codes: Vec<&str> = parsed.warnings().iter().map(|w| w.code()).collect();
    for expected in [
        "unknown-sheet",            // the Whatever sheet
        "unknown-column",           // Foo and Bar2 in Species, ExtraCol in Transitions
        "unknown-field",            // Custom_field in the Model sheet
        "unknown-vocabulary-value", // Weird and MAYBE
        "ragged-row",               // the overflow cell of the transition row
    ] {
        assert!(
            codes.contains(&expected),
            "the warnings {codes:?} lack `{expected}`"
        );
    }
    let model = parsed.into_value();
    let text = model.to_string();
    let again = TabularQualModel::parse(&text).expect("valid").into_value();
    assert_eq!(again, model);
    // README and Appendix are named by the specification: kept, not reported as unknown.
    let readme = model.find_sheet("README").expect("the README sheet");
    assert_eq!(readme.name(), "README");
    assert!(model.find_sheet("Appendix").is_some());
    // The unknown sheet and its rows are still there, unchanged.
    let whatever = model.find_sheet("Whatever").expect("the sheet");
    assert_eq!(
        whatever.as_ignored().expect("ignored").rows()[1],
        vec!["is not".to_owned(), "one of the four".to_owned()],
    );
    // The unknown cells of the species row are kept.
    let species = model.species_sheet().expect("the Species sheet");
    assert_eq!(
        species.entries()[0].unknown_cells(),
        ["ignored", "also ignored"]
    );
    // The unknown field of the Model sheet is kept.
    let model_sheet = model.model_sheet().expect("the Model sheet");
    assert_eq!(
        model_sheet.field("Custom_field"),
        Some("kept as ignored content")
    );
}

/// A model with a CRLF file and a byte-order mark reads the same as one without.
#[test]
fn line_ends_and_bom_do_not_change_the_model() {
    let plain =
        "=== Species.csv\nSpecies_ID,Name\nA,A\n\n=== Transitions.csv\nTarget,Rule\nA,TRUE\n";
    let with_crlf = plain.replace('\n', "\r\n");
    let with_bom = format!("\u{feff}{plain}");
    let base = TabularQualModel::parse(plain).expect("valid").into_value();
    let crlf = TabularQualModel::parse(&with_crlf)
        .expect("valid")
        .into_value();
    let bom = TabularQualModel::parse(&with_bom)
        .expect("valid")
        .into_value();
    assert_eq!(crlf, base);
    assert_eq!(bom, base);
}
