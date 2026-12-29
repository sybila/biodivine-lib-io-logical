//! Tests of reading valid files, and of writing them again.

use crate::{BooleannetModel, Expression, InitialValue, VariableName};

/// Reads a file without warnings, and checks that writing and reading it gives the same model.
fn read(input: &str) -> BooleannetModel {
    let parsed = BooleannetModel::parse(input).expect("valid");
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
    let written = read(&format!("x* = {function}")).to_string();
    let written = written.strip_prefix("x* = ").expect("a rule");
    written.trim_end().to_owned()
}

#[test]
fn all_statements_are_kept_in_the_order_of_the_file() {
    // The order is neither alphabetical nor reversed, and it does not follow the ranks.
    let text = "# A comment.\n\
                zeta = True\n\
                alpha = mid = Random\n\
                10: zeta* = eta\n\
                2: alpha* = zeta and not mid\n\
                #\n\
                mid* = mid\n\
                zeta* = alpha or True\n\
                eta = False\n";
    let model = read(text);
    assert_eq!(model.to_string(), text);
    let variables: Vec<_> = model.variables().map(VariableName::as_str).collect();
    assert_eq!(variables, ["zeta", "alpha", "mid", "eta"]);
    let ranks: Vec<_> = model.rules().map(|rule| rule.rank()).collect();
    assert_eq!(ranks, [Some(10), Some(2), None, None]);
    let ranks: Vec<_> = model.rules_for(&name("zeta")).map(|r| r.rank()).collect();
    assert_eq!(ranks, [Some(10), None]);
    let initial: Vec<_> = model
        .initial_values()
        .map(|(target, value)| format!("{target} {value}"))
        .collect();
    assert_eq!(
        initial,
        ["zeta True", "alpha Random", "mid Random", "eta False"]
    );
}

#[test]
fn the_last_initial_value_is_the_valid_one() {
    let model = read("A = B = True\nA = False\n");
    assert_eq!(
        model.find_initial_value(&name("A")),
        Some(InitialValue::False)
    );
    assert_eq!(
        model.find_initial_value(&name("B")),
        Some(InitialValue::True)
    );
    assert_eq!(model.find_initial_value(&name("C")), None);
}

#[test]
fn spaces_and_leading_zeros_are_not_kept() {
    for (line, written) in [
        ("A*=B", "A* = B"),
        ("\tC *  =   False ", "C* = False"),
        ("007:A * = B", "7: A* = B"),
        ("0: A* = B", "0: A* = B"),
        (
            "18446744073709551615: A* = B",
            "18446744073709551615: A* = B",
        ),
        ("A=B  =Random", "A = B = Random"),
    ] {
        assert_eq!(read(line).to_string(), format!("{written}\n"));
    }
}

#[test]
fn comments_and_empty_lines_can_be_anywhere() {
    let model = read("# first\n\n \t \nA* = B#second, [1] # x  \nA = True # third\n  #");
    let comments: Vec<_> = model.comments().collect();
    assert_eq!(comments, [" first", "second, [1] # x  ", " third", ""]);
    assert_eq!(
        model.to_string(),
        "# first\n#second, [1] # x  \nA* = B\n# third\nA = True\n#\n"
    );
}

#[test]
fn all_line_ends_are_accepted() {
    let expected = read("A = True\n# x\nA* = B\n");
    for line_end in ["\r\n", "\r"] {
        let text = expected.to_string().replace('\n', line_end);
        assert_eq!(read(&text), expected);
    }
    assert_eq!(read("\u{FEFF}A = True\n# x\nA* = B"), expected);
}

#[test]
fn a_file_can_be_empty() {
    assert_eq!(read(""), BooleannetModel::new());
    assert_eq!(BooleannetModel::new().to_string(), "");
}

#[test]
fn operators_follow_the_precedence_of_the_format() {
    for (function, written) in [
        ("((B or C))and  not(D)", "(B or C) and not D"),
        ("((not B) and C) or D", "not B and C or D"),
        ("not (B and C) or D", "not (B and C) or D"),
        ("(B and C) and (D and E)", "B and C and D and E"),
        ("B or (C or D)", "B or C or D"),
        ("not (not B)", "not not B"),
    ] {
        assert_eq!(rewrite(function), written);
    }
}

