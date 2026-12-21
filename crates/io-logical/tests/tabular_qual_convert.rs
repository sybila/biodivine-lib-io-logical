//! The TabularQual converter: the Cro example through the full pair, the annotation round trip
//! TabularQual → SBML → TabularQual, and the mapping choices the module documentation makes.

#![cfg(feature = "tabular-qual")]

use std::collections::HashMap;

use biodivine_lib_io_logical::{
    ComparisonOperator, Condition, ConversionOptions, Dynamics, Level, LogicalModel, Term,
    UpdateFunction, Variable, VariableName, tabular_qual,
};
use biodivine_lib_io_tabular_qual::{TabularQualModel, print_rule};

/// The Cro example of the specification: three rows for one multi-valued species whose
/// conditions overlap (all three hold at CI = 0). The grammar document defines the model by
/// `3: !CI`, `2: !CI:2`, `1: !CI:3` — the same conditions as the SBML-qual spelling
/// `CI < 1`, `CI < 2`, `CI < 3`.
const CRO: &str = "\
=== Species.csv
Species_ID,Name,MaxLevel
CI,CI,3
Cro,Cro,3
C,C,2

=== Transitions.csv
Transitions_ID,Target,Level,Rule
tr_Cro_1,Cro,1,!CI:3
tr_Cro_2,Cro,2,!CI:2
tr_Cro_3,Cro,3,!CI
tr_CI,CI,1,Cro < 1
tr_C,C,2,CI >= 2 | Cro >= 1
";

fn parse(text: &str) -> TabularQualModel {
    TabularQualModel::parse(text)
        .expect("a valid model")
        .into_value()
}

fn name(text: &str) -> VariableName {
    VariableName::new(text).unwrap()
}

/// The level a species takes in one state, from the update function of the read-back model:
/// the first term whose condition holds wins, and the default level is 0.
fn selected_level(model: &LogicalModel, species: &str, levels: &HashMap<String, u32>) -> u32 {
    let variable = model.find_variable(&name(species)).expect("the species");
    let UpdateFunction::Specified {
        terms,
        default_level,
    } = variable.update_function()
    else {
        panic!("{species} has no update function");
    };
    for term in terms {
        if holds(term.condition(), levels) {
            return term.level().value();
        }
    }
    default_level.value()
}

fn holds(condition: &Condition, levels: &HashMap<String, u32>) -> bool {
    match condition {
        Condition::True => true,
        Condition::False => false,
        Condition::Comparison {
            variable,
            operator,
            level,
        } => {
            let value = levels.get(variable.as_str()).copied().unwrap_or(0);
            match operator {
                ComparisonOperator::Less => value < level.value(),
                ComparisonOperator::LessOrEqual => value <= level.value(),
                ComparisonOperator::Equal => value == level.value(),
                ComparisonOperator::GreaterOrEqual => value >= level.value(),
                ComparisonOperator::Greater => value > level.value(),
            }
        }
        Condition::And(conditions) => conditions.iter().all(|c| holds(c, levels)),
        Condition::Or(conditions) => conditions.iter().any(|c| holds(c, levels)),
        Condition::Not(condition) => !holds(condition, levels),
        Condition::Call { .. } => panic!("the fixture has no calls"),
    }
}

/// The rule text of every row of one target, in the order of the sheet.
fn rules_of(model: &TabularQualModel, target: &str) -> Vec<String> {
    model
        .transitions_sheet()
        .expect("the Transitions sheet")
        .entries()
        .iter()
        .filter(|row| row.target() == target)
        .map(|row| print_rule(row.rule()))
        .collect()
}

