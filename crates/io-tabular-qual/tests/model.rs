//! The features of the format, each with the test the plan asks for: rules by id and by quoted
//! name, constants, the threshold shorthand, the controlled vocabulary, the order of the terms,
//! the four sheets, and the errors.

mod common;

use biodivine_lib_io_tabular_qual::{Sign, SpeciesType, TabularQualModel, print_rule};

/// A rule may reference a species by its id or by its name; a quoted name keeps its spaces.
#[test]
fn rules_reference_species_by_id_and_by_name() {
    let model = common::fixture("quoted_names");
    let sheet = model.transitions_sheet().expect("the Transitions sheet");
    let entries = sheet.entries();

    // The first rule references the species by its *name*, in quotes, and by its id.
    let printed = print_rule(entries[0].rule());
    assert!(
        printed.contains("\"NFκB protein p50 subunit\""),
        "the rule is `{printed}`"
    );
    // The target of the first row is a name (quoted in the file, as the specification requires
    // for a name that is not SId-shaped), resolved by name.
    assert_eq!(entries[0].target(), "NF-κB complex");
    assert!(
        model
            .species_sheet()
            .expect("sheet")
            .resolve("NF-κB complex")
            .is_some()
    );

    // The second references by id.
    assert_eq!(print_rule(entries[1].rule()), "IKK | C");
}

/// A species without transitions is a constant; the `Constant` column is kept as written.
#[test]
fn constants_are_species_without_transitions() {
    let model = common::fixture("constants");
    let constants: Vec<&str> = model
        .constants()
        .iter()
        .map(|species| species.id().expect("an id"))
        .collect();
    // E and F have no transition; D does.
    assert_eq!(constants, ["E", "F"]);

    // The Constant column of E is kept.
    let e = model
        .species_sheet()
        .expect("the Species sheet")
        .find("E")
        .expect("E");
    assert_eq!(e.constant(), Some("True"));
}

/// The threshold shorthand: `A:2` means `A >= 2` (the TabularQual shape of the level
/// comparison; trap S3's other face).
#[test]
fn the_threshold_shorthand_is_part_of_the_model() {
    let model = common::fixture("multivalued");
    let sheet = model.transitions_sheet().expect("the Transitions sheet");
    // The rule of tr_Cro_2 is `!CI:2`, which is the tree of `!(CI >= 2)`.
    let cro2 = sheet
        .entries()
        .iter()
        .find(|entry| entry.id() == Some("tr_Cro_2"))
        .expect("tr_Cro_2");
    assert_eq!(
        print_rule(cro2.rule()),
        "!CI >= 2",
        "the shorthand is the comparison"
    );
    let text = model.to_string();
    assert!(
        text.contains("!CI >= 2"),
        "the model prints the shorthand as the comparison: `{text}`"
    );
}

/// The controlled vocabulary: the known values are recognised, the unknown ones are kept and
/// reported.
#[test]
fn the_controlled_vocabulary_is_part_of_the_model() {
    let model = common::fixture("interactions");
    let interactions = model.interactions_sheet().expect("the Interactions sheet");
    let signs: Vec<Sign> = interactions
        .entries()
        .iter()
        .map(|entry| entry.sign().expect("a sign").parse().expect("known"))
        .collect();
    assert_eq!(signs, [Sign::Positive, Sign::Negative, Sign::Dual],);

    let species = model.species_sheet().expect("the Species sheet");
    assert_eq!(
        species.entries()[0]
            .species_type()
            .map(|t| t.parse::<SpeciesType>().expect("known")),
        Some(SpeciesType::Internal),
    );

    // The unknown value of the unknown_content fixture is kept and reported.
    let parsed = TabularQualModel::read_path(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("test-inputs/unknown_content"),
    )
    .expect("valid");
    let b = parsed
        .value()
        .species_sheet()
        .expect("the Species sheet")
        .find("B")
        .expect("B");
    assert_eq!(b.species_type(), Some("Weird"));
    assert_eq!(b.constant(), Some("MAYBE"));
    assert!(
        parsed
            .warnings()
            .iter()
            .any(|w| w.code() == "unknown-vocabulary-value")
    );
}

/// The terms of an update function come by descending level, whatever the order of the rows;
/// the sheet keeps the order of the file.
#[test]
fn terms_are_ordered_by_descending_level() {
    let model = common::fixture("multivalued");
    let sheet = model.transitions_sheet().expect("the Transitions sheet");

    // The file lists the Cro rows 1, 2, 3.
    let cro_rows: Vec<u32> = sheet
        .entries()
        .iter()
        .filter(|entry| entry.target() == "Cro")
        .map(|entry| entry.level().expect("a level").value())
        .collect();
    assert_eq!(cro_rows, [1, 2, 3]);

    // The update function orders them 3, 2, 1.
    let cro = sheet
        .update_functions()
        .find(|f| f.target() == "Cro")
        .expect("Cro");
    let levels: Vec<u32> = cro.terms().iter().map(|t| t.level().value()).collect();
    assert_eq!(levels, [3, 2, 1]);
    assert_eq!(cro.default_level().value(), 0);
}

