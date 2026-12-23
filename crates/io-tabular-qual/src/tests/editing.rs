use super::{check_round_trip, read_transitions, rules};
use crate::{
    Expression, Interaction, ModelError, ModelInfo, OtherSheet, Sign, Species, SpeciesType,
    TabularQualModel, Transition, dialect,
};
use biodivine_lib_io_core::{Span, parse_expression};

fn rule(text: &str) -> Expression {
    parse_expression(dialect(), text)
        .expect("valid")
        .into_value()
}

fn transition(target: &str, text: &str) -> Transition {
    Transition::new(target, rule(text)).expect("valid")
}

fn unknown(name: &str) -> ModelError {
    ModelError::UnknownSpecies {
        name: name.to_owned(),
    }
}

#[test]
fn a_model_that_uses_everything_can_be_read_again() {
    let mut model = TabularQualModel::new();
    check_round_trip(&model);

    let info = model.info_mut();
    info.set_field(" Name ", " Test, \"1\"\n2 ").expect("valid");
    assert!(info.field(" Name ").is_some());
    info.set_field("Lab", "L").expect("valid");
    info.set_field("=== X.csv", "=== Y.csv").expect("valid");
    info.add_creator("Last, First");
    info.add_contributor("Last, First");
    info.add_note("a");
    info.add_note("b");
    assert_eq!(info.name(), Some("Test, \"1\"\n2"));
    assert_eq!(info.field("Notes2"), Some("b"));

    let mut species = Species::new("A");
    species.set_name("\u{feff}Protein \"A\"");
    species.set_compartment("cell");
    species.set_species_type(Some(SpeciesType::Input));
    species.set_constant(Some(true));
    species.set_initial_level(Some(1));
    species.set_max_level(Some(u32::MAX));
    species.add_annotation("is", "a:1, a:2");
    species.add_annotation("", "a:3");
    species.add_note("\r");
    species.add_note("a\r\nb");
    species.set_comments("=== Species.csv");
    species.set_other_cell("Lab", "L").expect("valid");
    assert_eq!(species.annotations().len(), 3);
    assert_eq!(species.notes().collect::<Vec<_>>(), ["a\r\nb"]);
    model.add_species(species).expect("valid");
    let mut species = Species::new("");
    species.set_name("TRUE");
    species.set_species_type(Some(SpeciesType::Internal));
    species.set_constant(Some(false));
    model.add_species(species).expect("valid");
    let mut species = Species::new("1 + 1");
    species.set_species_type(Some(SpeciesType::Output));
    model.add_species(species).expect("valid");

    let mut row = transition(
        "\u{feff}Protein \"A\"",
        "\"TRUE\" == 2 ^ !\"1 + 1\":3 | true",
    );
    row.set_id("t");
    row.set_name("first");
    row.set_level(0);
    row.set_comments("c");
    row.add_note("n");
    row.add_annotation("isDescribedBy", "a:1");
    row.set_other_cell("Lab", "L").expect("valid");
    model.add_transition(row).expect("valid");
    assert_eq!(rules(&model), ["\"TRUE\" = 2 ^ !\"1 + 1\" >= 3 | TRUE"]);

    for sign in [Sign::Positive, Sign::Negative, Sign::Dual, Sign::Unknown] {
        let mut interaction = Interaction::new("TRUE", "1 + 1");
        interaction.set_sign(Some(sign));
        model.add_interaction(interaction).expect("valid");
    }

    let rows = vec![
        vec![String::new(), " \"x\" ".to_owned()],
        vec!["\u{feff}".to_owned()],
    ];
    let sheet = OtherSheet::new("Lab \"1\"", rows).expect("valid");
    model.add_other_sheet(sheet).expect("valid");
    check_round_trip(&model);
}

#[test]
fn an_empty_text_removes_a_cell() {
    let mut species = Species::new("A");
    species.set_name("N");
    species.set_species_type(Some(SpeciesType::Input));
    species.set_constant(Some(true));
    species.set_initial_level(Some(1));
    species.set_max_level(Some(1));
    species.set_other_cell("Lab", "L").expect("valid");
    species.set_name(" ");
    species.set_species_type(None);
    species.set_constant(None);
    species.set_initial_level(None);
    species.set_max_level(None);
    species.set_other_cell("Lab", "").expect("valid");
    assert_eq!(species, Species::new("A"));
    let mut interaction = Interaction::new("A", "B");
    interaction.set_sign(Some(Sign::Dual));
    interaction.set_sign(None);
    assert_eq!(interaction, Interaction::new("A", "B"));
}