#[test]
fn names_can_contain_signs_and_start_like_operators() {
    // Each of these is a single name.
    for function in [
        "Ca2+c", "IL-2", "-x", "+", "-1", "+-2", "a-b", "_", "andy", "notch", "not-a", "or1",
        "Truely", "ANDY", "trueE",
    ] {
        assert_eq!(rewrite(function), function);
        let model = read(&format!("{function}* = {function}"));
        let rule = model.rules().next().expect("a rule");
        assert_eq!(rule.target().as_str(), function);
        assert!(matches!(rule.function(), Expression::Identifier { name, .. } if name == function));
    }
    assert_eq!(rewrite("notch and not andy"), "notch and not andy");
}

#[test]
fn constants_are_identifiers() {
    for constant in ["True", "False", "Random"] {
        let model = read(&format!("x* = {constant}"));
        let rule = model.rules().next().expect("a rule");
        assert!(matches!(rule.function(), Expression::Identifier { name, .. } if name == constant));
    }
    assert_eq!(rewrite("not True or Random"), "not True or Random");
}

#[test]
fn numbers_are_accepted_with_a_warning() {
    let text = "A* = 1\nB* = A or 0 and 12.5\nC* = not 007\n";
    let parsed = BooleannetModel::parse(text).expect("valid");
    let warnings: Vec<_> = parsed
        .warnings()
        .iter()
        .map(|warning| format!("{} {}", warning.code(), warning.position()))
        .collect();
    assert_eq!(
        warnings,
        [
            "number-outside-grammar 1:6",
            "number-outside-grammar 2:11",
            "number-outside-grammar 2:17",
            "number-outside-grammar 3:10"
        ]
    );
    // The text of a number is kept.
    assert_eq!(parsed.value().to_string(), text);
    assert_eq!(text.parse(), Ok(parsed.into_value()));
}

#[test]
fn variants_of_other_tools_are_accepted_with_a_warning() {
    let text = "A = TRUE\nB=C=random\n2: A* = !B & ~(C || true) and D|E&&Not-x\n\
                B* = Not A AND (False OR b)\n";
    let parsed = BooleannetModel::parse(text).expect("valid");
    let written = "A = True\nB = C = Random\n2: A* = not B and not (C or True) and D or E and Not-x\n\
                   B* = not A and (False or b)\n";
    assert_eq!(parsed.value().to_string(), written);
    let lines: Vec<_> = text.lines().collect();
    let warnings = parsed.warnings().iter().map(|it| {
        assert_eq!(it.code(), "alternative-spelling");
        let position = it.position();
        let line = lines[position.line() - 1];
        line[position.column() - 1..].to_owned()
    });
    let warnings: Vec<_> = warnings.collect();
    let expected = [
        "TRUE", "random", "!B", "& ~", "~(", "|| ", "true)", "|E", "&&N", "Not A", "AND", "OR",
    ];
    assert_eq!(warnings.len(), expected.len());
    for (warning, expected) in warnings.iter().zip(expected) {
        assert!(warning.starts_with(expected), "{warning}: {expected}");
    }
    let first = &parsed.warnings()[0];
    let message = "`TRUE` is not a part of the grammar; it is read as `True`";
    assert_eq!(first.message(), message);
    // The result is a standard file.
    let model = read(written);
    let functions = |model: &BooleannetModel| {
        let functions = model.rules().map(|it| it.function().clone());
        functions.collect::<Vec<_>>()
    };
    assert_eq!(functions(&model), functions(parsed.value()));
}

#[test]
fn long_chains_and_many_parentheses_are_accepted() {
    let chain = format!("{}a", "a and ".repeat(100_000));
    assert_eq!(rewrite(&chain), chain);
    let nested = format!("{}a{}", "a or (".repeat(50_000), ")".repeat(50_000));
    assert_eq!(rewrite(&nested), format!("{}a", "a or ".repeat(50_000)));
    let initial = format!("{}True\n", "a = ".repeat(50_000));
    assert_eq!(read(&initial).to_string(), initial);
}
