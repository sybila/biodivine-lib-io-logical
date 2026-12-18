//! The tests of the model, on hand-written fixtures of the two files of the format.
//!
//! Every test builds a model, writes it, reads the writing back and compares: the round trip of
//! the format (for every model `m`, `parse(m.to_string())` equals `m`). The expressions are
//! compared as trees, so the tests also pin the precedence, the associativity and the
//! normalisation of the operators of the format.

use biodivine_lib_io_core::{Expression, Span};
use biodivine_lib_io_maboss::{
    AttributeValue, BndModel, Comment, CommentKind, Element, MaBoSSModel, NodeItem,
    RunConfigElement, RunConfigModel, ShorthandSeparator, Terminator,
};

/// The identifier of the tree tests: a name at an arbitrary span.
fn id(name: &str) -> Expression {
    Expression::identifier(name, Span::new(0, name.len()))
}

/// The literal of the tree tests.
fn lit(text: &str) -> Expression {
    Expression::literal(text, Span::new(0, text.len()))
}

/// Parses one `.bnd` file and returns the model, failing the test with the diagnostics.
fn parse_bnd(text: &str) -> BndModel {
    BndModel::parse(text)
        .unwrap_or_else(|error| panic!("the fixture must parse: {error}"))
        .into_value()
}

/// Parses one `.cfg` file and returns the model.
fn parse_cfg(text: &str) -> RunConfigModel {
    RunConfigModel::parse(text)
        .unwrap_or_else(|error| panic!("the fixture must parse: {error}"))
        .into_value()
}

/// The round trip: the writing parses back to the same model, and printing is stable.
fn assert_round_trip<T>(parse: fn(&str) -> T, text: &str) -> T
where
    T: PartialEq + std::fmt::Debug + std::fmt::Display,
{
    let model = parse(text);
    let written = model.to_string();
    let again = parse(&written);
    assert_eq!(
        again, model,
        "the round trip changes the model; written:\n{written}"
    );
    assert_eq!(again.to_string(), written, "printing is not stable");
    model
}

/// The expression the attribute `name` of the node `node` holds.
fn attribute_expression<'a>(model: &'a BndModel, node: &str, name: &str) -> &'a Expression {
    model
        .find_node(node)
        .unwrap_or_else(|| panic!("the model holds the node `{node}`"))
        .attribute(name)
        .unwrap_or_else(|| panic!("the node holds the attribute `{name}`"))
        .value()
        .as_expression()
        .unwrap_or_else(|| panic!("the attribute holds an expression"))
}

// ---------------------------------------------------------------------------
// The .bnd file: nodes, attributes, comments, compact declarations.
// ---------------------------------------------------------------------------

#[test]
fn a_node_keeps_every_attribute_it_was_given() {
    let text = "\
node Gene {
    description = \"a description\";
    logic = A | !B;
    rate_up = @logic ? $k * 2 : 0.5;
    rate_down = f(A, B);
    a_user_attribute = 1 + 23;
}
";
    let model = assert_round_trip(parse_bnd, text);
    let gene = model.find_node("Gene").expect("the node");
    assert_eq!(
        gene.attribute("description")
            .expect("description")
            .value()
            .as_text(),
        Some("a description")
    );
    assert_eq!(
        gene.attribute("a_user_attribute")
            .expect("user attribute")
            .value()
            .as_text(),
        None
    );
    // The expressions are kept as trees, with their names, parameters and aliases.
    let logic = attribute_expression(&model, "Gene", "logic");
    assert_eq!(
        logic,
        &Expression::infix(id("A"), "|", Expression::prefix("!", id("B")))
    );
    let rate_up = attribute_expression(&model, "Gene", "rate_up");
    assert_eq!(
        rate_up,
        &Expression::conditional(
            id("@logic"),
            Expression::infix(id("$k"), "*", lit("2")),
            lit("0.5"),
        )
    );
    assert_eq!(
        attribute_expression(&model, "Gene", "rate_down"),
        &Expression::call("f", vec![id("A"), id("B")], Span::new(0, 0))
    );
    // The order of the attributes is the order of the file.
    let names: Vec<_> = gene.attributes().map(|a| a.name()).collect();
    assert_eq!(
        names,
        vec![
            "description",
            "logic",
            "rate_up",
            "rate_down",
            "a_user_attribute"
        ]
    );
}

