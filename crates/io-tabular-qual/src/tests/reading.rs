use super::{SPECIES, check_round_trip, read, read_transitions, rules};
use crate::{ReadError, Sign, SpeciesType, TabularQualModel};
use std::path::Path;

/// Reads one rule that can use the species `A` (*Protein A*) and `B` (*NF-kB*).
fn read_rule(rule: &str) -> String {
    let rule = rule.replace('"', "\"\"");
    let model = read_transitions(&format!("Target,Rule\nA,\"{rule}\"\n"));
    rules(&model).remove(0)
}

#[test]
fn rules_are_written_in_a_standard_form() {
    let cases = [
        ("A", "A"),
        ("\"A\"", "A"),
        ("\"Protein A\" & \"NF-kB\"", "\"Protein A\" & \"NF-kB\""),
        // The order of the operators.
        ("A | B ^ A & !B", "A | B ^ A & !B"),
        ("((A | B) ^ A) & !(B)", "((A | B) ^ A) & !B"),
        ("(A ^ B) ^ A", "A ^ B ^ A"),
        ("A ^ (B ^ A)", "A ^ (B ^ A)"),
        ("A & (B & (A & B))", "A & B & A & B"),
        ("!A >= 2", "!A >= 2"),
        ("!(A >= 2)", "!A >= 2"),
        // All comparisons.
        ("A:2&B : 1", "A >= 2 & B >= 1"),
        ("A==2|B=1|A!=0", "A = 2 | B = 1 | A != 0"),
        ("A>2|A<1|A<=1|A>=1", "A > 2 | A < 1 | A <= 1 | A >= 1"),
        // Constants.
        (
            "TRUE | false | tRuE | 0 | 1 | 2",
            "TRUE | FALSE | TRUE | 0 | 1 | 2",
        ),
        (" A\n&\nB ", "A & B"),
    ];
    for (rule, expected) in cases {
        assert_eq!(read_rule(rule), expected, "{rule}");
    }
}

#[test]
fn a_species_can_have_the_name_of_a_constant() {
    let model = read(&[
        ("Species.csv", "Name\nTRUE\n"),
        (
            "Transitions.csv",
            "Target,Rule\nTRUE,\"\"\"TRUE\"\" | TRUE\"\n",
        ),
    ])
    .into_value();
    assert_eq!(rules(&model), ["\"TRUE\" | TRUE"]);
    assert_eq!(model.constants().count(), 0);
}

#[test]
fn the_official_example_is_read_completely() {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/toy_example");
    let parsed = TabularQualModel::read_path(&directory).expect("valid");
    assert_eq!(parsed.warnings(), []);
    let model = parsed.into_value();
    check_round_trip(&model);

    let info = model.info();
    assert_eq!(info.id(), Some("ToyExample_boolean"));
    assert_eq!(info.field("Taxon"), Some("taxonomy:9606"));
    assert_eq!(info.creators().count(), 3);
    assert!(
        info.creators()
            .all(|creator| creator.ends_with(".edu") || creator.ends_with(".fr"))
    );
    assert_eq!(info.contributors().count(), 0);
    assert_eq!(info.notes().count(), 2);
    assert_eq!(info.other_fields().count(), 0);

    assert_eq!(model.species().len(), 5);
    assert_eq!(model.transitions().len(), 5);
    assert_eq!(model.interactions().len(), 8);
    assert_eq!(model.update_functions().count(), 5);
    assert_eq!(model.constants().count(), 0);
    let complex = model.find_species("C").expect("the species exists");
    assert_eq!(complex.species_type(), Some(SpeciesType::Internal));
    assert_eq!(model.interactions()[0].sign(), Some(Sign::Positive));
    assert!(!model.interactions()[0].annotations().is_empty());
}

#[test]
fn a_model_can_be_written_to_a_directory() {
    let directory = tempfile("directory").join("model");
    let model = read(&[
        ("x_species.CSV", "Species_ID\nA\n"),
        ("x_TRANSITIONS.csv", "Target,Rule\nA,A\n"),
        ("Lab.v1.csv", "\n,\na,,b,\n\"\", \nx\n"),
    ])
    .into_value();
    assert_eq!(model.other_sheets()[0].name(), "Lab.v1");
    model.write_path(&directory).expect("the directory is new");
    std::fs::write(directory.join("ignored.txt"), "text").expect("the directory exists");
    let again = TabularQualModel::read_path(&directory).expect("valid");
    assert_eq!(again.value(), &model);

    // A sheet that has no content anymore replaces the old file.
    let mut model = read(&[
        ("Species.csv", SPECIES),
        ("Transitions.csv", "Target,Rule\n"),
        ("Interactions.csv", "Target,Source\nA,B\n"),
        ("Model.csv", "Version,1\n"),
    ])
    .into_value();
    model.write_path(&directory).expect("the directory exists");
    model.remove_interaction(0).expect("there is one");
    model.info_mut().set_field("Version", "").expect("valid");
    model.write_path(&directory).expect("the directory exists");
    let again = TabularQualModel::read_path(&directory).expect("valid");
    assert_eq!(again.value().interactions(), []);
    assert_eq!(again.value().info(), model.info());

    std::fs::write(directory.join("Lab.v1.csv"), [0xff]).expect("the directory exists");
    let error = TabularQualModel::read_path(&directory).expect_err("the text is not UTF-8");
    assert!(matches!(&error, ReadError::Io(_)));
    assert!(error.to_string().contains("Lab.v1.csv"));
    std::fs::remove_dir_all(&directory).expect("the directory exists");
    assert!(matches!(
        TabularQualModel::read_path(&directory),
        Err(ReadError::Io(_))
    ));
}