/// Acceptance: the Cro example converts through the full pair to disjoint terms giving the
/// levels 3, 2, 1, 0 at CI = 0, 1, 2, 3 — the numbers of the disjointness test of the common
/// model — and the rule texts are the disjointed ones.
#[test]
fn the_cro_example_converts_to_disjoint_terms_giving_levels_3_2_1_0() {
    let source = parse(CRO);

    // Reading keeps the overlapping terms: the overlap is the format's own example, and the
    // first match wins unambiguously. The only thing the common model has no place for is the
    // ids of the rows.
    let read = tabular_qual::to_logical(&source).expect("the model reads");
    assert!(
        read.report()
            .entries()
            .iter()
            .all(|entry| entry.code() == "transition-id-dropped"),
        "{:?}",
        read.report()
    );
    let cro = read
        .value()
        .find_variable(&name("Cro"))
        .expect("Cro")
        .update_function()
        .terms()
        .expect("the terms")
        .to_vec();
    assert_eq!(
        cro.iter().map(|t| t.level().value()).collect::<Vec<_>>(),
        [3, 2, 1]
    );

    // The export makes the terms disjoint and reports the one variable it rewrote.
    let conversion =
        tabular_qual::from_logical(read.value(), &ConversionOptions::default()).expect("writes");
    let rewritten: Vec<_> = conversion
        .report()
        .entries()
        .iter()
        .filter(|entry| entry.code() == "terms-made-disjoint")
        .collect();
    assert_eq!(rewritten.len(), 1, "{:?}", conversion.report());
    assert_eq!(
        rewritten[0].variable().map(VariableName::as_str),
        Some("Cro"),
        "{:?}",
        rewritten[0]
    );

    // The written model: the disjointed rules of Cro, and the rules of the other species
    // byte-identical to what the source printed (they were already disjoint).
    let written = conversion.value();
    let cro_rules = rules_of(written, "Cro");
    assert_eq!(cro_rules.len(), 3);
    assert_eq!(
        cro_rules,
        [
            "!CI".to_string(),
            "!CI >= 2 & !!CI".to_string(),
            "!CI >= 3 & !!CI & !!CI >= 2".to_string(),
        ],
        "the disjointed rules of Cro"
    );
    assert_eq!(rules_of(written, "CI"), ["Cro < 1".to_string()]);
    assert_eq!(rules_of(written, "C"), ["CI >= 2 | Cro".to_string()]);

    // The levels every state selects: 3, 2, 1, 0 at CI = 0, 1, 2, 3 — the numbers of the
    // disjointness test of the common model, wired through the full converter.
    let back = tabular_qual::to_logical(written).expect("the written model reads");
    for (ci, expected) in [(0, 3), (1, 2), (2, 1), (3, 0)] {
        let mut levels = HashMap::new();
        levels.insert("CI".to_string(), ci);
        assert_eq!(
            selected_level(back.value(), "Cro", &levels),
            expected,
            "CI = {ci}"
        );
    }

    // The written model obeys the format's own law: printing and parsing are inverse.
    let printed = written.to_string();
    assert_eq!(parse(&printed), *written);
}

