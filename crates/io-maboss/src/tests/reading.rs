//! Tests of reading and writing valid files.

use super::{config, network};
use crate::{BndModel, Comment, Element, NodeItem, RunConfigElement, dialect};

/// The expression of an attribute as it is written.
fn written(text: &str) -> String {
    let network = network(&format!("node A {{ a = {text}; }}"));
    let node = network.nodes().next().expect("there is a node");
    dialect().print_expression(node.expression("a").expect("there is an expression"))
}

#[test]
fn all_spellings_of_an_operator_are_the_same() {
    for (text, expected) in [
        ("A AND B && C and D & E", "A & B & C & D & E"),
        ("A or B || C | D", "A | B | C | D"),
        ("A XOR B Xor C ^ D", "A ^ B ^ C ^ D"),
        ("NOT A & not !B", "!A & !!B"),
        ("NOTA & ORB", "NOTA & ORB"),
        ("1AND 2.OR .5", "1 & 2. | .5"),
        ("- + -1 - -2e-3", "-+-1 - -2e-3"),
        ("log(A,2)+f()", "log(A, 2) + f()"),
    ] {
        assert_eq!(written(text), expected);
    }
}

#[test]
fn operators_have_the_precedence_of_maboss() {
    // Every line has the grouping of the text without parentheses.
    for (text, grouped) in [
        ("A ? B : C ? D : E", "A ? B : (C ? D : E)"),
        ("A ? B ? C : D : E", "A ? (B ? C : D) : E"),
        ("A ^ B ? C ^ D : E ^ F", "(A ^ B) ? (C ^ D) : (E ^ F)"),
        ("A ^ B | C ^ D", "(A ^ (B | C)) ^ D"),
        ("A | B & C", "A | (B & C)"),
        ("A & B == C != D", "A & ((B == C) != D)"),
        ("A == B < C >= D", "A == ((B < C) >= D)"),
        ("A < B + C - D", "A < ((B + C) - D)"),
        ("A - B * C / D", "A - ((B * C) / D)"),
        ("!A * -B", "(!A) * (-B)"),
        ("!A == B", "(!A) == B"),
    ] {
        assert_eq!(written(text), written(grouped));
        assert_eq!(written(text), text);
    }
    for text in [
        "(A ^ B) | C",
        "A - (B - C)",
        "!(A & B)",
        "(A ? B : C) ? D : E",
    ] {
        assert_eq!(written(text), text);
    }
}

#[test]
fn nodes_keep_all_attributes() {
    let text = "NODE A { logic=B; description = \"a \\\"B\\\"; } \\\\ // \\t\\q\"; logic = !B; }";
    let network = network(text);
    let node = network.find_node("A").expect("there is a node");
    let names: Vec<&str> = node.attributes().map(|a| a.name()).collect();
    assert_eq!(names, ["logic", "description", "logic"]);
    // The last expression is valid.
    assert_eq!(node.expression("logic"), Some(&super::expression("!B")));
    assert_eq!(node.text("description"), Some("a \"B\"; } \\ // \t\\q"));
    assert_eq!(node.text("logic"), None);
    assert_eq!(node.expression("description"), None);
}

#[test]
fn escape_sequences_in_strings_are_replaced() {
    let text = r#"node A { a = "\a\b\f\n\r\t\v\'\"\\\x"; b = "
"; }"#;
    let network = network(text);
    let node = network.find_node("A").expect("there is a node");
    let expected = "\u{7}\u{8}\u{c}\n\r\t\u{b}'\"\\\\x";
    assert_eq!(node.text("a"), Some(expected));
    assert_eq!(node.text("b"), Some("\n"));
}

#[test]
fn the_short_form_of_a_node_needs_no_semicolon() {
    let nodes = "A : B & C\nB , log(C) (\n)C : A ? $x : -1. D:!A;E,(A)\nnode F {}\nG : A NOT";
    // The last line is not valid, so it is only used to find the end of `F`.
    let nodes = nodes.strip_suffix("G : A NOT").expect("the text has it");
    let error = nodes
        .parse::<BndModel>()
        .expect_err("a group cannot follow a call");
    assert_eq!(error.first().position().to_string(), "2:12");

    let nodes = nodes.replace(" (\n)", " ");
    let expected = "node A {\n  logic = B & C;\n}\nnode B {\n  logic = log(C);\n}\n\
                    node C {\n  logic = A ? $x : -1.;\n}\nnode D {\n  logic = !A;\n}\n\
                    node E {\n  logic = A;\n}\nnode F {\n}\n";
    assert_eq!(network(&nodes).to_string(), expected);
}

#[test]
fn the_header_of_a_bnet_file_is_ignored() {
    let network = network("targets, factors\nA, B AND C\nB, 1");
    let names: Vec<&str> = network.nodes().map(|node| node.name()).collect();
    assert_eq!(names, ["A", "B"]);
    // With a colon, it is a node.
    assert_eq!(self::network("targets : factors;").nodes().count(), 1);
}