#[test]
fn the_three_comments_are_part_of_the_model_and_keep_their_order() {
    let text = "\
// a line comment
/* a block */
node A {
    rate_up = 0; // after the attribute
    /* inside */
    rate_down = 0;
}
# a hash comment
";
    let model = assert_round_trip(parse_bnd, text);
    let elements = model.elements();
    assert_eq!(
        elements[0],
        Element::Comment(Comment::line(" a line comment"))
    );
    assert_eq!(elements[1], Element::Comment(Comment::block(" a block ")));
    let node = match &elements[2] {
        Element::Node(node) => node,
        other => panic!("expected a node, found {other:?}"),
    };
    // The comment inside the block is an item of the block, between the two attributes.
    assert!(matches!(node.items()[0], NodeItem::Attribute(_)));
    assert_eq!(
        node.items()[1],
        NodeItem::Comment(Comment::line(" after the attribute"))
    );
    assert_eq!(
        node.items()[2],
        NodeItem::Comment(Comment::block(" inside "))
    );
    assert_eq!(
        elements[3],
        Element::Comment(Comment::hash(" a hash comment"))
    );
    assert_eq!(model.elements().len(), 4);
}

#[test]
fn a_comment_inside_an_expression_joins_the_model_right_after_the_declaration() {
    // The grammar gives a comment inside a declaration no place of its own; the model puts it
    // after the declaration, and reading the writing back gives the same model.
    let text = "node A {\n    rate_up = 1 /* mid */ + 2;\n}\n";
    let model = assert_round_trip(parse_bnd, text);
    assert_eq!(model.elements().len(), 2);
    assert!(matches!(model.elements()[1], Element::Comment(_)));
    assert_eq!(
        attribute_expression(&model, "A", "rate_up"),
        &Expression::infix(lit("1"), "+", lit("2"))
    );
}

#[test]
fn the_compact_declarations_keep_their_separator_and_their_optional_semicolon() {
    let text = "\
A : b | c
B , d & e;
C : f;
";
    let model = assert_round_trip(parse_bnd, text);
    let shorthands: Vec<_> = model.shorthand_nodes().collect();
    assert_eq!(shorthands.len(), 3);
    assert_eq!(shorthands[0].separator(), ShorthandSeparator::Colon);
    assert_eq!(shorthands[0].terminator(), Terminator::Absent);
    assert_eq!(
        shorthands[0].logic(),
        &Expression::infix(id("b"), "|", id("c"))
    );
    assert_eq!(shorthands[1].separator(), ShorthandSeparator::Comma);
    assert_eq!(shorthands[1].terminator(), Terminator::Semicolon);
    assert_eq!(shorthands[2].separator(), ShorthandSeparator::Colon);
    assert_eq!(shorthands[2].terminator(), Terminator::Semicolon);
    // The names and the logic are the nodes of the network.
    assert_eq!(shorthands[1].name(), "B");
}

#[test]
fn the_targets_factors_header_is_kept_as_its_own_element() {
    let text = "targets , factors\nnode A { rate_up = 0; }\n";
    let model = assert_round_trip(parse_bnd, text);
    assert_eq!(model.elements()[0], Element::TargetsFactorsHeader);
    assert_eq!(model.nodes().count(), 1);
    // The header is not a node: the writing keeps it as the header it is.
    assert!(model.to_string().starts_with("targets , factors;"));
}

#[test]
fn a_single_expression_is_part_of_the_model() {
    let text = "SINGLE_EXPRESSION a & b | c;\n";
    let model = assert_round_trip(parse_bnd, text);
    assert_eq!(model.elements().len(), 1);
    let Element::SingleExpression(single) = &model.elements()[0] else {
        panic!("expected a single expression");
    };
    // `|` binds tighter than `^`… here there is no `^`: `a & b | c` is `(a & b) | c`, since `&`
    // binds tighter than `|`.
    assert_eq!(
        single.expression(),
        &Expression::infix(Expression::infix(id("a"), "&", id("b")), "|", id("c"))
    );
}