/// Acceptance: the annotations survive TabularQual → SBML → TabularQual. The fixture carries
/// species annotations (compact identifiers and qualifiers), a transition annotation, an
/// interaction, and a Model sheet with source, publication, taxon, biological process, two
/// creators and the two dates; the SBML document in between must hold the identifiers.org URLs
/// and the RDF of the vocabulary, and everything must come back.
#[cfg(feature = "sbml")]
#[test]
fn the_annotations_survive_tabular_qual_sbml_tabular_qual() {
    let source = parse(
        "\
=== Model.csv
Model_source,https://www.ebi.ac.uk/biomodels/BIOMD0000000001
Publication,\"pubmed:12345, DOI:10.1000/x17\"
Taxon,ncbitaxon:9606
Biological_process,go:0008150
Created,2020-01-02T03:04:05Z
Modified,2021-06-07T08:09:10Z
Creator1,\"Pastva, Samuel, \"\"Inria\"\", sam@example.org\"
Creator2,\"Niarakis, Anna\"
Notes1,a note about the model

=== Species.csv
Species_ID,Name,Relation1,Identifier1,Relation2,Identifier2,MaxLevel,Notes1
CI,CI,is,uniprot:P02549,hasVersion,chebi:35305,3,CI repressor protein
Cro,Cro,isDescribedBy,pubmed:12208841,,,3

=== Transitions.csv
Transitions_ID,Target,Level,Rule,Relation1,Identifier1,Notes1
tr_Cro_1,Cro,3,!CI:3,isDescribedBy,pubmed:9660950,a transition note
tr_Cro_2,Cro,2,!CI:2
tr_Cro_3,Cro,1,!CI:3

=== Interactions.csv
Target,Source,Sign
Cro,CI,positive
",
    );

    // TabularQual → the common model.
    let logical = tabular_qual::to_logical(&source)
        .expect("the model reads")
        .into_value();
    let ci = logical.find_variable(&name("CI")).expect("CI");
    let qualifiers: Vec<_> = ci
        .annotations()
        .qualifiers()
        .iter()
        .map(|a| (a.qualifier().to_owned(), a.resource().to_owned()))
        .collect();
    assert_eq!(
        qualifiers,
        [
            ("is".to_owned(), "uniprot:P02549".to_owned()),
            ("hasVersion".to_owned(), "chebi:35305".to_owned()),
        ]
    );
    assert_eq!(ci.annotations().notes(), ["CI repressor protein"]);
    // The transition annotation joined the annotations of the variable it targets.
    let cro = logical.find_variable(&name("Cro")).expect("Cro");
    assert!(
        cro.annotations()
            .qualifiers()
            .iter()
            .any(|a| a.qualifier() == "isDescribedBy" && a.resource() == "pubmed:9660950")
    );
    // The model-level annotations: the fields, the creators and the dates.
    assert!(
        logical
            .annotations()
            .qualifiers()
            .iter()
            .any(|a| a.qualifier() == "is"
                && a.resource() == "https://www.ebi.ac.uk/biomodels/BIOMD0000000001")
    );
    assert!(
        logical
            .annotations()
            .qualifiers()
            .iter()
            .any(|a| a.qualifier() == "isDescribedBy" && a.resource() == "pubmed:12345")
    );
    assert!(
        logical
            .annotations()
            .qualifiers()
            .iter()
            .any(|a| a.qualifier() == "isDescribedBy" && a.resource() == "DOI:10.1000/x17")
    );
    assert!(
        logical
            .annotations()
            .qualifiers()
            .iter()
            .any(|a| a.qualifier() == "hasTaxon" && a.resource() == "ncbitaxon:9606")
    );
    assert!(
        logical
            .annotations()
            .qualifiers()
            .iter()
            .any(|a| a.qualifier() == "isVersionOf" && a.resource() == "go:0008150")
    );
    assert_eq!(logical.annotations().creators().len(), 2);
    assert_eq!(logical.annotations().creators()[0].family(), Some("Pastva"));
    assert_eq!(logical.annotations().creators()[0].given(), Some("Samuel"));
    assert_eq!(
        logical.annotations().creators()[0].organization(),
        Some("Inria")
    );
    assert_eq!(
        logical.annotations().creators()[0].email(),
        Some("sam@example.org")
    );
    assert_eq!(
        logical.annotations().creators()[1].family(),
        Some("Niarakis")
    );
    assert_eq!(
        logical.annotations().created(),
        Some("2020-01-02T03:04:05Z")
    );
    assert_eq!(
        logical.annotations().modified(),
        Some("2021-06-07T08:09:10Z")
    );
    assert_eq!(logical.annotations().notes(), ["a note about the model"]);

    // The common model → SBML. The raw document must carry the RDF: the identifiers.org URLs,
    // the qualifier elements, the vCard creators and the dcterms dates, with the metaid of the
    // element as the subject.
    let document =
        biodivine_lib_io_logical::sbml::from_logical(&logical, &ConversionOptions::default())
            .expect("the model writes")
            .into_value();
    let xml = document.to_xml_string().expect("well-formed");
    assert!(
        xml.contains("https://identifiers.org/uniprot:P02549"),
        "the species resource is an identifiers.org URL"
    );
    assert!(xml.contains("https://identifiers.org/chebi:35305"));
    assert!(xml.contains("bqbiol:hasVersion"));
    assert!(xml.contains("bqmodel:isDescribedBy"));
    assert!(xml.contains("dcterms:creator"));
    assert!(xml.contains(">Pastva</vCard:Family>"));
    assert!(xml.contains("dcterms:created"));
    assert!(xml.contains("2020-01-02T03:04:05Z"));
    assert!(xml.contains("rdf:about=\"#metaid_"));
    // The document is a valid SBML-qual document.
    document.validate().expect("the document validates");

    // SBML → the common model: the URLs come back as the compact identifiers they were written
    // from, the creators and the dates as people and dates.
    let read = biodivine_lib_io_logical::sbml::to_logical(&document)
        .expect("the document reads")
        .into_value();
    let ci = read.find_variable(&name("CI")).expect("CI");
    let qualifiers: Vec<_> = ci
        .annotations()
        .qualifiers()
        .iter()
        .map(|a| (a.qualifier().to_owned(), a.resource().to_owned()))
        .collect();
    assert_eq!(
        qualifiers,
        [
            ("is".to_owned(), "uniprot:P02549".to_owned()),
            ("hasVersion".to_owned(), "chebi:35305".to_owned()),
        ],
        "the identifiers came back as the compact identifiers"
    );
    assert_eq!(read.annotations().creators().len(), 2);
    assert_eq!(read.annotations().creators()[0].family(), Some("Pastva"));
    assert_eq!(read.annotations().created(), Some("2020-01-02T03:04:05Z"));
    assert_eq!(read.annotations().modified(), Some("2021-06-07T08:09:10Z"));

    // The common model → TabularQual: everything is back where the format keeps it.
    let written = tabular_qual::from_logical(&read, &ConversionOptions::default()).expect("writes");
    let ci = written
        .value()
        .species_sheet()
        .expect("the Species sheet")
        .find("CI")
        .expect("CI");
    let pairs: Vec<_> = ci
        .annotations()
        .iter()
        .map(|a| (a.relation().to_owned(), a.identifier().to_owned()))
        .collect();
    assert_eq!(
        pairs,
        [
            ("is".to_owned(), "uniprot:P02549".to_owned()),
            ("hasVersion".to_owned(), "chebi:35305".to_owned()),
        ]
    );
    assert_eq!(ci.notes(), ["CI repressor protein"]);
    let model_sheet = written.value().model_sheet().expect("the Model sheet");
    assert_eq!(
        model_sheet.source(),
        Some("https://www.ebi.ac.uk/biomodels/BIOMD0000000001")
    );
    assert_eq!(
        model_sheet.field("Publication"),
        Some("pubmed:12345, DOI:10.1000/x17")
    );
    assert_eq!(model_sheet.taxon(), Some("ncbitaxon:9606"));
    assert_eq!(model_sheet.biological_process(), Some("go:0008150"));
    assert_eq!(model_sheet.created(), Some("2020-01-02T03:04:05Z"));
    assert_eq!(model_sheet.modified(), Some("2021-06-07T08:09:10Z"));
    let creators: Vec<_> = model_sheet.creators().collect();
    assert_eq!(creators.len(), 2);
    assert_eq!(
        creators[0], "Pastva, Samuel, \"Inria\", sam@example.org",
        "the creator cell keeps the format of the specification"
    );
    assert_eq!(creators[1], "Niarakis, Anna");
    assert_eq!(
        model_sheet.notes().collect::<Vec<_>>(),
        ["a note about the model"]
    );
    // The interaction came back as a regulation and as an interaction row.
    let interactions = written.value().interactions_sheet().expect("interactions");
    assert_eq!(interactions.entries().len(), 1);
    assert_eq!(interactions.entries()[0].target(), "Cro");
    assert_eq!(interactions.entries()[0].source(), "CI");
    assert_eq!(interactions.entries()[0].sign(), Some("positive"));
}