/// A path that no other test and no other process uses.
pub(super) fn tempfile(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("io-tabular-qual-{}-{name}", std::process::id()))
}

#[test]
fn the_order_of_other_sheets_does_not_matter() {
    let transitions = ("Transitions.csv", "Target,Rule\n");
    let (a, b) = (("a.csv", "1\n"), ("b.csv", "2\n"));
    let species = ("Species.csv", SPECIES);
    let model = read(&[species, transitions, a, b]).into_value();
    assert_eq!(read(&[b, a, species, transitions]).value(), &model);
    let mut other = model.clone();
    let sheet = other.remove_other_sheet(0).expect("there are two sheets");
    other.add_other_sheet(sheet).expect("the name is not used");
    assert_eq!(other, model);
}

#[test]
fn columns_are_numbered_from_one() {
    let species = ("Species.csv", "Species_ID,Notes0,Notes1\nA,x,y\n");
    let parsed = read(&[species, ("Transitions.csv", "Target,Rule\n")]);
    assert_eq!(parsed.warnings()[0].code(), "unknown-column");
    let notes: Vec<_> = parsed.value().species()[0].notes().collect();
    assert_eq!(notes, ["y"]);
}

#[test]
fn all_columns_are_read_in_any_order() {
    let species = "Comments,MaxLevel,Lab,InitialLevel,Constant,Type,Compartment,Notes,Notes3,\
                   Identifier,Relation2,Identifier2,Relation4,Name,Species_ID\n\
                   c, 02 ,L1,1,yes,OUTPUT,cell,n1,n3,\"a:1, a:2,\",hasPart,b:1,is,Protein A,A\n";
    let transitions = "Rule,Level,Transition_ID,Name,Target,Notes2,Relation,Identifier,Comments,Lab\n\
                       A,,t1,first,A,n,is,c:1,d,\n";
    let interactions =
        "Source,Target,Sign,Identifier7,Comments\n\"\"\"Protein A\"\"\",A,Dual,d:1,e\n";
    let parsed = read(&[
        ("Species.csv", species),
        ("Transitions.csv", transitions),
        ("Interactions.csv", interactions),
    ]);
    let codes: Vec<_> = parsed
        .warnings()
        .iter()
        .map(|warning| warning.code())
        .collect();
    assert_eq!(codes, ["unknown-column", "unknown-column"]);
    let model = parsed.value();

    let species = &model.species()[0];
    assert_eq!(
        (species.id(), species.name()),
        (Some("A"), Some("Protein A"))
    );
    assert_eq!(species.compartment(), Some("cell"));
    assert_eq!(species.species_type(), Some(SpeciesType::Output));
    assert_eq!(species.constant(), Some(true));
    assert_eq!(
        (species.initial_level(), species.max_level()),
        (Some(1), Some(2))
    );
    assert_eq!(species.notes().collect::<Vec<_>>(), ["n1", "n3"]);
    assert_eq!(species.comments(), Some("c"));
    assert_eq!(species.other_cells().collect::<Vec<_>>(), [("Lab", "L1")]);
    let annotations = species.annotations();
    let annotations: Vec<_> = annotations
        .iter()
        .map(|a| (a.relation(), a.identifier()))
        .collect();
    assert_eq!(
        annotations,
        [("is", "a:1"), ("is", "a:2"), ("hasPart", "b:1")]
    );

    let transition = &model.transitions()[0];
    assert_eq!(
        (transition.id(), transition.name()),
        (Some("t1"), Some("first"))
    );
    assert_eq!((transition.target(), transition.level()), ("A", 1));
    assert_eq!(transition.annotations()[0].relation(), "is");
    assert_eq!(transition.notes().collect::<Vec<_>>(), ["n"]);
    assert_eq!(transition.comments(), Some("d"));

    let interaction = &model.interactions()[0];
    assert_eq!(
        (interaction.source(), interaction.target()),
        ("Protein A", "A")
    );
    assert_eq!(interaction.sign(), Some(Sign::Dual));
    assert_eq!(interaction.annotations()[0].relation(), "isDescribedBy");
}

#[test]
fn the_written_columns_have_the_order_of_the_format() {
    let model = read_transitions(
        "Zed,Rule,Identifier10,Relation2,Alpha,Target\n1,A,x:10,is,2,\"\"\"NF-kB\"\"\"\n",
    );
    let expected = "Transitions_ID,Name,Target,Level,Rule,Relation1,Identifier1,Relation2,\
                    Identifier10,Notes1,Comments,Alpha,Zed\n\
                    ,,\"\"\"NF-kB\"\"\",,A,,,is,x:10,,,2,1\n";
    assert_eq!(model.write_parts()[2].1, expected);
}

