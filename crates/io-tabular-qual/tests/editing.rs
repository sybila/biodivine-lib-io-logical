//! Editing an existing model in place: the mutable sheet accessors and the entry mutators,
//! without the remove-sheet / re-add-sheet surgery.

use biodivine_lib_io_core::parse_expression;
use biodivine_lib_io_tabular_qual::{TabularQualModel, dialect};

fn fixture() -> TabularQualModel {
    TabularQualModel::parse(
        "=== Species.csv\nSpecies_ID,Name\nA,Alpha\nB,Beta\nC,Gamma\n\n\
         === Transitions.csv\nTarget,Level,Rule\nA,1,B\nB,1,A | C\nC,0,A\n",
    )
    .expect("valid")
    .into_value()
}

#[test]
fn a_rule_is_edited_in_place_through_the_sheet() {
    let mut model = fixture();
    let sheet = model.transitions_sheet_mut().expect("the sheet");
    sheet.entry_mut(1).expect("the second rule").set_rule(
        parse_expression(&dialect(), "!A & C")
            .expect("valid")
            .into_value(),
    );
    // The rule keeps its place; no sheet was removed or re-added.
    let written = model.to_string();
    assert!(written.contains("!A & C"), "{written}");
    let again = TabularQualModel::parse(&written)
        .expect("valid")
        .into_value();
    assert_eq!(again, model);
    assert_eq!(again.transitions_sheet().expect("sheet").entries().len(), 3);
}

#[test]
fn a_species_is_edited_in_place() {
    let mut model = fixture();
    model
        .species_sheet_mut()
        .expect("the sheet")
        .entry_mut(0)
        .expect("the first species")
        .set_name("Alpha renamed");
    let again = TabularQualModel::parse(&model.to_string())
        .expect("valid")
        .into_value();
    assert_eq!(again, model);
    assert_eq!(
        again.species_sheet().expect("sheet").entries()[0].name(),
        Some("Alpha renamed")
    );
}

#[test]
fn the_limits_refuse_an_out_of_proportion_input() {
    let options = biodivine_lib_io_tabular_qual::ReadOptions::new()
        .with_max_rows_per_sheet(2)
        .with_max_part_bytes(1000);
    let error = TabularQualModel::read_parts_with(
        [(
            "Transitions.csv".to_string(),
            "Target,Rule\nA,1\nB,1\nC,1\n".to_string(),
        )],
        &options,
    )
    .unwrap_err();
    assert!(
        error
            .diagnostics()
            .iter()
            .any(|diagnostic| diagnostic.code() == "too-many-rows")
    );

    let options = biodivine_lib_io_tabular_qual::ReadOptions::new().with_max_part_bytes(4);
    let error = TabularQualModel::read_parts_with(
        [(
            "Transitions.csv".to_string(),
            "Target,Rule\nA,1\n".to_string(),
        )],
        &options,
    )
    .unwrap_err();
    assert!(
        error
            .diagnostics()
            .iter()
            .any(|diagnostic| diagnostic.code() == "part-too-large")
    );

    // The default limits do not touch a model of this size.
    let model = fixture();
    assert!(
        TabularQualModel::read_parts_with(
            model.write_parts().into_iter(),
            &biodivine_lib_io_tabular_qual::ReadOptions::default()
        )
        .is_ok()
    );
}