/// A Boolean model round-trips: the variables, the levels, the rules and the report of what the
/// format cannot hold.
#[test]
fn a_boolean_model_round_trips() {
    let source = parse(
        "\
=== Species.csv
Species_ID,Name,Compartment,Type,Constant,InitialLevel,MaxLevel,Notes1
A,RELA,cytosol,Internal,False,0,1,note on A
B,NFKB1,cytosol,Internal,False,0,1,
C,NFKB1RELA,cytosol,Internal,False,0,1,
D,IKB,cytosol,Internal,False,0,1,

=== Transitions.csv
Transitions_ID,Name,Target,Level,Rule
tr_A,A activation,A,1,B | (D & !C)
tr_B,B expression,B,1,A
tr_C,C complex,C,1,A & B
tr_D,D inactive,D,1,TRUE
",
    );
    let read = tabular_qual::to_logical(&source).expect("reads");
    // What the format says and the common model has no place for is reported.
    let codes: Vec<_> = read
        .report()
        .entries()
        .iter()
        .map(|entry| entry.code())
        .collect();
    assert!(codes.contains(&"compartment-dropped"), "{codes:?}");
    assert!(codes.contains(&"species-type-dropped"), "{codes:?}");
    assert!(codes.contains(&"transition-id-dropped"), "{codes:?}");
    assert!(!codes.contains(&"comments-dropped"), "{codes:?}");

    let logical = read.into_value();
    assert_eq!(logical.variables().len(), 4);
    assert_eq!(
        logical
            .variables()
            .iter()
            .map(|v| v.identifier().as_str())
            .collect::<Vec<_>>(),
        ["A", "B", "C", "D"]
    );
    assert_eq!(
        logical.find_variable(&name("A")).unwrap().display_name(),
        Some("RELA"),
    );

    let written =
        tabular_qual::from_logical(&logical, &ConversionOptions::default()).expect("writes");
    // The rules come back with the same meaning; the model itself reads back equal.
    let back = tabular_qual::to_logical(written.value()).expect("reads back");
    assert_eq!(back.value(), &logical);
    // The written model obeys the format's own law.
    let printed = written.value().to_string();
    assert_eq!(parse(&printed), *written.value());
    // `TRUE` is the constant it means: D is always at level 1.
    let d = back
        .value()
        .find_variable(&name("D"))
        .unwrap()
        .update_function()
        .terms()
        .unwrap();
    assert!(matches!(d[0].condition(), Condition::True));
}

