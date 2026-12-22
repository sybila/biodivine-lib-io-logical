//! Tests of reading valid files, and of writing them again.

use crate::{BnetModel, VariableName};

/// Reads a file without warnings, and checks that writing and reading it gives the same model.
fn read(input: &str) -> BnetModel {
    let parsed = BnetModel::parse(input).expect("valid");
    assert_eq!(parsed.warnings(), []);
    let model = parsed.into_value();
    assert_eq!(model.to_string().parse(), Ok(model.clone()));
    model
}

fn name(name: &str) -> VariableName {
    VariableName::new(name).expect("a valid name")
}

/// Reads one update function, and returns it as it is written.
fn rewrite(function: &str) -> String {
    let written = read(&format!("targets, factors\nx, {function}\n")).to_string();
    let written = written.strip_prefix("targets, factors\nx, ").expect("rule");
    written.trim_end().to_owned()
}

#[test]
fn the_example_of_the_documentation_is_kept_exactly() {
    // This is the example for `loadNetwork` in the documentation of BoolNet.
    let text = "targets, factors\n\
                Gene1, !Gene2 | !Gene3\n\
                Gene2, Gene3 & Gene4\n\
                Gene3, Gene2 & !Gene1\n\
                Gene4, 1\n";
    assert_eq!(read(text).to_string(), text);
}

#[test]
fn every_variant_of_the_header_is_accepted() {
    for (header, written) in [
        ("targets,factors", "targets, factors"),
        ("  Targets  ,  FACTORS ", "targets, factors"),
        ("targets, functions", "targets, functions"),
        (
            "TARGETS , factors,probabilities",
            "targets, factors, probabilities",
        ),
        (
            "targets, functions, probabilities",
            "targets, functions, probabilities",
        ),
    ] {
        let model = read(&format!("{header}\nA, B\n"));
        assert_eq!(model.to_string(), format!("{written}\nA, B\n"));
    }
}

#[test]
fn the_order_of_the_file_is_kept() {
    // The order is neither alphabetical nor reversed.
    let text = "targets, factors\nzeta, eta\nalpha, zeta\nmid, alpha\nzeta, mid\neta, mid\n";
    let model = read(text);
    assert_eq!(model.to_string(), text);
    let variables: Vec<_> = model.variables().map(VariableName::as_str).collect();
    assert_eq!(variables, ["zeta", "alpha", "mid", "eta"]);
}

#[test]
fn comments_and_empty_lines_can_be_anywhere() {
    let model = read("# first\n\n  \ntargets, factors\n\n#second, [1]  \nA, B\n  # third\n#");
    let comments: Vec<_> = model.comments().collect();
    assert_eq!(comments, [" first", "second, [1]  ", " third", ""]);
    assert_eq!(
        model.to_string(),
        "targets, factors\n# first\n#second, [1]  \nA, B\n# third\n#\n"
    );
}

#[test]
fn all_line_ends_are_accepted() {
    let expected = read("targets, factors\n# x\nA, B\nB, A\n");
    for line_end in ["\r\n", "\r"] {
        let text = expected.to_string().replace('\n', line_end);
        assert_eq!(read(&text), expected);
    }
    assert_eq!(read("\u{FEFF}targets, factors\n# x\nA, B\nB, A"), expected);
}

#[test]
fn redundant_parentheses_and_spaces_are_not_kept() {
    assert_eq!(rewrite("((B|C))&  !(D)"), "(B | C) & !D");
    assert_eq!(rewrite("(B & C) & (D & E)"), "B & C & D & E");
    assert_eq!(rewrite("!(B & C) | D & !!E"), "!(B & C) | D & !!E");
    let nested = "(".repeat(60_000) + "B" + &")".repeat(60_000);
    assert_eq!(rewrite(&nested), "B");
}

#[test]
fn constants_are_kept() {
    assert_eq!(rewrite("1"), "1");
    assert_eq!(rewrite("0 | A"), "0 | A");
}

#[test]
fn functions_are_kept() {
    for function in [
        "all(B, C, D)",
        "any(B)",
        "maj(A, 1, !D)",
        "sumgt(A, B, C, 2)",
        "sumlt(A, B & C, 17)",
        "!any(B, maj(C, D)) | sumgt(E, F, 1)",
    ] {
        assert_eq!(rewrite(function), function);
    }
}

#[test]
fn function_names_are_valid_variable_names() {
    let model = read("targets, factors\nall, any & timeis\ntime, all\n");
    assert_eq!(model.rules().count(), 2);
}

#[test]
fn long_chains_are_accepted() {
    let chain = format!("{}a", "a & ".repeat(100_000));
    assert_eq!(rewrite(&chain), chain);
}

#[test]
fn a_variable_can_have_several_rules_with_probabilities() {
    let text = "targets, factors, probabilities\nA, B, 0.50\nA, any(B, C), 5e-1\nB, A | C\n";
    let model = read(text);
    // The text of a probability is kept.
    assert_eq!(model.to_string(), text);
    let probabilities = |target: &str| -> Vec<_> {
        model
            .rules_for(&name(target))
            .map(|r| r.probability())
            .collect()
    };
    assert_eq!(probabilities("A"), [Some(0.5), Some(0.5)]);
    assert_eq!(probabilities("B"), [None]);
    assert_eq!(probabilities("C"), []);
    // The header does not have to declare the column.
    let model = read("targets, factors\nA, B, 1\n");
    assert_eq!(model.to_string(), "targets, factors\nA, B, 1\n");
}

#[test]
fn implication_is_accepted_with_a_warning() {
    let text = "targets, factors\nA, B => C => D\n";
    let parsed = BnetModel::parse(text).expect("valid");
    let warnings: Vec<_> = parsed
        .warnings()
        .iter()
        .map(|warning| (warning.code(), warning.position().to_string()))
        .collect();
    assert_eq!(
        warnings,
        [
            ("operator-outside-grammar", "2:6".to_owned()),
            ("operator-outside-grammar", "2:11".to_owned())
        ]
    );
    assert_eq!(parsed.value().to_string(), text);
}

#[test]
fn a_file_can_have_no_rules() {
    assert_eq!(read("targets, factors"), BnetModel::new());
}
