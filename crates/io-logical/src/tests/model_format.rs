use crate::ModelFormat::{self, *};

fn check_contents(cases: &[(&str, Option<ModelFormat>)]) {
    for (text, expected) in cases {
        let actual = ModelFormat::from_content(text.as_bytes());
        assert_eq!(actual, *expected, "{text}");
    }
}

#[test]
fn formats_with_lines_are_recognized_by_the_first_line() {
    check_contents(&[
        ("a -> b\n$b: a\n", Some(Aeon)),
        ("#name: x\n\n  a-|?b", Some(Aeon)),
        ("a -?? b # c = True", Some(Aeon)),
        ("$b: a & !c", Some(Aeon)),
        ("$b: a => c", Some(Aeon)),
        ("$b: a <=> c", Some(Aeon)),
        ("node -> a", Some(Aeon)),
        ("node -| a", Some(Aeon)),
        ("targets, factors\na, b", Some(Bnet)),
        ("# x\n Targets ,functions, probabilities\r\n", Some(Bnet)),
        ("a* = b", Some(Booleannet)),
        ("5: a-b *= c and d", Some(Booleannet)),
        ("a = b = Random # x", Some(Booleannet)),
        ("node = True", Some(Booleannet)),
        ("node *= a", Some(Booleannet)),
        ("\u{FEFF}a = True\r\na* = a", Some(Booleannet)),
        ("node a {\n", Some(MaBoSS)),
        ("/* a -> b\n */ // x\n# y\nNODE a\n{", Some(MaBoSS)),
        ("node a { rate_up = 1; }", Some(MaBoSS)),
        ("/*/ */ node a {", Some(MaBoSS)),
        // The configuration of MaBoSS.
        ("$a = 1;\nb.istate = 0;", None),
        ("node", None),
        ("a = 1", None),
        ("hello, world", None),
        ("", None),
        ("# only a comment", None),
        ("/* not closed\na -> b", None),
    ]);
}

#[test]
fn structured_documents_are_recognized_by_their_root() {
    check_contents(&[
        ("<sbml level=\"3\"/>", Some(Sbml)),
        (
            "<?xml version=\"1.0\"?>\n<!-- <gxl> -->\n<sbml:sbml>",
            Some(Sbml),
        ),
        ("<!DOCTYPE gxl SYSTEM \"a.dtd\">\n<gxl\n>", Some(Ginsim)),
        ("<!--> <foo> --> <sbml/>", Some(Sbml)),
        ("<Model Name=\"x\">", Some(Bma)),
        ("<AnalysisInput>", Some(Bma)),
        (" {\"Model\": {\"Variables\": []}}", Some(Bma)),
        ("{\"a\": 1}", None),
        ("<html/>", None),
        ("<!-- not closed", None),
        ("<?xml version=\"1.0\"?>", None),
    ]);
}

#[test]
fn archives_are_recognized_by_the_names_of_their_files() {
    let archive = |name: &str| [b"PK\x03\x04\xff\x00", name.as_bytes()].concat();
    let cases = [
        ("GINsim-data/regulatoryGraph.ginml", Some(Ginsim)),
        ("xl/workbook.xml", Some(TabularQual)),
        // A text document.
        ("[Content_Types].xml word/document.xml", None),
        ("a.txt", None),
    ];
    for (name, expected) in cases {
        assert_eq!(ModelFormat::from_content(&archive(name)), expected);
    }
    assert_eq!(ModelFormat::from_content(b"\xff\xfe"), None);
}

#[test]
fn files_are_recognized_by_their_names() {
    let cases = [
        ("a/b.aeon", Some(Aeon)),
        ("b.BNET", Some(Bnet)),
        ("b.booleannet", Some(Booleannet)),
        ("b.booleannet.txt", Some(Booleannet)),
        ("b.bnd", Some(MaBoSS)),
        ("b.xlsx", Some(TabularQual)),
        ("Toy_Example_Species.csv", Some(TabularQual)),
        ("Transitions.csv", Some(TabularQual)),
        ("b.zginml", Some(Ginsim)),
        ("b.ginml", Some(Ginsim)),
        ("b.sbml", Some(Sbml)),
        ("b.xml", Some(Sbml)),
        ("b.bma.json", Some(Bma)),
        ("b.txt", None),
        ("b.csv", None),
        ("b.json", None),
        ("b.cfg", None),
        ("aeon", None),
        ("..", None),
    ];
    for (path, expected) in cases {
        assert_eq!(ModelFormat::from_path(path), expected, "{path}");
    }
}

#[test]
fn the_content_is_more_important_than_the_name() {
    let detect = |path, text: &str| ModelFormat::detect(path, text.as_bytes());
    assert_eq!(detect("b.aeon", "a* = b"), Some(Booleannet));
    assert_eq!(detect("b.xml", "<Model/>"), Some(Bma));
    assert_eq!(detect("b.aeon", "# nothing"), Some(Aeon));
    assert_eq!(detect("b.txt", "nothing"), None);
}
