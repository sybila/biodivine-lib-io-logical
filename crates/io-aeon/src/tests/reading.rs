//! Tests of reading valid files, and of writing them again.

use super::{function, name, read};
use crate::{AeonModel, Expression, Sign, Span, VariableName};

/// Reads one update function, and returns it as it is written.
fn rewrite(function: &str) -> String {
    let written = read(&format!("$x: {function}\n")).to_string();
    let written = written.strip_prefix("$x: ").expect("a function");
    written.trim_end().to_owned()
}

/// Reads one annotation, and returns its path, its value, and the line as it is written.
fn annotation(line: &str) -> (Vec<String>, String, String) {
    let model = read(line);
    let annotation = model.annotations().next().expect("an annotation");
    (
        annotation.path().to_vec(),
        annotation.value().to_owned(),
        annotation.to_string(),
    )
}

#[test]
fn the_order_of_the_file_is_kept() {
    let text = "# one\nz -> b\n$b: z & !f(a, z)\n#!key:value\nb -| z\n#two\n$a: true\n";
    let model = read(text);
    assert_eq!(model.to_string(), text);
    let variables: Vec<_> = model.variables().map(VariableName::as_str).collect();
    assert_eq!(variables, ["z", "b", "a"]);
    assert_eq!(model.comments().collect::<Vec<_>>(), [" one", "two"]);
    assert_eq!(
        model.find_update_function(&name("a")).map(|f| f.function()),
        Some(&function("true"))
    );
    assert_eq!(model.find_update_function(&name("z")), None);
}

#[test]
fn every_kind_of_regulation_is_read() {
    for (text, sign, is_observable) in [
        ("a -> b", Sign::Positive, true),
        ("a -| b", Sign::Negative, true),
        ("a -? b", Sign::Unknown, true),
        ("a ->? b", Sign::Positive, false),
        ("a -|? b", Sign::Negative, false),
        ("a -?? b", Sign::Unknown, false),
    ] {
        let model = read(text);
        let regulation = model.regulations().next().expect("a regulation");
        assert_eq!(regulation.source(), &name("a"));
        assert_eq!(regulation.target(), &name("b"));
        assert_eq!(regulation.sign(), sign);
        assert_eq!(regulation.is_observable(), is_observable);
        assert_eq!(regulation.to_string(), text);
        // The spaces are optional.
        assert_eq!(read(&text.replace(' ', "")), model);
    }
}

#[test]
fn whitespace_and_line_ends_do_not_matter() {
    let expected = read("a -> b\n# x \n$b: f(a)\n");
    for text in [
        "\u{FEFF}a -> b\r\n# x \r\n$b: f(a)",
        "a -> b\r# x \r$b: f(a)\r",
        "\n\n  a->b\t\n \t\n\t# x \n  $  b  :f ( a )  \n\n",
    ] {
        assert_eq!(read(text), expected, "{text:?}");
    }
    assert_eq!(read(""), AeonModel::new());
}

#[test]
fn names_are_the_same_everywhere() {
    let text = "a{1} -> β\n1a -| 23\n{ -> _\n$β: a{1} & f{2}(²)\n$true1: 00\n";
    let model = read(text);
    assert_eq!(model.to_string(), text);
    let names: Vec<_> = model.variables().map(VariableName::as_str).collect();
    assert_eq!(names, ["a{1}", "β", "1a", "23", "{", "_", "true1"]);
}

#[test]
fn operators_group_as_in_the_reference_implementation() {
    // Each text means the same as the one with parentheses.
    for (text, grouped) in [
        ("a ^ b ^ c", "a ^ (b ^ c)"),
        ("a => b => c", "a => (b => c)"),
        ("a <=> b <=> c", "a <=> (b <=> c)"),
        ("a & b ^ c", "a & (b ^ c)"),
        ("a | b & c", "a | (b & c)"),
        ("a => b | c", "a => (b | c)"),
        ("a <=> b => c", "a <=> (b => c)"),
        ("!a ^ b", "(!a) ^ b"),
        (
            "a & b | c => d ^ e <=> f",
            "(((a & b) | c) => (d ^ e)) <=> f",
        ),
    ] {
        assert_eq!(function(text), function(grouped));
        assert_eq!(rewrite(grouped), text);
    }
    for text in ["(a ^ b) ^ c", "(a => b) => c", "(a & b) ^ c", "!(a ^ b)"] {
        assert_eq!(rewrite(text), text);
    }
    let [a, b, c] = ["a", "b", "c"].map(|name| Expression::identifier(name, Span::new(0, 1)));
    let expected = Expression::infix(a, "=>", Expression::infix(b, "=>", c));
    assert_eq!(function("a => b => c"), expected);
}