#[test]
fn a_model_can_be_built_and_written() {
    let mut model = BndModel::new();
    let mut node = biodivine_lib_io_maboss::NodeDecl::new("A");
    node.add_attribute(biodivine_lib_io_maboss::Attribute::expression(
        "rate_up",
        id("B"),
    ));
    model.add_element(Element::Node(node));
    model.add_element(Element::Comment(Comment::line(" written by hand")));
    let written = model.to_string();
    assert_eq!(
        written,
        "node A {\n    rate_up = B;\n}\n// written by hand\n"
    );
    assert_round_trip(parse_bnd, &written);
}

// ---------------------------------------------------------------------------
// The expression: precedence, associativity, spelling.
// ---------------------------------------------------------------------------

#[test]
fn the_precedence_and_the_associativity_follow_the_grammar() {
    // The grammar nests conditional < xor < or < and < equality < relational < additive <
    // multiplicative < unary; `&` and `|` group to the right, the rest to the left.
    let cases: Vec<(&str, Expression)> = vec![
        // `^` is the loosest of the binary operators: `a | b ^ c` is `(a | b) ^ c`.
        (
            "a | b ^ c",
            Expression::infix(Expression::infix(id("a"), "|", id("b")), "^", id("c")),
        ),
        // … and `a ^ b | c` is `a ^ (b | c)`.
        (
            "a ^ b | c",
            Expression::infix(id("a"), "^", Expression::infix(id("b"), "|", id("c"))),
        ),
        // `&` binds tighter than `|`: `a & b | c` is `(a & b) | c`.
        (
            "a & b | c",
            Expression::infix(Expression::infix(id("a"), "&", id("b")), "|", id("c")),
        ),
        // The right-associative operators group to the right …
        (
            "a & b & c",
            Expression::infix(id("a"), "&", Expression::infix(id("b"), "&", id("c"))),
        ),
        (
            "a | b | c",
            Expression::infix(id("a"), "|", Expression::infix(id("b"), "|", id("c"))),
        ),
        // … the left-associative ones to the left.
        (
            "a - b - c",
            Expression::infix(Expression::infix(id("a"), "-", id("b")), "-", id("c")),
        ),
        (
            "a < b < c",
            Expression::infix(Expression::infix(id("a"), "<", id("b")), "<", id("c")),
        ),
        // A comparison binds tighter than the logical operators.
        (
            "a & b < c",
            Expression::infix(id("a"), "&", Expression::infix(id("b"), "<", id("c"))),
        ),
        // The unary operators bind tightest.
        (
            "-a * b",
            Expression::infix(Expression::prefix("-", id("a")), "*", id("b")),
        ),
        (
            "!a & b",
            Expression::infix(Expression::prefix("!", id("a")), "&", id("b")),
        ),
        // The conditional is the loosest, and groups to the right: its right branch holds the
        // next conditional.
        (
            "a ? b : c ? d : e",
            Expression::conditional(
                id("a"),
                id("b"),
                Expression::conditional(id("c"), id("d"), id("e")),
            ),
        ),
        // The middle branch is a whole expression.
        (
            "a ? b & c : d",
            Expression::conditional(id("a"), Expression::infix(id("b"), "&", id("c")), id("d")),
        ),
    ];
    for (text, expected) in cases {
        let model = parse_bnd(&format!("node N {{ logic = {text}; }}\n"));
        assert_eq!(
            attribute_expression(&model, "N", "logic"),
            &expected,
            "the tree of `{text}`"
        );
        // And the printing parses back to the same tree.
        let written = model.to_string();
        let again = parse_bnd(&written);
        assert_eq!(
            attribute_expression(&again, "N", "logic"),
            &expected,
            "the round trip of `{text}` through `{written}`"
        );
    }
}

