use super::{Part, SPECIES};
use crate::TabularQualModel;

/// The codes and positions of all problems and warnings of a model that is not valid.
fn problems(parts: &[Part]) -> Vec<String> {
    let error =
        TabularQualModel::read_parts(parts.iter().copied()).expect_err("the model is not valid");
    let diagnostics = error.diagnostics().iter();
    diagnostics
        .map(|problem| format!("{} {}", problem.code(), problem.position()))
        .collect()
}

#[test]
fn problems_in_a_rule_have_an_exact_position() {
    let cases = [
        ("A,A & C", vec!["unknown-species 2:7"]),
        (
            "A,C | !D",
            vec!["unknown-species 2:3", "unknown-species 2:8"],
        ),
        ("C,", vec!["unknown-species 2:1", "missing-rule 2:1"]),
        // The quotes of the CSV file are included in the position.
        (
            "A,\" \"\"NF-kB\"\" & \"\"x\"\"\"",
            vec!["unknown-species 2:17"],
        ),
        ("A,\"A &\n C\"", vec!["unknown-species 3:2"]),
        ("A,\"A\n&\"", vec!["unexpected-end-of-input 3:2"]),
        ("A,A B", vec!["unexpected-token 2:5"]),
        (
            "A,A $ B #",
            vec!["unexpected-character 2:5", "unexpected-character 2:9"],
        ),
        ("A,A(B)", vec!["unexpected-token 2:4"]),
        ("A,(A", vec!["expected-closing-parenthesis 2:3"]),
        ("A,\"\"\"\"\"\"", vec!["invalid-quoted-identifier 2:4"]),
        // Comparisons.
        ("A,A >= B", vec!["invalid-comparison 2:3"]),
        ("A,B & 2 <= A", vec!["invalid-comparison 2:7"]),
        ("A,A = TRUE", vec!["invalid-comparison 2:3"]),
        ("A,A >= 4294967296", vec!["invalid-comparison 2:3"]),
        ("A,(!A) >= 1", vec!["invalid-comparison 2:5"]),
        ("A,A >= 1 >= 1", vec!["non-associative-operator 2:10"]),
        ("A,A:", vec!["unexpected-end-of-input 2:5"]),
        ("A,A | 4294967296", vec!["invalid-constant 2:7"]),
    ];
    for (row, expected) in cases {
        let transitions = format!("Target,Rule\n{row}\n");
        let parts = [("Species.csv", SPECIES), ("Transitions.csv", &transitions)];
        assert_eq!(problems(&parts), expected, "{row}");
    }
}

#[test]
fn a_rule_has_a_maximum_depth() {
    let rule = format!("{}A", "!".repeat(100_000));
    let transitions = format!("Target,Rule\nA,{rule}\n");
    let parts = [("Species.csv", SPECIES), ("Transitions.csv", &transitions)];
    assert!(problems(&parts)[0].starts_with("expression-too-deep"));
}

#[test]
fn problems_in_cells_and_columns_are_reported() {
    let transitions = "Target,Rule\n";
    let cases = [
        ("", vec!["missing-column 1:1"]),
        ("Compartment\nc\n", vec!["missing-column 1:1"]),
        (
            "Species_ID,Notes,Notes1,X,X\n",
            vec![
                "duplicate-column 1:18",
                "unknown-column 1:25",
                "duplicate-column 1:27",
            ],
        ),
        ("Species_ID,Type\n,Input\n", vec!["missing-identifier 2:1"]),
        (
            "Type,Species_ID\n,A\n,A\n",
            vec!["duplicate-identifier 3:2"],
        ),
        (
            "Species_ID,MaxLevel\nA,-1\nB,x\nC,1.5\n",
            vec![
                "invalid-level 2:3",
                "invalid-level 3:3",
                "invalid-level 4:3",
            ],
        ),
        ("Species_ID,Name\nA,\"x\nB\n", vec!["invalid-csv 2:3"]),
    ];
    for (species, expected) in cases {
        let parts = [("Species.csv", species), ("Transitions.csv", transitions)];
        assert_eq!(problems(&parts), expected, "{species}");
    }

    let interactions = "Target,Source\nA,\nC,A\n,B\nA,\"\"\"\"\"\"\n";
    let parts = [
        ("Species.csv", SPECIES),
        ("Transitions.csv", "Target\nA\n"),
        ("Interactions.csv", interactions),
    ];
    let expected = [
        "missing-column 1:1",
        "missing-species 2:1",
        "unknown-species 3:1",
        "missing-species 4:1",
        "missing-species 5:3",
    ];
    assert_eq!(problems(&parts), expected);
    let parts = [
        ("Species.csv", SPECIES),
        ("Transitions.csv", "Target,Rule\n"),
        ("Interactions.csv", "Target\n"),
    ];
    assert_eq!(problems(&parts), ["missing-column 1:1"]);
}