/// A name the spreadsheet identifier shape does not allow goes to the `Name` column, quoted
/// where it is used; the identifier needs no renaming.
#[test]
fn a_name_outside_the_spreadsheet_shape_needs_no_renaming() {
    let a = name("a b");
    let b = name("NFκB complex");
    let mut model = LogicalModel::new();
    model.add_variable(Variable::new(a.clone())).unwrap();
    let mut b_variable = Variable::new(b.clone());
    b_variable
        .set_update_function(UpdateFunction::Specified {
            terms: vec![Term::new(
                Level::new(1),
                Condition::comparison(a.clone(), ComparisonOperator::GreaterOrEqual, Level::new(1)),
            )],
            default_level: Level::new(0),
        })
        .unwrap();
    model.add_variable(b_variable).unwrap();

    let written =
        tabular_qual::from_logical(&model, &ConversionOptions::default()).expect("writes");
    let sheet = written.value().species_sheet().expect("the Species sheet");
    // The identifier that is not a spreadsheet identifier is the Name of the species.
    assert!(sheet.find_by_name("a b").is_some());
    assert!(sheet.find_by_name("NFκB complex").is_some());
    // The rule quotes the name it cannot write unquoted.
    let rule = print_rule(
        written
            .value()
            .transitions_sheet()
            .expect("the Transitions sheet")
            .entries()[0]
            .rule(),
    );
    assert_eq!(rule, "\"a b\"");
    // And the model reads back as it was written.
    let back = tabular_qual::to_logical(written.value()).expect("reads back");
    assert_eq!(back.value(), &model);
}