#[test]
fn the_spellings_of_one_operator_are_one_operator() {
    // `&&`, `&` and `AND` are the format's one and; `||`, `|` and `OR` its or; `XOR` and `^` its
    // exclusive or; `NOT` and `!` its negation — in any case.
    let and = parse_bnd("node N { logic = a && b; }");
    let and_word = parse_bnd("node N { logic = a AND b; }");
    let and_symbol = parse_bnd("node N { logic = a & b; }");
    assert_eq!(
        attribute_expression(&and, "N", "logic"),
        attribute_expression(&and_word, "N", "logic")
    );
    assert_eq!(
        attribute_expression(&and_word, "N", "logic"),
        attribute_expression(&and_symbol, "N", "logic")
    );
    // The writing uses the canonical symbol.
    assert!(and.to_string().contains("a & b"));
    assert!(and_word.to_string().contains("a & b"));

    let not_word = parse_bnd("node N { logic = NOT a; }");
    let not_symbol = parse_bnd("node N { logic = !a; }");
    assert_eq!(
        attribute_expression(&not_word, "N", "logic"),
        attribute_expression(&not_symbol, "N", "logic")
    );
    assert_eq!(
        attribute_expression(&not_symbol, "N", "logic"),
        &Expression::prefix("!", id("a"))
    );
}

#[test]
fn a_call_keeps_its_name_and_its_arguments() {
    let text = "node N { rate_up = f(g(1, $x), 2.5); }\n";
    let model = assert_round_trip(parse_bnd, text);
    assert_eq!(
        attribute_expression(&model, "N", "rate_up"),
        &Expression::call(
            "f",
            vec![
                Expression::call("g", vec![lit("1"), id("$x")], Span::new(0, 0)),
                lit("2.5"),
            ],
            Span::new(0, 0)
        )
    );
}

#[test]
fn a_deep_chain_of_operators_is_an_ordinary_input() {
    // A chain of a hundred thousand operators parses, prints, compares and drops without
    // touching the stack beyond the loops of the parser and of the printer.
    let chain = (0..100_000)
        .map(|_| "a | a")
        .collect::<Vec<_>>()
        .join(" | ");
    let text = format!("node N {{ rate_up = {chain}; }}\n");
    let model = parse_bnd(&text);
    let written = model.to_string();
    let again = parse_bnd(&written);
    assert_eq!(again, model);
    // A hundred thousand nested conditionals, the same threat through the conditional operator.
    let mut conditional = id("base");
    for _ in 0..100_000 {
        conditional = Expression::conditional(id("c"), id("t"), conditional);
    }
    let mut node = biodivine_lib_io_maboss::NodeDecl::new("N");
    node.add_attribute(biodivine_lib_io_maboss::Attribute::expression(
        "rate_up",
        conditional,
    ));
    let mut model = BndModel::new();
    model.add_element(Element::Node(node));
    let written = model.to_string();
    let again = parse_bnd(&written);
    assert_eq!(again, model);
}

// ---------------------------------------------------------------------------
// The .cfg file: parameters, settings, initial states, schedules.
// ---------------------------------------------------------------------------

#[test]
fn a_configuration_keeps_parameters_settings_attributes_and_comments() {
    let text = "\
// the parameters of the model
$rate = 1/4;
$other = 2;

max_time = 100;
sample_count = 1000;

A.istate = 1;
B.is_internal = TRUE;
C.refstate = 0;
D.schedule = 20:0.1, 40:0.9;
[E].istate = 0.5[0], 0.5[1];
[F, G].istate = 1[0] , 0[1];
;
// trailing comment
";
    let model = assert_round_trip(parse_cfg, text);
    assert_eq!(model.parameters().count(), 2);
    assert_eq!(model.parameters().next().expect("the first").name(), "rate");
    assert_eq!(model.run_settings().count(), 2);
    assert_eq!(
        model.run_settings().next().expect("the first").key(),
        "max_time"
    );
    assert_eq!(model.node_attributes().count(), 3);
    assert_eq!(model.schedules().count(), 1);
    assert_eq!(model.istate_groups().count(), 2);
    let schedule = model.schedules().next().expect("the schedule");
    assert_eq!(schedule.node(), "D");
    assert_eq!(schedule.attribute(), "schedule");
    assert_eq!(schedule.entries().len(), 2);
    assert_eq!(schedule.entries()[0].time(), "20");
    let group = model.istate_groups().nth(1).expect("the group");
    assert_eq!(group.nodes(), &["F".to_owned(), "G".to_owned()]);
    assert_eq!(group.attribute(), "istate");
    assert_eq!(group.terms().len(), 2);
    assert_eq!(group.terms()[0].levels().len(), 1);
    // The empty declaration and the comment are elements like any other.
    assert!(
        model
            .elements()
            .iter()
            .any(|element| matches!(element, RunConfigElement::Empty))
    );
    assert!(model.elements().iter().any(|element| matches!(
        element,
        RunConfigElement::Comment(comment) if comment.kind() == CommentKind::Line
    )));
}

