//! The three traps of the plan, each with the id of the trap it carries.
//!
//! - **T2**: the reference implementation rejects `!A >= 2`; the specification puts comparisons
//!   above `!`, so `!A >= 2` is `!(A >= 2)`.
//! - **T3**: the reference implementation reads `A B` as the name `AB` and drops the spaces
//!   inside quoted names; for this crate `A B` is an error and a quoted name keeps its interior
//!   spaces exactly.
//! - **S1**: `a & b ^ c` is `(a & b) ^ c` in TabularQual, and the other way round in `.aeon`.

use biodivine_lib_io_core::Expression;
use biodivine_lib_io_tabular_qual::TabularQualModel;

mod common;

fn id(name: &str) -> Expression {
    Expression::identifier(name, biodivine_lib_io_core::Span::new(0, name.len()))
}

fn literal(text: &str) -> Expression {
    Expression::literal(text, biodivine_lib_io_core::Span::new(0, text.len()))
}

/// A model with the species A, B and C, and one transition whose rule is `rule`.
fn model_with_rule(rule: &str) -> TabularQualModel {
    TabularQualModel::parse(&format!(
        "=== Species.csv\nSpecies_ID,Name\na,a\nb,b\nc,c\nA,A\nB,B\nC,C\n\n\
         === Transitions.csv\nTarget,Level,Rule\nA,1,{rule}\n"
    ))
    .expect("the model is valid")
    .into_value()
}

fn rule_of(model: &TabularQualModel) -> Expression {
    model
        .transitions_sheet()
        .expect("the Transitions sheet")
        .entries()[0]
        .rule()
        .clone()
}

/// T2: `!A >= 2` parses per the specification, as `!(A >= 2)`.
///
/// The reference implementation (`expr_parser.py::parse_factor`) applies `!` to the species and
/// then finds the trailing `>= 2`, which it rejects; the specification (the paragraph after
/// Table 6) puts comparison operators above `!`, so the comparison is the operand of `!`.
#[test]
fn t2_not_applies_to_the_whole_comparison() {
    let model = model_with_rule("!A >= 2");
    assert_eq!(
        rule_of(&model),
        Expression::prefix("!", Expression::infix(id("A"), ">=", literal("2")))
    );
}

/// T2, the other direction: a comparison of a negated species keeps its own tree.
#[test]
fn t2_a_negation_of_a_level_is_not_a_comparison_of_a_negation() {
    let model = model_with_rule("!A");
    assert_eq!(rule_of(&model), Expression::prefix("!", id("A")));
}

/// T3: `A B`, unquoted and with a space, is an error — not the name `AB`.
#[test]
fn t3_two_names_in_a_row_are_an_error() {
    let error = TabularQualModel::parse(
        "=== Species.csv\nSpecies_ID,Name\nAB,AB\n\n\
         === Transitions.csv\nTarget,Level,Rule\nA,1,A B\n",
    )
    .expect_err("`A B` is not the name `AB`");
    let codes: Vec<&str> = error.diagnostics().iter().map(|d| d.code()).collect();
    assert!(
        codes.contains(&"unexpected-token"),
        "the codes are {codes:?}"
    );
    // The message says why, and where.
    let diagnostic = error
        .diagnostics()
        .iter()
        .find(|d| d.code() == "unexpected-token")
        .expect("the diagnostic");
    assert!(
        diagnostic.message().contains("A B"),
        "{}",
        diagnostic.message()
    );
    assert!(diagnostic.position().line() >= 1);
}

/// T3: a quoted name keeps its interior spaces exactly, on a round trip.
#[test]
fn t3_a_quoted_name_keeps_its_spaces_on_a_round_trip() {
    let model = TabularQualModel::parse(
        "=== Species.csv\nSpecies_ID,Name\nX,\"my long name\"\n\n\
         === Transitions.csv\nTarget,Level,Rule\nX,1,\"\"\"my long name\"\" & X\"\n",
    )
    .expect("the model is valid")
    .into_value();
    let rule = rule_of(&model);
    // The tree holds the names without the quotes; the notation is the printer's.
    assert_eq!(rule, Expression::infix(id("my long name"), "&", id("X")));
    let text = model.to_string();
    assert!(
        // The rule cell holds the quoted name; the CSV writer escapes its quotes.
        text.contains("\"\"\"my long name\"\" & X"),
        "the printed rule is `{text}`"
    );
    let again = TabularQualModel::parse(&text)
        .expect("still valid")
        .into_value();
    assert_eq!(again, model);
}

/// S1: `a & b ^ c` parses as `(a & b) ^ c` under the TabularQual dialect — `&` binds tighter
/// than `^`, the opposite of `.aeon`.
#[test]
fn s1_and_binds_tighter_than_xor() {
    let model = model_with_rule("a & b ^ c");
    assert_eq!(
        rule_of(&model),
        Expression::infix(Expression::infix(id("a"), "&", id("b")), "^", id("c"))
    );
    // And the printer prints the minimal form, which parses back to the same tree.
    let text = model.to_string();
    assert!(text.contains("a & b ^ c"), "the printed rule is `{text}`");
    let again = TabularQualModel::parse(&text)
        .expect("still valid")
        .into_value();
    assert_eq!(again, model);
}

/// The threshold shorthand: `A:2` is the comparison `A >= 2`, and `!A:2` negates it.
#[test]
fn the_colon_shorthand_is_a_level_comparison() {
    let model = model_with_rule("A:2 & !B:3");
    assert_eq!(
        rule_of(&model),
        Expression::infix(
            Expression::infix(id("A"), ">=", literal("2")),
            "&",
            Expression::prefix("!", Expression::infix(id("B"), ">=", literal("3")))
        )
    );
}