/// The default level of the format is 0: another default is refused, and the dynamics options
/// express it as a term with the constant condition TRUE.
#[test]
fn a_default_level_above_zero_is_refused_or_expressed_as_a_term() {
    let x = name("x");
    let y = name("y");
    let mut model = LogicalModel::new();
    model.add_variable(Variable::new(x.clone())).unwrap();
    let mut y_variable = Variable::new(y.clone());
    y_variable.set_max_level(Level::new(2)).unwrap();
    y_variable
        .set_update_function(UpdateFunction::Specified {
            terms: vec![Term::new(
                Level::new(2),
                Condition::comparison(x, ComparisonOperator::GreaterOrEqual, Level::new(1)),
            )],
            default_level: Level::new(1),
        })
        .unwrap();
    model.add_variable(y_variable).unwrap();

    let error = tabular_qual::from_logical(&model, &ConversionOptions::default())
        .expect_err("the default level is not expressible");
    assert!(
        error
            .entries()
            .iter()
            .any(|entry| entry.code() == "default-level-not-expressible"),
        "{error}"
    );

    let options = ConversionOptions::default().with_dynamics(Dynamics::Allow);
    let written = tabular_qual::from_logical(&model, &options).expect("writes");
    assert!(
        written
            .report()
            .entries()
            .iter()
            .any(|entry| entry.code() == "default-level-expressed-as-term")
    );
    // The written model selects the same level in every state.
    let back = tabular_qual::to_logical(written.value()).expect("reads back");
    for (level_x, expected) in [(0, 1), (1, 2)] {
        let mut levels = HashMap::new();
        levels.insert("x".to_string(), level_x);
        assert_eq!(selected_level(back.value(), "y", &levels), expected);
    }
}

/// The rows of one target are read back by descending level: a model whose terms are in another
/// order is refused, and the dynamics options sort the rows and report it.
#[test]
fn terms_out_of_order_are_refused_or_reordered() {
    let x = name("x");
    let y = name("y");
    let mut model = LogicalModel::new();
    model.add_variable(Variable::new(x.clone())).unwrap();
    let mut y_variable = Variable::new(y.clone());
    y_variable.set_max_level(Level::new(2)).unwrap();
    // The terms overlap (both hold at x = 1), so their order decides the level.
    y_variable
        .set_update_function(UpdateFunction::Specified {
            terms: vec![
                Term::new(
                    Level::new(1),
                    Condition::comparison(
                        x.clone(),
                        ComparisonOperator::GreaterOrEqual,
                        Level::new(1),
                    ),
                ),
                Term::new(
                    Level::new(2),
                    Condition::comparison(x, ComparisonOperator::GreaterOrEqual, Level::new(1)),
                ),
            ],
            default_level: Level::new(0),
        })
        .unwrap();
    model.add_variable(y_variable).unwrap();

    let error = tabular_qual::from_logical(&model, &ConversionOptions::default())
        .expect_err("the order decides the level");
    assert!(
        error
            .entries()
            .iter()
            .any(|entry| entry.code() == "terms-not-ordered"),
        "{error}"
    );

    let options = ConversionOptions::default().with_dynamics(Dynamics::Allow);
    let written = tabular_qual::from_logical(&model, &options).expect("writes");
    assert!(
        written
            .report()
            .entries()
            .iter()
            .any(|entry| entry.code() == "terms-reordered")
    );
    let back = tabular_qual::to_logical(written.value()).expect("reads back");
    // The disjoint rewrite runs before the sort and turns the second term's condition into the
    // contradiction, so the sort changed nothing a state can see: the written model selects the
    // level the original first-match order selected - level 1 where x >= 1, level 0 elsewhere.
    for (level_x, expected) in [(0, 0), (1, 1)] {
        let mut levels = HashMap::new();
        levels.insert("x".to_string(), level_x);
        assert_eq!(selected_level(back.value(), "y", &levels), expected);
    }
}