#[test]
fn a_configuration_reads_the_words_and_numbers_of_its_lexer() {
    // `TRUE` and `FALSE` are the numbers 1 and 0; the hexadecimal float is a number; the
    // operators of a configuration are the single-character ones.
    let text = "\
$x = 0x1p3;
y = TRUE;
z = FALSE;
A.istate = !B < 1 ? -2 * 3.5 : 4 / 2 ^ 5;
";
    let model = assert_round_trip(parse_cfg, text);
    let parameter = model.parameters().next().expect("the parameter");
    assert_eq!(parameter.expression(), &lit("0x1p3"));
    let settings: Vec<_> = model.run_settings().collect();
    assert_eq!(settings[0].expression(), &lit("TRUE"));
    assert_eq!(settings[1].expression(), &lit("FALSE"));
    let attribute = model.node_attributes().next().expect("the attribute");
    // `!B < 1` is `(!B) < 1` — the unary operator binds tightest — and `4 / 2 ^ 5` is
    // `(4 / 2) ^ 5`, because `^` is the loosest of the binary operators of the format.
    assert_eq!(
        attribute.expression(),
        &Expression::conditional(
            Expression::infix(Expression::prefix("!", id("B")), "<", lit("1")),
            Expression::infix(Expression::prefix("-", lit("2")), "*", lit("3.5")),
            Expression::infix(Expression::infix(lit("4"), "/", lit("2")), "^", lit("5")),
        )
    );
}

#[test]
fn a_multi_line_string_survives_the_round_trip() {
    let text = "node A {\n    description = \"line one\nline two \\\"quoted\\\"\";\n}\n";
    let model = assert_round_trip(parse_bnd, text);
    let description = model
        .find_node("A")
        .expect("the node")
        .attribute("description")
        .expect("description")
        .value()
        .as_text()
        .expect("a string");
    assert_eq!(description, "line one\nline two \"quoted\"");
}

// ---------------------------------------------------------------------------
// The multi-file model.
// ---------------------------------------------------------------------------

#[test]
fn the_parts_of_a_model_keep_their_names() {
    let parts = vec![
        (
            "network.bnd".to_owned(),
            "node A { rate_up = @logic ? 1 : 0; }\n".to_owned(),
        ),
        ("one.cfg".to_owned(), "A.istate = 1;\n".to_owned()),
        ("two.cfg".to_owned(), "A.istate = 0;\n".to_owned()),
    ];
    let model = MaBoSSModel::read_parts(parts.clone())
        .expect("the parts are valid")
        .into_value();
    assert_eq!(model.network().nodes().count(), 1);
    assert_eq!(model.configs().len(), 2);
    assert_eq!(model.configs()[0].name(), "one.cfg");
    assert_eq!(model.configs()[1].name(), "two.cfg");
    let written = model.write_parts();
    let again = MaBoSSModel::read_parts(written)
        .expect("the writing parses back")
        .into_value();
    assert_eq!(again, model);
}