#[test]
fn a_node_can_have_the_name_of_a_population_setting() {
    let text = "custom_pop_output.istate = 1;\n";
    assert_eq!(config(text).to_string(), text);
}

#[test]
fn comments_are_kept_after_the_part_that_contains_them() {
    let text = "#1\n/*2*/ node /*3*/ A { //4\n#5\na = /*6*/ B // é ; }\n; /*8\n8*/ b = 1; } B : C\n\
                # 9\n & D //10";
    let network = network(text);
    let text = |comment: &Comment| comment.text().to_owned();
    let outside = network
        .elements()
        .iter()
        .filter_map(|element| match element {
            Element::Comment(comment) => Some(text(comment)),
            Element::Node(_) => None,
        });
    assert_eq!(outside.collect::<Vec<_>>(), ["1", "2", " 9", "10"]);
    let node = network.find_node("A").expect("there is a node");
    let inside = node.items().iter().map(|item| match item {
        NodeItem::Comment(comment) => text(comment),
        NodeItem::Attribute(attribute) => attribute.name().to_owned(),
    });
    let expected = ["3", "4", "5", "a", "6", " é ; }", "8\n8", "b"];
    assert_eq!(inside.collect::<Vec<_>>(), expected);
}

#[test]
fn both_forms_of_an_annotation_are_the_same_comment() {
    let expected = "//#!name:A\nnode A {\n  //#!variable:A:key:value\n}\n//#!\n//!text\n";
    let text = "#!name:A\nnode A {\n#!variable:A:key:value\n}\n#!\n//!text";
    assert_eq!(network(text).to_string(), expected);
    assert_eq!(network(text), network(expected));
}

#[test]
fn a_config_has_all_declarations() {
    let text = "$a = 1;\nmax_time = $a * 1e2;\nA.istate = -1;\nA.schedule = 20: 0.1, .5: $a ? 1 : 0;\n\
                [A, B].istate = 0.5 [0, 1], (1 - $a) [($a), 1];\n// end\n";
    let config = config(text);
    assert_eq!(config.to_string(), text.replace("($a)", "$a"));

    assert_eq!(config.parameters().next().unwrap().name(), "a");
    let setting = config.settings().next().unwrap();
    assert_eq!(setting.key(), "max_time");
    assert_eq!(setting.value(), &super::config_expression("$a * 1e2"));
    let attribute = config.node_attributes().next().unwrap();
    assert_eq!((attribute.node(), attribute.name()), ("A", "istate"));
    assert_eq!(attribute.value(), &super::config_expression("-1"));
    let schedule = config.schedules().next().unwrap();
    assert_eq!((schedule.node(), schedule.name()), ("A", "schedule"));
    let times: Vec<&str> = schedule.entries().iter().map(|e| e.time()).collect();
    assert_eq!(times, ["20", ".5"]);
    assert_eq!(
        schedule.entries()[0].value(),
        &super::config_expression("0.1")
    );
    let group = config.istate_groups().next().unwrap();
    assert_eq!(group.nodes(), ["A", "B"]);
    assert_eq!(
        group.terms()[0].probability(),
        &super::config_expression("0.5")
    );
    assert_eq!(group.terms()[1].states().len(), 2);
}

#[test]
fn a_config_has_its_own_words_and_numbers() {
    // The words `AND` and `node` are only reserved in a `.bnd` file, and `#` is not a comment.
    let config = config("a = TRUE;;b = !false; c = 1.5e3; and.node = f(1, 2) < 3 ^ 1 ? 2 : 3;");
    let expected = "a = TRUE;\nb = !false;\nc = 1.5e3;\nand.node = f(1, 2) < 3 ^ 1 ? 2 : 3;\n";
    assert_eq!(config.to_string(), expected);
}

#[test]
fn comments_of_a_config_are_kept_after_the_declaration() {
    let config = config("/*1*/ $a /*2*/ = 1 // $b = 2;\n; //\"3\n");
    let comments = config
        .elements()
        .iter()
        .filter_map(|element| match element {
            RunConfigElement::Comment(comment) => Some(comment.text()),
            _ => None,
        });
    assert_eq!(comments.collect::<Vec<_>>(), ["1", "2", " $b = 2;", "\"3"]);
}

#[test]
fn all_line_ends_and_a_byte_order_mark_are_accepted() {
    let text = "// é\n#c\nnode A {\n a = B; // d\n}\n/*\n*/B : A";
    let expected = network(text);
    for line_end in ["\r\n", "\r"] {
        let other = text.replace('\n', line_end);
        let written = network(&other).to_string().replace(line_end, "\n");
        assert_eq!(written, expected.to_string());
    }
    assert_eq!(network(&format!("\u{feff}{text}")), expected);
    assert_eq!(network(""), BndModel::new());
}