/// `^` and `!=` have no operator in the common condition; both are expanded into the Boolean
/// structure they mean and reported.
#[test]
fn xor_and_not_equal_are_expanded_and_reported() {
    let source = parse(
        "\
=== Species.csv
Species_ID,Name
A,A
B,B
X,X
Y,Y

=== Transitions.csv
Target,Level,Rule
X,1,A ^ B
Y,1,A != 1
",
    );
    let read = tabular_qual::to_logical(&source).expect("reads");
    let expanded: Vec<_> = read
        .report()
        .entries()
        .iter()
        .filter(|entry| entry.code() == "operator-expanded")
        .collect();
    assert_eq!(expanded.len(), 2, "{:?}", read.report());

    // The expansion of `A ^ B` is `(A & !B) | (!A & B)`: true exactly when the two differ.
    let x = read
        .value()
        .find_variable(&name("X"))
        .unwrap()
        .update_function()
        .terms()
        .unwrap()
        .to_vec();
    assert_eq!(x.len(), 1);
    for level_a in [0, 1] {
        for level_b in [0, 1] {
            let mut levels = HashMap::new();
            levels.insert("A".to_string(), level_a);
            levels.insert("B".to_string(), level_b);
            assert_eq!(
                holds(x[0].condition(), &levels),
                level_a != level_b,
                "A = {level_a}, B = {level_b}"
            );
        }
    }
    // The expansion of `A != 1` is `!(A >= 1)`: true exactly when A is 0.
    let y = read
        .value()
        .find_variable(&name("Y"))
        .unwrap()
        .update_function()
        .terms()
        .unwrap()
        .to_vec();
    assert_eq!(y.len(), 1);
    for level_a in [0, 1] {
        let mut levels = HashMap::new();
        levels.insert("A".to_string(), level_a);
        assert_eq!(holds(y[0].condition(), &levels), level_a == 0);
    }
}

/// A chain of a hundred thousand operators goes through the whole converter without touching
/// the stack depth.
#[test]
fn a_deep_chain_goes_through_the_converter() {
    let mut rule = String::from("A");
    for _ in 0..100_000 {
        rule.push_str(" | A");
    }
    let source = parse(&format!(
        "=== Species.csv\nSpecies_ID,Name\nA,A\nX,X\n\n=== Transitions.csv\nTarget,Level,Rule\nX,1,{rule}\n"
    ));
    let read = tabular_qual::to_logical(&source).expect("reads");
    let written =
        tabular_qual::from_logical(read.value(), &ConversionOptions::default()).expect("writes");
    let back = tabular_qual::to_logical(written.value()).expect("reads back");
    assert_eq!(back.value(), read.value());
}

/// A function whose terms cannot hold — what a model with a constant rate derives, and what the
/// BMA reading gives for a formula that is always 0 — selects its default level 0 in every
/// state. A species with no row at all would be read back as an input, a different function, so
/// the converter writes one row whose rule never holds and reports it.
#[test]
fn a_constant_function_survives_the_round_trip() {
    let a = name("a");
    let b = name("b");
    let mut model = LogicalModel::new();
    model.add_variable(Variable::new(a.clone())).unwrap();
    model.add_variable(Variable::new(b.clone())).unwrap();
    model
        .set_update_function(
            &b,
            UpdateFunction::Specified {
                terms: vec![],
                default_level: Level::new(0),
            },
        )
        .unwrap();

    let written =
        tabular_qual::from_logical(&model, &ConversionOptions::default()).expect("writes");
    let codes: Vec<_> = written
        .report()
        .entries()
        .iter()
        .map(|entry| entry.code())
        .collect();
    assert!(
        codes.contains(&"constant-function-expressed-as-false-row"),
        "{codes:?}"
    );

    let back = tabular_qual::to_logical(written.value()).expect("reads back");
    let b_variable = back.value().find_variable(&b).unwrap();
    assert!(
        !back.value().is_input(b_variable.identifier()),
        "the constant stayed a function"
    );
    let UpdateFunction::Specified {
        terms,
        default_level,
    } = b_variable.update_function()
    else {
        panic!("b keeps a function");
    };
    assert_eq!(default_level.value(), 0);
    // Every term of the read-back function never holds, so the function selects the default.
    assert!(!terms.is_empty());
    // In every state the function selects level 0: the only term never holds.
    for level_a in [0, 1] {
        let mut levels = HashMap::new();
        levels.insert("a".to_string(), level_a);
        assert_eq!(selected_level(back.value(), "b", &levels), 0);
    }
    // The written model obeys the format's own law.
    let printed = written.value().to_string();
    assert_eq!(parse(&printed), *written.value());
}