#[test]
fn a_single_bnd_text_is_a_model_without_configurations() {
    let text = "node A { rate_up = 1; }\n";
    let model: MaBoSSModel = text.parse().expect("a single .bnd is a model");
    assert_eq!(model.configs().len(), 0);
    assert_eq!(model.network().nodes().count(), 1);
    // A model that was not read from parts writes its network as `model.bnd`.
    let written = model.write_parts();
    assert_eq!(written[0].0, "model.bnd");
}

#[test]
fn the_parts_of_a_reading_are_checked() {
    // No .bnd part.
    let error = MaBoSSModel::read_parts([("one.cfg".to_owned(), "A.istate = 1;\n".to_owned())])
        .expect_err("a model holds a .bnd file");
    assert!(
        error
            .diagnostics()
            .iter()
            .any(|d| d.code() == "missing-bnd-part")
    );
    // Two .bnd parts.
    let error = MaBoSSModel::read_parts([
        ("a.bnd".to_owned(), "node A {}\n".to_owned()),
        ("b.bnd".to_owned(), "node B {}\n".to_owned()),
    ])
    .expect_err("a model holds one .bnd file");
    assert!(
        error
            .diagnostics()
            .iter()
            .any(|d| d.code() == "multiple-bnd-parts")
    );
    // A part that is neither.
    let error = MaBoSSModel::read_parts([("notes.txt".to_owned(), "hello\n".to_owned())])
        .expect_err("a part is a .bnd or a .cfg");
    assert!(
        error
            .diagnostics()
            .iter()
            .any(|d| d.code() == "unexpected-part")
    );
}

// ---------------------------------------------------------------------------
// Population models are recognised and rejected.
// ---------------------------------------------------------------------------

#[test]
fn a_population_network_is_rejected_with_its_own_code() {
    // The markers of a population model in a `.bnd` file: the division and death declarations of
    // the reference grammar, and the cell reference of an expression.
    let division = "node A { rate_up = 1; }\nDIVISION {\n  RATE = 1;\n  A.DAUGHTER1 = 1;\n  A.DAUGHTER2 = 2;\n}\n";
    let error = BndModel::parse(division).expect_err("a population model is rejected");
    assert_eq!(error.diagnostics().len(), 1);
    assert_eq!(error.diagnostics()[0].code(), "population-model");

    let death = "node A { rate_up = 1; }\nDEATH {\n  RATE = 1;\n}\n";
    let error = BndModel::parse(death).expect_err("a population model is rejected");
    assert_eq!(error.diagnostics()[0].code(), "population-model");

    let cell = "node A { rate_up = #CELL(A) * 2; }\n";
    let error = BndModel::parse(cell).expect_err("a population model is rejected");
    assert_eq!(error.diagnostics()[0].code(), "population-model");

    // The words are matched in any case, as the reference lexer matches them.
    let error = BndModel::parse("node A {}\ndivision { RATE = 1; }\n")
        .expect_err("a population model is rejected");
    assert_eq!(error.diagnostics()[0].code(), "population-model");
}

#[test]
fn a_population_configuration_is_rejected_with_its_own_code() {
    // The markers of a population model in a `.cfg` file: the `pop_istate` group, the
    // `custom_pop_output` expression and the `#cell` reference.
    let group = "[TumorCell,DC].pop_istate = 1.0 [{[1,0]:18} , {[0,1]:2}];\n";
    let error = RunConfigModel::parse(group).expect_err("a population model is rejected");
    assert_eq!(error.diagnostics()[0].code(), "population-model");

    let custom = "custom_pop_output = #cell(DC) > 0 ? 1 : 0;\n";
    let error = RunConfigModel::parse(custom).expect_err("a population model is rejected");
    assert!(
        error
            .diagnostics()
            .iter()
            .all(|d| d.code() == "population-model")
    );

    let cell = "$x = #cell(A) * 2;\n";
    let error = RunConfigModel::parse(cell).expect_err("a population model is rejected");
    assert_eq!(error.diagnostics()[0].code(), "population-model");

    // `init_pop` is a run setting like any other, not a marker: a plain model may set it.
    let model = parse_cfg("init_pop = 3;\nA.istate = 1;\n");
    assert_eq!(model.run_settings().count(), 1);
}