#[test]
fn unusual_values_have_warnings() {
    let parts = [
        (
            "Species.csv",
            "Species_ID,Type,Constant,InitialLevel,MaxLevel,Relation1,Compartment,\n\
             a-b,external,maybe,2,1,likes,1c,lost\n",
        ),
        (
            "Transitions.csv",
            "Target,Rule,Transitions_ID\n\"\"\"a-b\"\"\",TRUE,t,lost,lost\n\"\"\"a-b\"\"\",TRUE,t\nc,TRUE,t\n",
        ),
        ("Interactions.csv", "Target,Source,Sign\nc,c,none\n"),
        ("Lab.csv", ""),
        ("Appendix.csv", ""),
    ];
    let species = format!("{}c,,,,,,,\n", parts[0].1);
    let mut parts = parts;
    parts[0].1 = &species;
    let parsed = super::read(&parts);
    let warnings = parsed.warnings().iter();
    let warnings: Vec<_> = warnings
        .map(|warning| format!("{} {}", warning.code(), warning.position()))
        .collect();
    let expected = [
        "unknown-value 2:24",
        "unnamed-column 2:33",
        "invalid-identifier 2:1",
        "invalid-identifier 2:30",
        "unknown-value 2:5",
        "unknown-value 2:14",
        "initial-level-above-maximum 2:20",
        "unnamed-column 2:18",
        "shared-identifier 4:8",
        "unknown-value 2:5",
        "unknown-sheet 1:1",
    ];
    assert_eq!(warnings, expected);
    let model = parsed.value();
    assert_eq!(model.species()[0].species_type(), None);
    assert_eq!(model.species()[0].constant(), None);
    assert_eq!(model.interactions()[0].sign(), None);
}

#[test]
fn problems_with_sheets_are_reported() {
    let transitions = "Target,Rule\n";
    let cases: [(&[Part], &[&str]); 6] = [
        (&[], &["missing-sheet 1:1", "missing-sheet 1:1"]),
        // The names of the species are not known, so they are not reported.
        (
            &[("Transitions.csv", "Target,Rule\nA,B\nA,$\n")],
            &["unexpected-character 3:3", "missing-sheet 1:1"],
        ),
        (
            &[
                ("a_Species.csv", SPECIES),
                ("b_species.csv", ""),
                ("Transitions.csv", transitions),
            ],
            &["duplicate-sheet 1:1"],
        ),
        (
            &[
                ("Species.csv", SPECIES),
                ("Transitions.csv", transitions),
                ("X.csv", ""),
                ("x.csv", ""),
            ],
            &["duplicate-sheet 1:1", "unknown-sheet 1:1"],
        ),
        (
            &[
                ("Species.csv", SPECIES),
                ("Transitions.csv", transitions),
                ("../X.csv", ""),
            ],
            &["invalid-sheet-name 1:1"],
        ),
        (
            &[
                ("Species.csv", SPECIES),
                ("Transitions.csv", transitions),
                ("X.txt", ""),
                (".csv", ""),
            ],
            &["invalid-sheet-name 1:1", "invalid-sheet-name 1:1"],
        ),
    ];
    for (parts, expected) in cases {
        assert_eq!(problems(parts), expected, "{parts:?}");
    }
}

#[test]
fn positions_in_one_text_refer_to_the_whole_text() {
    let cases = [
        ("", "missing-sheet 1:1"),
        ("\n Species_ID\n", "missing-sheet-name 2:2"),
        ("=== Species\n", "missing-sheet-name 1:1"),
        ("=== Species.csv\nSpecies_ID\nA\n", "missing-sheet 1:1"),
        (
            "=== Species.csv\nSpecies_ID\nA\n=== Transitions.csv\nTarget,Rule\nA,B\n",
            "unknown-species 6:3",
        ),
        ("=== Species.csv\nSpecies_ID\n\"A\n", "invalid-csv 3:1"),
    ];
    for (text, expected) in cases {
        let error = TabularQualModel::parse(text).expect_err(text);
        let first = error.first();
        assert_eq!(
            format!("{} {}", first.code(), first.position()),
            expected,
            "{text}"
        );
    }
}

#[test]
fn a_message_contains_the_name_of_the_sheet() {
    let parts = [
        ("Toy_Species.csv", SPECIES),
        ("Toy_Transitions.csv", "Target,Rule\nA,C\n"),
    ];
    let error = TabularQualModel::read_parts(parts).expect_err("`C` is not a species");
    assert_eq!(
        error.first().message(),
        "in the sheet `Toy_Transitions`: expected the id or the name of a species, found `C`"
    );
}