#[test]
fn columns_of_the_format_are_not_other_columns() {
    let mut species = Species::new("A");
    for name in ["", " ", "Species_ID", "MaxLevel ", "Notes", "Relation7"] {
        let result = species.set_other_cell(name, "text");
        assert!(
            matches!(result, Err(ModelError::InvalidColumnName { .. })),
            "{name}"
        );
    }
    let mut row = transition("A", "A");
    assert!(row.set_other_cell("Transition_ID", "text").is_err());
    assert!(
        Interaction::new("A", "A")
            .set_other_cell("Sign", "text")
            .is_err()
    );
    assert!(ModelInfo::new().set_field(" ", "text").is_err());
}

#[test]
fn rules_that_the_format_cannot_express_are_rejected() {
    let leaf = |name: &str| Expression::identifier(name, Span::new(0, 0));
    let number = |text: &str| Expression::literal(text, Span::new(0, 0));
    let mut deep = leaf("A");
    for _ in 0..=Expression::MAX_DEPTH {
        deep = Expression::prefix("!", deep);
    }
    let cases = [
        leaf(""),
        leaf("a\"b"),
        number("4294967296"),
        number("A"),
        Expression::infix(leaf("A"), "=>", leaf("B")),
        Expression::infix(leaf("A"), ">=", leaf("B")),
        Expression::infix(leaf("A"), ">=", number("01x")),
        Expression::prefix("-", leaf("A")),
        Expression::call("f", vec![leaf("A")], Span::new(0, 0)),
        Expression::conditional(leaf("A"), leaf("A"), leaf("A")),
        Expression::Nary {
            operator: "&".to_owned(),
            operands: vec![leaf("A")],
        },
        deep,
    ];
    let mut row = transition("A", "A");
    for case in cases {
        let result = row.set_rule(case.clone());
        assert!(
            matches!(result, Err(ModelError::InvalidRule { .. })),
            "{case:?}"
        );
    }
    assert_eq!(row, transition("A", "A"));
    row.set_rule(rule("!A")).expect("valid");
    assert_eq!(row.rule(), &rule("!A"));
}

#[test]
fn references_are_checked() {
    let mut model = read_transitions("Target,Rule\nA,\"!\"\"NF-kB\"\"\"\n");
    let original = model.clone();
    assert_eq!(
        model.add_transition(transition("C", "A")),
        Err(unknown("C"))
    );
    assert_eq!(
        model.add_transition(transition("A", "A & C")),
        Err(unknown("C"))
    );
    assert_eq!(
        model.set_transition(0, transition("", "A")),
        Err(unknown(""))
    );
    assert_eq!(
        model.add_interaction(Interaction::new("C", "A")),
        Err(unknown("C"))
    );
    assert_eq!(
        model.set_interaction(0, Interaction::new("A", "A")),
        Err(ModelError::InvalidIndex { index: 0, count: 0 })
    );
    assert_eq!(
        model.add_interaction(Interaction::new("A", "C")),
        Err(unknown("C"))
    );
    assert_eq!(model, original);
}

#[test]
fn a_species_that_is_used_stays_in_the_model() {
    let mut model = read_transitions("Target,Rule\nA,\"!\"\"NF-kB\"\"\"\n");
    let in_use = |name: &str| ModelError::SpeciesInUse {
        name: name.to_owned(),
    };
    let original = model.clone();
    assert_eq!(model.remove_species(1), Err(in_use("NF-kB")));
    assert_eq!(model.remove_species(0), Err(in_use("A")));
    assert_eq!(
        model.set_species(1, Species::new("B")),
        Err(in_use("NF-kB"))
    );
    let id = "B".to_owned();
    assert_eq!(
        model.set_species(0, Species::new("B")),
        Err(ModelError::DuplicateIdentifier { id })
    );
    assert_eq!(
        model.set_species(0, Species::new("")),
        Err(ModelError::MissingIdentifier)
    );
    assert_eq!(
        model.add_species(Species::new("")),
        Err(ModelError::MissingIdentifier)
    );
    assert!(model.add_species(Species::new("A")).is_err());
    let index = ModelError::InvalidIndex { index: 2, count: 2 };
    assert_eq!(model.remove_species(2), Err(index.clone()));
    assert_eq!(model.set_species(2, Species::new("C")), Err(index));
    assert_eq!(model, original);

    // A species can change as long as all references still have a meaning.
    let mut species = model.species()[1].clone();
    species.set_max_level(Some(2));
    model
        .set_species(1, species.clone())
        .expect("the names are the same");
    species.set_id("C");
    let old = model
        .set_species(1, species)
        .expect("the name `NF-kB` is the same");
    assert_eq!(old.id(), Some("B"));
    assert_eq!(model.find_species("B"), None);
    check_round_trip(&model);

    model.remove_transition(0).expect("the row exists");
    model.remove_species(0).expect("the species is not used");
    assert_eq!(model.find_species("C"), Some(&model.species()[0]));
    check_round_trip(&model);
}