/// The four sheets of the specification, with their typed views.
#[test]
fn the_four_sheets_are_read() {
    let model = common::fixture("toy_example");
    assert!(model.model_sheet().is_some(), "the Model sheet");
    assert!(model.species_sheet().is_some(), "the Species sheet");
    assert!(model.transitions_sheet().is_some(), "the Transitions sheet");
    assert!(
        model.interactions_sheet().is_some(),
        "the Interactions sheet"
    );

    let model_sheet = model.model_sheet().expect("the Model sheet");
    assert_eq!(model_sheet.model_id(), Some("ToyExample_boolean"));
    assert_eq!(
        model_sheet.name(),
        Some("Example Boolean model of NF-κB signaling pathway")
    );
    assert_eq!(model_sheet.creators().count(), 3);
    assert!(model_sheet.notes().count() >= 2);

    let species = model.species_sheet().expect("the Species sheet");
    assert_eq!(species.len(), 5);
    let a = species.find("A").expect("A");
    assert_eq!(a.name(), Some("RELA"));
    assert_eq!(a.annotations().len(), 2);
    assert_eq!(a.annotations()[0].relation(), "is");
    assert_eq!(a.annotations()[0].identifier(), "uniprot:P06539");
    assert_eq!(a.annotations()[1].relation(), "encodes");

    let transitions = model.transitions_sheet().expect("the Transitions sheet");
    assert_eq!(transitions.len(), 5);
    let tr_a = transitions
        .entries()
        .iter()
        .find(|entry| entry.id() == Some("tr_A"))
        .expect("tr_A");
    assert_eq!(tr_a.target(), "A");
    assert_eq!(
        tr_a.level(),
        Some(biodivine_lib_io_tabular_qual::Level::new(1))
    );
    // The rule `A | (D & !C)` prints in its minimal form.
    assert_eq!(print_rule(tr_a.rule()), "A | D & !C");
}

/// The interactions of the fixture, with their annotations.
#[test]
fn interactions_are_read() {
    let model = common::fixture("interactions");
    let interactions = model.interactions_sheet().expect("the Interactions sheet");
    assert_eq!(interactions.len(), 3);
    let first = &interactions.entries()[0];
    assert_eq!(first.target(), "A");
    assert_eq!(first.source(), "B");
    assert_eq!(first.sign(), Some("positive"));
    assert_eq!(first.annotations().len(), 1);
    assert_eq!(first.annotations()[0].relation(), "isDescribedBy");
    // The second interaction holds two comma-separated identifiers.
    let second = &interactions.entries()[1];
    assert_eq!(second.annotations().len(), 2);
    assert_eq!(second.annotations()[1].identifier(), "ECO:0007392");
}

/// The errors of the format, with their codes.
#[test]
fn the_errors_carry_their_codes() {
    // No Transitions sheet.
    let error = TabularQualModel::parse("=== Species.csv\nSpecies_ID\nA\n").expect_err("error");
    assert!(
        error
            .diagnostics()
            .iter()
            .any(|d| d.code() == "missing-sheet")
    );

    // A rule that names an unknown species.
    let error = TabularQualModel::parse(
        "=== Species.csv\nSpecies_ID\nA\n\n=== Transitions.csv\nTarget,Rule\nA,B\n",
    )
    .expect_err("error");
    assert!(
        error
            .diagnostics()
            .iter()
            .any(|d| d.code() == "unknown-species")
    );

    // A species without id and name.
    let error = TabularQualModel::parse(
        "=== Species.csv\nSpecies_ID,Name\n,\n\n=== Transitions.csv\nTarget,Rule\nA,TRUE\n",
    )
    .expect_err("error");
    assert!(
        error
            .diagnostics()
            .iter()
            .any(|d| d.code() == "missing-identifier")
    );

    // A level that is not a level.
    let error = TabularQualModel::parse(
        "=== Species.csv\nSpecies_ID,MaxLevel\nA,x\n\n=== Transitions.csv\nTarget,Rule\nA,TRUE\n",
    )
    .expect_err("error");
    assert!(
        error
            .diagnostics()
            .iter()
            .any(|d| d.code() == "invalid-integer")
    );

    // Two files for one sheet.
    let error = TabularQualModel::read_parts([
        ("X_Species.csv".to_owned(), "Species_ID\nA\n".to_owned()),
        ("Y_Species.csv".to_owned(), "Species_ID\nB\n".to_owned()),
        (
            "X_Transitions.csv".to_owned(),
            "Target,Rule\nA,TRUE\n".to_owned(),
        ),
    ])
    .expect_err("error");
    assert!(
        error
            .diagnostics()
            .iter()
            .any(|d| d.code() == "duplicate-sheet")
    );

    // A text form without sections.
    let error = TabularQualModel::parse("Species_ID,Name\n").expect_err("error");
    assert!(
        error
            .diagnostics()
            .iter()
            .any(|d| d.code() == "invalid-bundle")
    );

    // All diagnostics come together, not one at a time.
    let error = TabularQualModel::parse(
        "=== Species.csv\nSpecies_ID,MaxLevel\nA,x\nB,y\n\n=== Transitions.csv\nTarget,Rule\nC,C\n",
    )
    .expect_err("error");
    assert!(
        error.diagnostics().len() >= 4,
        "the diagnostics are {:?}",
        error.diagnostics()
    );
}

