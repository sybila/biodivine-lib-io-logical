//! The editing surface for annotations: a hand-built species, transition or interaction holds
//! its qualifier–identifier pairs and notes, and the sheet grows its repeated columns so that
//! nothing is dropped when the model is written.

use biodivine_lib_io_core::Expression;
use biodivine_lib_io_tabular_qual::{Interaction, Level, Species, TabularQualModel, Transition};

/// Builds the smallest model that holds one species, one rule and one interaction, each with two
/// annotation pairs and one note, and checks that writing and reading it back gives an equal
/// model — the columns the pairs need are there, numbered, and the values are the ones added.
#[test]
fn hand_built_annotations_are_written_and_read_back() {
    let mut model = TabularQualModel::new();

    let mut species = Species::new();
    species.set_id("CI");
    species.set_name("CI");
    species.set_max_level(Some(Level::new(3)));
    species.add_annotation("is", "uniprot:P02549");
    species.add_annotation("hasVersion", "chebi:35305");
    species.add_note("the inhibitor");
    model.add_species(species).expect("species");

    let mut transition = Transition::new(
        "CI",
        Expression::identifier("CI", biodivine_lib_io_core::Span::new(0, 2)),
    );
    transition.set_level(Some(Level::new(1)));
    transition.add_annotation("isDescribedBy", "go:0008150");
    transition.add_annotation("isDescribedBy", "pubmed:12345");
    transition.add_note("a note on the rule");
    model.add_transition(transition).expect("transition");

    let mut interaction = Interaction::new("CI", "CI");
    interaction.set_sign("positive");
    interaction.add_annotation("isDescribedBy", "go:0006915");
    interaction.add_annotation("encodes", "ncbigene:7132");
    interaction.add_note("an interaction note");
    // The Interactions sheet is added as a sheet; there is no model-level shortcut.
    let mut sheet = biodivine_lib_io_tabular_qual::InteractionsSheet::new();
    sheet.add(interaction);
    model
        .add_sheet(biodivine_lib_io_tabular_qual::Sheet::Interactions(sheet))
        .expect("interactions");

    let written = model.to_string();
    // The second pair of each sheet needed a column the canonical sheets do not have.
    assert!(written.contains("Relation2"), "{written}");
    assert!(written.contains("Identifier2"), "{written}");

    let again = TabularQualModel::parse(&written)
        .expect("the written model is valid")
        .into_value();
    assert_eq!(again, model);

    // The pairs come back with the suffixes they were added with, and pair by suffix.
    let ci = again
        .species_sheet()
        .expect("species")
        .find("CI")
        .expect("CI");
    let annotations: Vec<_> = ci
        .annotations()
        .iter()
        .map(|a| (a.relation().to_owned(), a.identifier().to_owned()))
        .collect();
    assert_eq!(
        annotations,
        [
            ("is".to_owned(), "uniprot:P02549".to_owned()),
            ("hasVersion".to_owned(), "chebi:35305".to_owned()),
        ]
    );
    assert_eq!(ci.notes(), ["the inhibitor"]);
}

/// An identifier without a relation takes the default qualifier of its sheet; an entry built
/// through `add_annotation` always carries its relation, whatever it is.
#[test]
fn the_relation_of_an_added_pair_is_kept_as_written() {
    let mut species = Species::new();
    species.set_id("X");
    species.add_annotation("hasPart", "go:0000001");
    assert_eq!(species.annotations().len(), 1);
    assert_eq!(species.annotations()[0].relation(), "hasPart");
    assert_eq!(species.annotations()[0].identifier(), "go:0000001");
}