#[test]
fn a_name_keeps_its_meaning_when_the_species_change() {
    let named = |id: &str, name: &str| {
        let mut species = Species::new(id);
        species.set_name(name);
        species
    };
    let in_use = |name: &str| {
        let name = name.to_owned();
        Err(ModelError::SpeciesInUse { name })
    };
    let mut model = TabularQualModel::new();
    for species in [
        named("s", "G"),
        named("A", "x"),
        named("B", "A"),
        named("C", "G"),
    ] {
        model.add_species(species).expect("valid");
    }
    model
        .add_transition(transition("A", "G & G_1"))
        .expect("valid");
    let original = model.clone();
    // Now `A` would be the name of the species `B`.
    assert_eq!(model.remove_species(1).map(drop), in_use("A"));
    assert_eq!(
        model.set_species(1, Species::new("y")).map(drop),
        in_use("A")
    );
    // Now `G` would be the species `C`, or the new species.
    assert_eq!(model.remove_species(0).map(drop), in_use("G"));
    assert_eq!(model.add_species(Species::new("G")), in_use("G"));
    assert_eq!(model.add_species(named("D", "G_1")), in_use("G_1"));
    assert_eq!(model, original);

    model
        .add_species(named("D", "G"))
        .expect("the other names have the same meaning");
    model.remove_species(2).expect("it is not used");
    let find = |name| model.find_species(name).and_then(|species| species.id());
    assert_eq!(
        [find("A"), find("G"), find("G_1"), find("G_2")],
        [Some("A"), Some("s"), Some("C"), Some("D")]
    );
    check_round_trip(&model);
}

#[test]
fn rows_can_be_replaced_and_removed() {
    let mut model = read_transitions("Target,Rule\nA,A\nB,B\n");
    let old = model
        .set_transition(0, transition("A", "B"))
        .expect("valid");
    assert_eq!(old, transition("A", "A"));
    assert_eq!(rules(&model), ["B", "B"]);
    assert_eq!(model.remove_transition(2), None);
    assert_eq!(model.remove_transition(1), Some(transition("B", "B")));
    assert!(model.set_transition(1, transition("A", "B")).is_err());

    model
        .add_interaction(Interaction::new("A", "B"))
        .expect("valid");
    model
        .add_interaction(Interaction::new("B", "B"))
        .expect("valid");
    model
        .set_interaction(0, Interaction::new("A", "A"))
        .expect("valid");
    assert_eq!(model.interactions()[0], Interaction::new("A", "A"));
    assert_eq!(
        model.remove_interaction(1),
        Some(Interaction::new("B", "B"))
    );
    assert_eq!(model.remove_interaction(1), None);

    let sheet = |name: &str| OtherSheet::new(name, Vec::new()).expect("valid");
    model.add_other_sheet(sheet("Lab")).expect("valid");
    let name = "LAB".to_owned();
    assert_eq!(
        model.add_other_sheet(sheet("LAB")),
        Err(ModelError::DuplicateSheet { name })
    );
    assert_eq!(model.remove_other_sheet(1), None);
    assert_eq!(model.remove_other_sheet(0), Some(sheet("Lab")));
}

#[test]
fn some_names_cannot_be_used_for_other_sheets() {
    for name in ["", " a", "a\n", "../a", "a\\b", "species", "x_Model"] {
        let result = OtherSheet::new(name, Vec::new());
        assert!(
            matches!(result, Err(ModelError::InvalidSheetName { .. })),
            "{name}"
        );
    }
    assert!(OtherSheet::new("SubSpecies", Vec::new()).is_ok());
}