/// A hand-built model prints and reads back the same.
#[test]
fn a_built_model_round_trips() {
    use biodivine_lib_io_core::Expression;
    use biodivine_lib_io_tabular_qual::{Level, Species, Transition};

    let mut model = TabularQualModel::new();
    let mut a = Species::new();
    a.set_id("A");
    a.set_name("Alpha");
    a.set_max_level(Some(Level::new(1)));
    model.add_species(a).expect("valid");
    let mut b = Species::new();
    b.set_id("B");
    model.add_species(b).expect("valid");

    let rule = Expression::infix(
        Expression::identifier("B", biodivine_lib_io_core::Span::new(0, 1)),
        "&",
        Expression::prefix(
            "!",
            Expression::identifier("A", biodivine_lib_io_core::Span::new(2, 3)),
        ),
    );
    let mut t = Transition::new("A", rule);
    t.set_level(Some(Level::new(1)));
    model.add_transition(t).expect("valid");

    let text = model.to_string();
    let again = TabularQualModel::parse(&text).expect("valid").into_value();
    assert_eq!(again, model);

    // A rule that names nothing of the model is refused.
    let t = Transition::new(
        "A",
        Expression::identifier("Z", biodivine_lib_io_core::Span::new(0, 1)),
    );
    assert!(model.add_transition(t).is_err());
}
/// The Fauré 2006 fixture: the reference's own CSV files read, with their input written the way
/// the format writes it (`tr_CycD`: the rule of an input is the input itself).
#[test]
fn the_faure_fixture_reads_with_its_input() {
    let model = common::fixture("faure2006");
    let species = model.species_sheet().expect("the Species sheet");
    assert_eq!(species.len(), 10);
    let transitions = model.transitions_sheet().expect("the Transitions sheet");
    assert_eq!(transitions.len(), 10);
    let cycd = transitions
        .entries()
        .iter()
        .find(|entry| entry.id() == Some("tr_CycD"))
        .expect("tr_CycD");
    assert_eq!(print_rule(cycd.rule()), "CycD");
    let interactions = model.interactions_sheet().expect("the Interactions sheet");
    assert_eq!(interactions.len(), 35);
    // The model sheet holds the metadata, including the first row a generic CSV reader would
    // consume as a header.
    let model_sheet = model.model_sheet().expect("the Model sheet");
    assert_eq!(model_sheet.model_id(), Some("Faure2006"));
    assert!(model_sheet.source().is_some());
}

/// A chain of a hundred thousand operators survives the whole pipeline — parse, print, re-parse —
/// on the default thread stack (brief 3.7: no code path may overflow the stack).
#[test]
fn a_hundred_thousand_operators_survive_the_model() {
    let mut chain = String::from("a");
    for _ in 0..100_000 {
        chain.push_str(" & b");
    }
    let negated = format!("{}a", "!".repeat(100_000));
    let model = TabularQualModel::parse(&format!(
        "=== Species.csv\nSpecies_ID,Name\na,a\nb,b\n\n\
         === Transitions.csv\nTarget,Level,Rule\na,1,{chain}\n"
    ))
    .expect("valid")
    .into_value();
    let text = model.to_string();
    let again = TabularQualModel::parse(&text)
        .expect("still valid")
        .into_value();
    assert_eq!(again, model);

    // The same for a chain of negations, which counts as nesting.
    let model = TabularQualModel::parse(&format!(
        "=== Species.csv\nSpecies_ID,Name\na,a\n\n\
         === Transitions.csv\nTarget,Level,Rule\na,1,{negated}\n"
    ))
    .expect("valid")
    .into_value();
    let text = model.to_string();
    let again = TabularQualModel::parse(&text)
        .expect("still valid")
        .into_value();
    assert_eq!(again, model);
}