// ---------------------------------------------------------------------------
// Problems, recovery and the input preparation.
// ---------------------------------------------------------------------------

#[test]
fn a_broken_item_is_reported_and_the_parsing_continues() {
    // The `logic;` of the error fixtures of the reference repository: the item has no value, and
    // the parser reports it and goes on with the next attribute.
    let text = "\
node A {
    logic;
    rate_up = 1;
}
node B {
    rate_down = 2;
}
";
    let error = BndModel::parse(text).expect_err("the file holds a problem");
    assert_eq!(error.diagnostics().len(), 1);
    assert_eq!(error.diagnostics()[0].code(), "unexpected-token");
    assert_eq!(error.diagnostics()[0].position().line(), 2);
}

#[test]
fn every_problem_of_a_file_is_reported_with_its_position() {
    let text = "\
node A {
    rate_up = 1 + ;
    rate_down = 2;
}
node B {
    rate_up = (a & b;
}
";
    let error = BndModel::parse(text).expect_err("the file holds problems");
    assert!(error.diagnostics().len() >= 2);
    for diagnostic in error.diagnostics() {
        assert!(diagnostic.position().line() >= 1);
        assert!(!diagnostic.message().is_empty());
    }
}

#[test]
fn a_byte_order_mark_is_removed_and_the_file_parses() {
    // The D2 defect of the old parsers: a byte-order mark before the header was read as content.
    let text = "\u{FEFF}node A { rate_up = 1; }\n";
    let model = assert_round_trip(parse_bnd, text);
    assert_eq!(model.nodes().count(), 1);
}

#[test]
fn a_crlf_file_round_trips() {
    let text = "// a line\r\nnode A {\r\n    rate_up = 1;\r\n}\r\n";
    let model = assert_round_trip(parse_bnd, text);
    assert_eq!(model.nodes().count(), 1);
    // The comment keeps its text; the line ends of the writing are the writing's own.
    assert_eq!(
        model.elements()[0],
        Element::Comment(Comment::line(" a line\r"))
    );
}

#[test]
fn an_unterminated_string_and_comment_are_reported() {
    let error = BndModel::parse("node A { description = \"open; }\n")
        .expect_err("the string is not closed");
    assert!(
        error
            .diagnostics()
            .iter()
            .any(|d| d.code() == "unterminated-string")
    );
    let error = BndModel::parse("node A { rate_up = 1; }\n/* open\n")
        .expect_err("the comment is not closed");
    assert!(
        error
            .diagnostics()
            .iter()
            .any(|d| d.code() == "unterminated-comment")
    );
}

#[test]
fn an_operator_the_format_does_not_write_is_reported() {
    // A `.cfg` file has the single-character operators only: `&&` is two ands, and the grammar
    // of the configuration has no `&` at all.
    let error = RunConfigModel::parse("A.istate = 1 && 2;\n").expect_err("the operators");
    assert!(
        error
            .diagnostics()
            .iter()
            .any(|d| d.code() == "unexpected-token")
    );
    // In a `.bnd` file `&&` is the and of the format.
    let model = parse_bnd("node A { rate_up = 1 && 2; }\n");
    assert_eq!(
        attribute_expression(&model, "A", "rate_up"),
        &Expression::infix(lit("1"), "&", lit("2"))
    );
}

#[test]
fn the_attribute_value_types_are_typed() {
    let model = parse_bnd("node A { description = \"text\"; rate_up = 1; }\n");
    let node = model.find_node("A").expect("the node");
    assert!(
        node.attribute("description")
            .expect("description")
            .value()
            .as_text()
            .is_some()
    );
    assert!(
        node.attribute("rate_up")
            .expect("rate_up")
            .value()
            .as_expression()
            .is_some()
    );
    assert_eq!(
        node.attribute("rate_up")
            .expect("rate_up")
            .value()
            .as_expression(),
        Some(&lit("1"))
    );
    assert_eq!(
        node.attribute("description").expect("d").value(),
        &AttributeValue::Text("text".into())
    );
}