#[test]
fn redundant_parentheses_are_not_kept() {
    assert_eq!(rewrite("((b|c))&  !(d)"), "(b | c) & !d");
    assert_eq!(rewrite("(b & c) & (d & e)"), "b & c & d & e");
    assert_eq!(rewrite("f((a), g((b)), h( ))"), "f(a, g(b), h())");
    let nested = "(".repeat(60_000) + "b" + &")".repeat(60_000);
    assert_eq!(rewrite(&nested), "b");
}

#[test]
fn long_chains_are_accepted() {
    let chain = format!("{}a", "a & ".repeat(100_000));
    assert_eq!(rewrite(&chain), chain);
}

#[test]
fn constants_are_kept() {
    for text in ["1", "0 | true & false", "f(1, true)"] {
        assert_eq!(rewrite(text), text);
    }
    // The other spelling is accepted with a warning.
    let text = "$a: True | !f(False)\n";
    let parsed = AeonModel::parse(text).expect("valid");
    let warnings = parsed.warnings().iter();
    let warnings: Vec<_> = warnings
        .map(|w| format!("{} {}", w.code(), w.position()))
        .collect();
    assert_eq!(
        warnings,
        [
            "constant-outside-grammar 1:5",
            "constant-outside-grammar 1:15"
        ]
    );
    assert_eq!(parsed.value().to_string(), text);
}

#[test]
fn uninterpreted_functions_have_a_consistent_arity() {
    // The parentheses of a function without arguments are optional.
    read("$a: p & p() & q(a, 1)\n$b: q(p, q(a, b)) | p\n");
    // The name can be a variable that is declared later.
    read("$a: b\nb -> a\n");
}

#[test]
fn annotations_have_a_path_and_a_value() {
    for (line, path, value, written) in [
        ("#! key : value", &["key"][..], "value", "#!key:value"),
        ("  #!a:b_1: x y ", &["a", "b_1"], "x y", "#!a:b_1:x y"),
        ("#!flag", &[], "flag", "#!flag"),
        ("#!a:b:", &["a", "b"], "", "#!a:b:"),
        ("#!", &[], "", "#!"),
        ("#! :", &[""], "", "#!:"),
        ("#!``:x", &[""], "x", "#!:x"),
        ("#! `a:b` : x", &["a:b"], "x", "#!`a:b`:x"),
        ("#! ` a` :x", &[" a"], "x", "#!` a`:x"),
        ("#!`word`:x", &["word"], "x", "#!word:x"),
        ("#!é:x", &[], "é:x", "#!#`é:x`#"),
        ("#!`a:x", &[], "`a:x", "#!#``a:x`#"),
        ("#!`a`b:x", &[], "`a`b:x", "#!#``a`b:x`#"),
        ("#!k:#`x: y`#", &["k"], "x: y", "#!k:#`x: y`#"),
        ("#!k:#` x `#", &["k"], " x ", "#!k:#` x `#"),
        ("#!k:#`x`#", &["k"], "x", "#!k:x"),
        ("#!k:#``#", &["k"], "", "#!k:"),
        ("#!k:#``#``#`#", &["k"], "`#``#", "#!k:`#``#"),
        ("#!k:#`#`x`#`#", &["k"], "#`x`#", "#!k:#`#`x`#`#"),
        // The start and the end of the escape cannot share a character.
        ("#!k:#`#", &["k"], "#`#", "#!k:#`#`#`#"),
    ] {
        let path = path.iter().map(|key| (*key).to_owned()).collect();
        let expected = (path, value.to_owned(), written.to_owned());
        assert_eq!(annotation(line), expected, "{line}");
    }
}

#[test]
fn comments_are_kept_exactly() {
    let text = "#\n# !x\n## $a: b \t\n";
    let model = read(text);
    assert_eq!(model.to_string(), text);
    assert_eq!(
        model.comments().collect::<Vec<_>>(),
        ["", " !x", "# $a: b \t"]
    );
}

#[test]
fn large_models_are_read_quickly() {
    use std::fmt::Write;
    let mut text = String::new();
    for i in 0..20_000 {
        writeln!(text, "v{i} -> v{}\n$v{i}: v{i} & f{i}(v1)", i + 1).expect("a string");
    }
    writeln!(text, "#!{}", "key:".repeat(50_000)).expect("a string");
    assert_eq!(read(&text).variables().count(), 20_001);
}