#[test]
fn update_functions_have_the_terms_of_one_species() {
    let model = read_transitions(
        "Target,Level,Rule\nA,1,B\nB,,A\n\"\"\"Protein A\"\"\",3,!B\nA,1,!A\nA,2,A\n",
    );
    let functions: Vec<_> = model.update_functions().collect();
    let targets: Vec<_> = functions
        .iter()
        .map(|function| function.target().id())
        .collect();
    assert_eq!(targets, [Some("A"), Some("B")]);
    let terms = |index: usize| -> Vec<(u32, String)> {
        let terms = functions[index].terms().iter();
        let print = |rule| crate::dialect().print_expression(rule);
        terms
            .map(|term| (term.level(), print(term.rule())))
            .collect()
    };
    let expected = [(3, "!B"), (2, "A"), (1, "B"), (1, "!A")];
    assert_eq!(
        terms(0),
        expected.map(|(level, rule)| (level, rule.to_owned()))
    );
    assert_eq!(terms(1), [(1, "A".to_owned())]);
}

#[test]
fn a_reference_is_an_id_before_it_is_a_name() {
    let parsed = read(&[
        ("Species.csv", "Species_ID,Name\nx,B\nB,G\ny,G\nz,G\nG_2,\n"),
        ("Transitions.csv", "Target,Rule\nG_1,G & B\n"),
    ]);
    let codes: Vec<_> = parsed
        .warnings()
        .iter()
        .map(|warning| warning.code())
        .collect();
    assert_eq!(codes, ["duplicate-name", "duplicate-name"]);
    let model = parsed.value();
    let find = |name| model.find_species(name).and_then(|species| species.id());
    assert_eq!(find("B"), Some("B"));
    assert_eq!(find("G"), Some("B"));
    assert_eq!(find("G_1"), Some("y"));
    assert_eq!(find("G_2"), Some("G_2"));
    assert_eq!(find("G_3"), None);
    let constants: Vec<_> = model
        .constants()
        .filter_map(|species| species.id())
        .collect();
    assert_eq!(constants, ["x", "B", "z", "G_2"]);
}

#[test]
fn csv_files_can_have_quotes_and_any_line_ends() {
    let model = read(&[
        (
            "Species.csv",
            "\u{feff}Species_ID,Name,Notes1\r\nA,\"x, \"\"y\"\"\",\"1\n2\"\r\rB,5\" ,\"q\"r",
        ),
        ("Transitions.csv", "Target,Rule\r\n,\r\n"),
    ])
    .into_value();
    let [a, b] = model.species() else {
        panic!("expected two species, found {:?}", model.species());
    };
    assert_eq!(a.name(), Some("x, \"y\""));
    assert_eq!(a.notes().collect::<Vec<_>>(), ["1\n2"]);
    assert_eq!(b.name(), Some("5\""));
    assert_eq!(b.notes().collect::<Vec<_>>(), ["qr"]);
}

#[test]
fn fields_that_are_not_defined_are_kept() {
    let parsed = read(&[
        ("Species.csv", "Species_ID\n"),
        ("Transitions.csv", "Target,Rule\n"),
        (
            "Model.csv",
            "Notes,n\nLab,L\nModel_ID,first\nModel_ID,last\nVersion\n,lost\nName,N,lost\n",
        ),
    ]);
    let info = parsed.value().info();
    let expected = [
        ("Model_ID", "last"),
        ("Name", "N"),
        ("Notes1", "n"),
        ("Lab", "L"),
    ];
    assert_eq!(info.fields().collect::<Vec<_>>(), expected);
    assert_eq!(info.other_fields().collect::<Vec<_>>(), [("Lab", "L")]);
    let codes: Vec<_> = parsed
        .warnings()
        .iter()
        .map(|warning| warning.code())
        .collect();
    let expected = [
        "unknown-field",
        "duplicate-field",
        "unnamed-column",
        "unnamed-column",
    ];
    assert_eq!(codes, expected);
}

#[test]
fn large_models_are_read_quickly() {
    let mut species = "Species_ID,Name\n".to_owned();
    let mut transitions = "Target,Rule\n".to_owned();
    let count = 20_000;
    for index in 0..count {
        species.push_str(&format!("s{index},same name\n"));
        transitions.push_str(&format!("s{index},s{}\n", (index + 1) % count));
    }
    let model = read(&[("Species.csv", &species), ("Transitions.csv", &transitions)]).into_value();
    assert_eq!(model.update_functions().count(), count);
    let last = model.find_species(&format!("same name_{}", count - 1));
    assert_eq!(last, model.species().last());

    // A rule with many problems and many operands.
    let names = vec!["C"; 50_000].join(" & ");
    let parts = [
        ("Species.csv", "Species_ID\nA\n"),
        ("Transitions.csv", &format!("Target,Rule\nA,{names}\n")),
    ];
    let error = TabularQualModel::read_parts(parts).expect_err("`C` is not a species");
    assert_eq!(error.diagnostics().len(), 50_000);
}
