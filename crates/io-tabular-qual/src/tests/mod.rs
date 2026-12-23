mod editing;
mod errors;
mod reading;
#[cfg(feature = "xlsx")]
mod workbook;

use crate::{Parsed, TabularQualModel, dialect};

/// The name of a CSV file, and its content.
type Part<'a> = (&'a str, &'a str);

/// Two species with an id and a name.
const SPECIES: &str = "Species_ID,Name\nA,Protein A\nB,NF-kB\n";

/// Reads a model with the species `A` (*Protein A*) and `B` (*NF-kB*), and the given sheet with
/// transitions.
fn read_transitions(transitions: &str) -> TabularQualModel {
    read(&[("Species.csv", SPECIES), ("Transitions.csv", transitions)]).into_value()
}

/// Reads a valid model, and checks that it does not change when it is written and read again.
fn read(parts: &[Part]) -> Parsed<TabularQualModel> {
    let parsed = TabularQualModel::read_parts(parts.iter().copied())
        .unwrap_or_else(|error| panic!("{parts:?} is not valid: {error}"));
    check_round_trip(parsed.value());
    parsed
}

fn check_round_trip(model: &TabularQualModel) {
    let text = model.to_string();
    let again: TabularQualModel = text.parse().expect("the text is valid");
    assert_eq!(&again, model, "{text}");
    let again = TabularQualModel::read_parts(model.write_parts()).expect("the parts are valid");
    assert_eq!(again.value(), model, "{text}");
}

fn rules(model: &TabularQualModel) -> Vec<String> {
    let rules = model.transitions().iter().map(|row| row.rule());
    rules.map(|rule| dialect().print_expression(rule)).collect()
}
