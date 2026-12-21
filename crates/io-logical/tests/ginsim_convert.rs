//! The fixture tests of the GINsim converter: what `to_logical` reads and reports, what
//! `from_logical` writes and reports, and the round trips between the two — on hand-written
//! archives and models, the way `test-inputs` fixtures work in the other format crates.
//!
//! The corpus tests — all 86 GINsim models of the corpus, the comparison with GINsim's own SBML
//! exports and the Boolean encoding comparison — are `ginsim_corpus.rs`.

#![cfg(feature = "ginsim")]

mod common;

use std::collections::BTreeMap;
use std::io::Write;

use biodivine_lib_io_ginsim::GinsimModel;
use biodivine_lib_io_logical::{
    ComparisonOperator, Condition, ConversionOptions, Dynamics, Level, LogicalModel, Regulation,
    Renaming, Sign, Term, UpdateFunction, Variable, VariableName, ginsim,
};
use common::functions_equal;

/// The name the GINsim software gives the model document.
const GINML: &str = "GINsim-data/regulatoryGraph.ginml";
/// The name the GINsim software gives the initial states.
const INITIAL: &str = "GINsim-data/initialState";

/// Builds a `.zginml` archive from `(entry name, entry bytes)` pairs, the way the format crate's
/// own fixtures do.
fn archive(entries: &[(&str, &str)]) -> Vec<u8> {
    let mut cursor = std::io::Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut cursor);
        for (name, content) in entries {
            writer
                .start_file(*name, zip::write::SimpleFileOptions::default())
                .expect("the fixture names are valid");
            writer
                .write_all(content.as_bytes())
                .expect("writing to memory cannot fail");
        }
        writer.finish().expect("the fixture finishes");
    }
    cursor.into_inner()
}

fn read_ok(bytes: &[u8]) -> GinsimModel {
    match GinsimModel::read_bytes(bytes) {
        Ok(parsed) => parsed.into_value(),
        Err(error) => panic!("the fixture should read, but failed with: {error:?}"),
    }
}

/// A graph with one variable per shape the converter meets: an input, an expression rule, a
/// parameter entry, both encodings at once, a base value alone, no rule at all, an input with a
/// vestigial rule, and a multi-valued variable; plus the styles, the annotations, the ignored
/// content and the edges that exercise every report entry.
const FIXTURE_GINML: &str = r##"  <graph id="fixture" class="regulatory" nodeorder="A B C D E F G H">
    <nodestyle id="ns1" background="#ffffff"/>
    <edgestyle id="es1" color="#ff0000"/>
    <node id="A" maxvalue="1" input="true">
      <nodevisualsetting x="0" y="0" style=""/>
    </node>
    <node id="B" maxvalue="2" name="B display">
      <value val="2"><exp str="C:1 | D"/></value>
      <value val="1"><exp str="C:1"/></value>
      <nodevisualsetting x="1" y="2" style=""/>
      <annotation>
        <linklist><link xlink:href="pubmed:1"/></linklist>
        <comment>a note about B</comment>
      </annotation>
    </node>
    <node id="C" maxvalue="1">
      <parameter idActiveInteractions="C:C" val="1"/>
      <nodevisualsetting x="3" y="0" style=""/>
    </node>
    <node id="D" maxvalue="2">
      <value val="2"><exp str="E"/></value>
      <parameter val="1"/>
    </node>
    <node id="E" maxvalue="1" basevalue="1"/>
    <node id="F" maxvalue="1"/>
    <node id="G" maxvalue="1" input="true">
      <value val="1"><exp str="B"/></value>
    </node>
    <node id="H" maxvalue="3">
      <value val="3"><exp str="A:1"/></value>
    </node>
    <edge id="C:C" from="C" to="C" minvalue="1" sign="positive"/>
    <edge id="E:F" from="E" to="F" minvalue="1" sign="negative">
      <annotation>
        <comment>an edge note</comment>
      </annotation>
      <edgevisualsetting points="0,0" style=""/>
    </edge>
    <edge id="A:H" from="A" to="H" minvalue="1" maxvalue="2" sign="positive"/>
    <edge id="B:E" from="B" to="E" minvalue="1" effects="1:positive 2:negative"/>
    <edge id="F:B" from="F" to="B" minvalue="1"/>
    <annotation>
      <linklist><link xlink:href="pubmed:99"/></linklist>
      <comment>the fixture model</comment>
    </annotation>
    <unknown-element attr="1"/>
  </graph>"##;

const FIXTURE_INITIAL: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<initialStates>
  <initialState name="S0" value="A;1 B;0"/>
  <initialState name="S1" value="A;0 B;1 CDH1;1;2"/>
</initialStates>
"#;

fn fixture_model() -> GinsimModel {
    read_ok(&archive(&[
        (
            GINML,
            &format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
                 <!DOCTYPE gxl SYSTEM \"http://gin.univ-mrs.fr/GINsim/GINML_2_1.dtd\">\n\
                 <gxl xmlns:xlink=\"http://www.w3.org/1999/xlink\">\n\
                 {FIXTURE_GINML}\n\
                 </gxl>\n"
            ),
        ),
        (INITIAL, FIXTURE_INITIAL),
        ("GINsim-data/mutant", "mutant bytes"),
        ("GINsim-data/biblio", "biblio bytes"),
    ]))
}

fn names(model: &LogicalModel) -> Vec<String> {
    model
        .variables()
        .iter()
        .map(|variable| variable.identifier().to_string())
        .collect()
}

fn codes(report_entries: &[biodivine_lib_io_logical::ReportEntry]) -> Vec<String> {
    report_entries
        .iter()
        .map(|entry| entry.code().to_string())
        .collect()
}

/// `to_logical` reads the fixture: the variables keep their order, the functions are the ones
/// the rules give, and every shape the common model has no place for is a report entry.
#[test]
fn to_logical_reads_the_fixture_model() {
    let model = fixture_model();
    let conversion = ginsim::to_logical(&model).expect("the fixture converts");
    let logical = conversion.value().clone();
    let report = codes(conversion.report().entries());

    assert_eq!(
        names(&logical),
        ["A", "B", "C", "D", "E", "F", "G", "H"],
        "the variables keep the document order"
    );
    assert_eq!(
        logical
            .find_variable(&VariableName::new("B").unwrap())
            .unwrap()
            .max_level(),
        Level::new(2)
    );
    assert_eq!(
        logical
            .find_variable(&VariableName::new("B").unwrap())
            .unwrap()
            .display_name(),
        Some("B display")
    );
    assert_eq!(
        logical
            .find_variable(&VariableName::new("H").unwrap())
            .unwrap()
            .max_level(),
        Level::new(3)
    );

    // The inputs are inputs; the input with a vestigial rule keeps none.
    let a = VariableName::new("A").unwrap();
    let g = VariableName::new("G").unwrap();
    assert!(logical.is_input(&a));
    assert!(logical.is_input(&g));
    // The variable with no rule and an incoming edge is partially specified.
    let f = VariableName::new("F").unwrap();
    assert!(logical.is_partially_specified(&f));

    // The functions: B from its expressions (C:1 is a level reference — no edge C to B carries
    // an explicit minvalue), C from its parameter entry (the self-edge), D merged from both
    // encodings, E from its base value alone, H over the bounded edge A to H.
    let b = logical
        .find_variable(&VariableName::new("B").unwrap())
        .unwrap();
    let terms = b.update_function().terms().expect("B has a function");
    assert_eq!(terms.len(), 2);
    assert_eq!(terms[0].level(), Level::new(2));
    assert_eq!(terms[1].level(), Level::new(1));
    assert_eq!(b.update_function().default_level(), Some(Level::new(0)));
    let e = logical
        .find_variable(&VariableName::new("E").unwrap())
        .unwrap();
    let e_terms = e
        .update_function()
        .terms()
        .expect("the base value is a function");
    assert_eq!(e_terms.len(), 1);
    assert_eq!(e_terms[0].level(), Level::new(1));
    let h = logical
        .find_variable(&VariableName::new("H").unwrap())
        .unwrap();
    let h_terms = h.update_function().terms().expect("H has a function");
    assert_eq!(h_terms[0].level(), Level::new(3));
    // `A:1` names the edge A to H (explicit minvalue 1, maxvalue 2): A >= 1 and A <= 2.
    assert!(matches!(
        h_terms[0].condition(),
        Condition::And(children) if children.len() == 2
    ));

    // The annotations: a link is a `link` pair, a comment is a note — on the variable and on
    // the model.
    let b_annotations = b.annotations();
    assert_eq!(b_annotations.qualifiers().len(), 1);
    assert_eq!(b_annotations.qualifiers()[0].qualifier(), "link");
    assert_eq!(b_annotations.qualifiers()[0].resource(), "pubmed:1");
    assert_eq!(b_annotations.notes(), ["a note about B"]);
    assert_eq!(logical.annotations().qualifiers().len(), 1);
    assert_eq!(
        logical.annotations().qualifiers()[0].resource(),
        "pubmed:99"
    );
    assert_eq!(logical.annotations().notes(), ["the fixture model"]);

    // The regulations: the endpoints, the threshold (the `minvalue`) and the sign.
    let regulations = logical.regulations();
    assert_eq!(regulations.len(), 5);
    let ah = regulations
        .iter()
        .find(|r| r.source().as_str() == "A" && r.target().as_str() == "H")
        .expect("the edge A to H");
    assert_eq!(ah.threshold(), Some(Level::new(1)));
    assert_eq!(ah.sign(), Sign::Positive);
    let fb = regulations
        .iter()
        .find(|r| r.source().as_str() == "F" && r.target().as_str() == "B")
        .expect("the edge F to B");
    assert_eq!(fb.sign(), Sign::Unknown, "an edge without a sign");

    // Every report entry the fixture holds, and nothing else.
    let mut expected: Vec<String> = vec![
        "graph-identity-dropped".into(),
        "document-type-dropped".into(),
        "node-style-dropped".into(),
        "edge-style-dropped".into(),
        "node-layout-dropped".into(),
        "node-layout-dropped".into(),
        "node-layout-dropped".into(),
        "edge-annotation-dropped".into(),
        "edge-layout-dropped".into(),
        "edge-range-dropped".into(),
        "edge-effects-dropped".into(),
        "ignored-content".into(),
        "non-model-archive-entry".into(),
        "non-model-archive-entry".into(),
        "initial-states-not-representable".into(),
        "malformed-initial-assignment".into(),
        "input-rule-dropped".into(),
        "both-encoding-merged".into(),
        "missing-update-rule".into(),
    ];
    expected.sort();
    let mut found = report;
    found.sort();
    assert_eq!(found, expected, "the report of the fixture conversion");

    // The initial levels are not set: the entry holds two named states.
    for variable in logical.variables() {
        assert_eq!(
            variable.initial_level(),
            None,
            "{} has no initial level",
            variable.identifier()
        );
    }
}

/// A model that exercises every comparison operator and the Boolean structure, converted to
/// GINsim, written, read back, and converted again: the functions survive.
#[test]
fn the_functions_survive_the_round_trip() {
    let a = VariableName::new("a").unwrap();
    let b = VariableName::new("b").unwrap();
    let c = VariableName::new("c").unwrap();
    let mut model = LogicalModel::new();
    let mut a_variable = Variable::new(a.clone());
    a_variable.set_initial_level(Level::new(1)).unwrap();
    model.add_variable(a_variable).unwrap();
    let mut b_variable = Variable::new(b.clone());
    b_variable.set_max_level(Level::new(2)).unwrap();
    b_variable.set_initial_level(Level::new(1)).unwrap();
    model.add_variable(b_variable).unwrap();
    let mut c_variable = Variable::new(c.clone());
    c_variable.set_max_level(Level::new(3)).unwrap();
    model.add_variable(c_variable).unwrap();
    model
        .add_regulation(
            Regulation::new(a.clone(), b.clone())
                .with_sign(Sign::Positive)
                .with_threshold(Level::new(1))
                .with_essentiality(biodivine_lib_io_logical::Essentiality::Yes),
        )
        .unwrap();

    let comparison = |operator: ComparisonOperator, variable: &VariableName, level: u32| {
        Condition::comparison(variable.clone(), operator, Level::new(level))
    };
    // b: level 2 when (a >= 1 and c != 0) or c > 2; level 1 when c == 1; default 0.
    model
        .set_update_function(
            &b,
            UpdateFunction::Specified {
                terms: vec![
                    Term::new(
                        Level::new(2),
                        Condition::and(vec![
                            Condition::Not(Box::new(comparison(ComparisonOperator::Equal, &c, 0))),
                            comparison(ComparisonOperator::GreaterOrEqual, &a, 1),
                        ]),
                    ),
                    Term::new(
                        Level::new(2),
                        comparison(ComparisonOperator::Greater, &c, 2),
                    ),
                    Term::new(Level::new(1), comparison(ComparisonOperator::Equal, &c, 1)),
                ],
                default_level: Level::new(0),
            },
        )
        .unwrap();
    // c: level 3 when b >= 2 or a <= 0; level 1 when b < 2; default 0. (a <= 0 is the constant
    // true for a level-0 minimum; the strict operators exercise the normalisation.)
    model
        .set_update_function(
            &c,
            UpdateFunction::Specified {
                terms: vec![
                    Term::new(
                        Level::new(3),
                        Condition::or(vec![
                            comparison(ComparisonOperator::GreaterOrEqual, &b, 2),
                            comparison(ComparisonOperator::LessOrEqual, &a, 0),
                        ]),
                    ),
                    Term::new(Level::new(1), comparison(ComparisonOperator::Less, &b, 2)),
                ],
                default_level: Level::new(0),
            },
        )
        .unwrap();
    // a is an input: unknown function, nothing regulates it.

    let conversion = ginsim::from_logical(&model, &ConversionOptions::default()).expect("writes");
    let report = codes(conversion.report().entries());
    assert!(
        report.contains(&"regulation-threshold-dropped".to_string()),
        "{report:?}"
    );
    assert!(
        report.contains(&"essentiality-dropped".to_string()),
        "{report:?}"
    );
    let ginsim_model = conversion.into_value();

    // The written model reads back as itself, and the reading is the acceptance of the pair.
    let written = ginsim_model.write_bytes();
    let reread = read_ok(&written);
    assert_eq!(reread, ginsim_model, "the written model round trips");

    // The functions survive: the reference resolution against the edges the conversion created
    // gives the same level in every state.
    let back = ginsim::to_logical(&reread)
        .expect("the written model converts")
        .into_value();
    match functions_equal(&model, &back) {
        Ok(None) => {}
        Ok(Some(variable)) => panic!("the round trip differs at `{variable}`"),
        Err(error) => panic!("the round trip is incomparable: {error}"),
    }

    // The written document holds the expression encoding and the edges the references need.
    let document = std::str::from_utf8(
        reread
            .find_entry(GINML)
            .expect("the written archive holds the model document")
            .bytes(),
    )
    .expect("the written document is UTF-8");
    assert!(document.contains("a:1"), "the reference to the edge a to b");
    assert!(document.contains(r#"input="true""#), "a stays an input");
    // The initial levels: the input's go to the `<input>` element, the others to the state.
    let conditions = reread.initial_conditions().expect("the initial conditions");
    assert_eq!(conditions.states().len(), 1);
    assert_eq!(conditions.inputs().len(), 1);
    assert_eq!(
        conditions.states()[0].assignments()[0].variable(),
        "b",
        "b's initial level is in the state"
    );
    assert_eq!(conditions.inputs()[0].assignments()[0].variable(), "a");
}

/// A name the reference grammar cannot hold is refused by default and rewritten injectively
/// under [`Renaming::Allow`].
#[test]
fn invalid_names_are_refused_and_rewritten() {
    let space = VariableName::new("x y").unwrap();
    let other = VariableName::new("y").unwrap();
    let mut model = LogicalModel::new();
    model.add_variable(Variable::new(space.clone())).unwrap();
    model.add_variable(Variable::new(other.clone())).unwrap();
    model
        .set_update_function(
            &other,
            UpdateFunction::Specified {
                terms: vec![Term::new(
                    Level::new(1),
                    Condition::comparison(
                        space.clone(),
                        ComparisonOperator::GreaterOrEqual,
                        Level::new(1),
                    ),
                )],
                default_level: Level::new(0),
            },
        )
        .unwrap();

    let error = ginsim::from_logical(&model, &ConversionOptions::default())
        .expect_err("a name the grammar cannot hold is refused");
    assert!(
        error
            .entries()
            .iter()
            .any(|entry| entry.code() == "name-not-expressible"),
        "{error}"
    );

    let options = ConversionOptions::new().with_renaming(Renaming::Allow);
    let conversion = ginsim::from_logical(&model, &options).expect("the rewriting writes");
    let report = conversion.report();
    let renamed: Vec<_> = report
        .entries()
        .iter()
        .filter(|entry| entry.code() == "renamed")
        .collect();
    assert_eq!(renamed.len(), 1, "{report:?}");
    let ginsim_model = conversion.into_value();
    let ids: Vec<&str> = ginsim_model
        .graph()
        .variables()
        .iter()
        .map(|variable| variable.id())
        .collect();
    assert_eq!(ids, ["x_y", "y"], "the injective rewrite");
    // The written model reads back, and its reference names the rewritten variable.
    let reread = read_ok(&ginsim_model.write_bytes());
    assert_eq!(reread, ginsim_model);
    let back = ginsim::to_logical(&reread).expect("converts");
    let rewritten_name = VariableName::new("x_y").unwrap();
    let back_model = back.into_value();
    let y = back_model.find_variable(&other).expect("y is there");
    let terms = y.update_function().terms().expect("y has a function");
    assert!(matches!(
        &terms[0].condition(),
        Condition::Comparison { variable, .. } if variable == &rewritten_name
    ));
}

/// The rewrites the dynamics options gate: terms not ordered by descending level, and a default
/// level above 0.
#[test]
fn the_dynamics_options_gate_the_rewrites() {
    let a = VariableName::new("a").unwrap();
    let b = VariableName::new("b").unwrap();
    let mut model = LogicalModel::new();
    model.add_variable(Variable::new(a.clone())).unwrap();
    let mut b_variable = Variable::new(b.clone());
    b_variable.set_max_level(Level::new(2)).unwrap();
    model.add_variable(b_variable).unwrap();
    // The terms in ascending order: the format reads them back by descending level, which
    // changes the winner where two hold.
    model
        .set_update_function(
            &b,
            UpdateFunction::Specified {
                terms: vec![
                    Term::new(
                        Level::new(1),
                        Condition::comparison(
                            a.clone(),
                            ComparisonOperator::GreaterOrEqual,
                            Level::new(1),
                        ),
                    ),
                    Term::new(Level::new(2), Condition::False),
                ],
                default_level: Level::new(0),
            },
        )
        .unwrap();

    let error = ginsim::from_logical(&model, &ConversionOptions::default())
        .expect_err("unordered terms are refused");
    assert!(
        error
            .entries()
            .iter()
            .any(|entry| entry.code() == "terms-not-ordered"),
        "{error}"
    );

    let options = ConversionOptions::new().with_dynamics(Dynamics::Allow);
    let conversion = ginsim::from_logical(&model, &options).expect("the rewrite writes");
    let report = codes(conversion.report().entries());
    assert!(
        report.contains(&"terms-reordered".to_string()),
        "{report:?}"
    );

    // A default level above 0: refused by default, written as a term under Allow.
    let mut defaulted = model.clone();
    defaulted
        .set_update_function(
            &b,
            UpdateFunction::Specified {
                terms: vec![Term::new(
                    Level::new(2),
                    Condition::comparison(
                        a.clone(),
                        ComparisonOperator::GreaterOrEqual,
                        Level::new(1),
                    ),
                )],
                default_level: Level::new(1),
            },
        )
        .unwrap();
    let error = ginsim::from_logical(&defaulted, &ConversionOptions::default())
        .expect_err("a default level above 0 is refused");
    assert!(
        error
            .entries()
            .iter()
            .any(|entry| entry.code() == "default-level-not-expressible"),
        "{error}"
    );
    let conversion = ginsim::from_logical(&defaulted, &options).expect("the rewrite writes");
    let report = codes(conversion.report().entries());
    assert!(
        report.contains(&"default-level-expressed-as-term".to_string()),
        "{report:?}"
    );
    // The level every state selects is unchanged: a >= 1 selects 2, otherwise 1.
    let reread = read_ok(&conversion.clone().into_value().write_bytes());
    let back = ginsim::to_logical(&reread).expect("converts").into_value();
    match functions_equal(&defaulted, &back) {
        Ok(None) => {}
        Ok(Some(variable)) => panic!("the rewrite changes the model at `{variable}`"),
        Err(error) => panic!("the rewrite is incomparable: {error}"),
    }
}

/// A constant condition is written as a tautology or a contradiction and reported; a call of an
/// uninterpreted function and an unknown name are errors.
#[test]
fn constants_calls_and_unknown_names() {
    let a = VariableName::new("a").unwrap();
    let b = VariableName::new("b").unwrap();
    let mut model = LogicalModel::new();
    model.add_variable(Variable::new(a.clone())).unwrap();
    let mut b_variable = Variable::new(b.clone());
    b_variable.set_max_level(Level::new(1)).unwrap();
    model.add_variable(b_variable).unwrap();

    // A constant condition.
    model
        .set_update_function(
            &b,
            UpdateFunction::Specified {
                terms: vec![Term::new(Level::new(1), Condition::True)],
                default_level: Level::new(0),
            },
        )
        .unwrap();
    let conversion = ginsim::from_logical(&model, &ConversionOptions::default()).expect("writes");
    let report = codes(conversion.report().entries());
    assert!(
        report.contains(&"constant-condition".to_string()),
        "{report:?}"
    );
    let reread = read_ok(&conversion.into_value().write_bytes());
    let back = ginsim::to_logical(&reread).expect("converts").into_value();
    match functions_equal(&model, &back) {
        Ok(None) => {}
        Ok(Some(variable)) => panic!("the constant condition differs at `{variable}`"),
        Err(error) => panic!("incomparable: {error}"),
    }

    // A call of an uninterpreted function.
    let mut with_call = model.clone();
    with_call
        .set_update_function(
            &b,
            UpdateFunction::Specified {
                terms: vec![Term::new(
                    Level::new(1),
                    Condition::call("magic", vec![Condition::True]),
                )],
                default_level: Level::new(0),
            },
        )
        .unwrap();
    let error = ginsim::from_logical(&with_call, &ConversionOptions::default())
        .expect_err("a call is refused");
    assert!(
        error
            .entries()
            .iter()
            .any(|entry| entry.code() == "function-not-expressible"),
        "{error}"
    );

    // A condition over a variable the model does not define.
    let mut unknown = model.clone();
    unknown
        .set_update_function(
            &b,
            UpdateFunction::Specified {
                terms: vec![Term::new(
                    Level::new(1),
                    Condition::comparison(
                        VariableName::new("zzz").unwrap(),
                        ComparisonOperator::GreaterOrEqual,
                        Level::new(1),
                    ),
                )],
                default_level: Level::new(0),
            },
        )
        .unwrap();
    let error = ginsim::from_logical(&unknown, &ConversionOptions::default())
        .expect_err("an unknown name is refused");
    assert!(
        error
            .entries()
            .iter()
            .any(|entry| entry.code() == "unknown-variable"),
        "{error}"
    );
}

/// The annotations the format cannot hold are report entries, in both directions.
#[test]
fn unexpressible_annotations_are_reported() {
    let a = VariableName::new("a").unwrap();
    let mut model = LogicalModel::new();
    let mut a_variable = Variable::new(a.clone());
    let mut annotations = biodivine_lib_io_logical::Annotations::new();
    annotations.add_qualifier(biodivine_lib_io_logical::Annotation::new(
        "isVersionOf",
        "http://example.org/v1",
    ));
    annotations.add_note("the first note");
    annotations.add_note("the second note");
    a_variable.set_annotations(annotations);
    model.add_variable(a_variable).unwrap();
    let mut model_annotations = biodivine_lib_io_logical::Annotations::new();
    model_annotations.add_qualifier(biodivine_lib_io_logical::Annotation::new(
        "isVersionOf",
        "http://example.org/model",
    ));
    model_annotations.add_note("a model note");
    model_annotations.add_note("another model note");
    model_annotations.add_creator(biodivine_lib_io_logical::Person::new().with_family("Doe"));
    model.set_annotations(model_annotations);

    let conversion = ginsim::from_logical(&model, &ConversionOptions::default()).expect("writes");
    let report = codes(conversion.report().entries());
    assert!(
        report.contains(&"annotation-unexpressible".to_string()),
        "{report:?}"
    );
    assert!(
        report.contains(&"unknown-model-qualifier".to_string()),
        "{report:?}"
    );
    assert!(
        report.contains(&"model-annotation-unexpressible".to_string()),
        "{report:?}"
    );

    // The link pair and the single note travel the other way: a GINsim annotation becomes a
    // `link` qualifier and a note. (The fixture conversion asserts it; here the round trip of
    // the written model keeps the link.)
    let mut plain = LogicalModel::new();
    let mut variable = Variable::new(a.clone());
    let mut annotations = biodivine_lib_io_logical::Annotations::new();
    annotations.add_qualifier(biodivine_lib_io_logical::Annotation::new(
        "link", "pubmed:7",
    ));
    annotations.add_note("the note");
    variable.set_annotations(annotations);
    plain.add_variable(variable).unwrap();
    let conversion = ginsim::from_logical(&plain, &ConversionOptions::default()).expect("writes");
    assert!(conversion.report().is_empty(), "{:?}", conversion.report());
    let reread = read_ok(&conversion.into_value().write_bytes());
    let back = ginsim::to_logical(&reread).expect("converts").into_value();
    let variable = back.find_variable(&a).unwrap();
    assert_eq!(
        variable.annotations().qualifiers()[0].resource(),
        "pubmed:7"
    );
    assert_eq!(variable.annotations().notes(), ["the note"]);
}

/// The evaluation of a written function over every state, against a direct evaluation of the
/// rules it was written from: the reference encoding means what it says.
#[test]
fn a_written_function_selects_the_levels_it_was_written_for() {
    let a = VariableName::new("a").unwrap();
    let b = VariableName::new("b").unwrap();
    let mut model = LogicalModel::new();
    model.add_variable(Variable::new(a.clone())).unwrap();
    let mut b_variable = Variable::new(b.clone());
    b_variable.set_max_level(Level::new(2)).unwrap();
    model.add_variable(b_variable).unwrap();
    // b: level 2 when a >= 1 and b <= 1 (the strict form of a bounded interval); level 1 when
    // a == 1; default 0.
    model
        .set_update_function(
            &b,
            UpdateFunction::Specified {
                terms: vec![
                    Term::new(
                        Level::new(2),
                        Condition::and(vec![
                            Condition::comparison(
                                a.clone(),
                                ComparisonOperator::GreaterOrEqual,
                                Level::new(1),
                            ),
                            Condition::comparison(
                                b.clone(),
                                ComparisonOperator::LessOrEqual,
                                Level::new(1),
                            ),
                        ]),
                    ),
                    Term::new(
                        Level::new(1),
                        Condition::comparison(a.clone(), ComparisonOperator::Equal, Level::new(1)),
                    ),
                ],
                default_level: Level::new(0),
            },
        )
        .unwrap();
    let conversion = ginsim::from_logical(&model, &ConversionOptions::default()).expect("writes");
    let reread = read_ok(&conversion.into_value().write_bytes());
    let back = ginsim::to_logical(&reread).expect("converts").into_value();
    let b_function = back.find_variable(&b).unwrap().update_function();
    for a_level in 0..=1u32 {
        for b_level in 0..=2u32 {
            let state = BTreeMap::from([("a".to_string(), a_level), ("b".to_string(), b_level)]);
            let expected = if a_level >= 1 && b_level <= 1 {
                2
            } else if a_level == 1 {
                1
            } else {
                0
            };
            let terms = b_function.terms().expect("a function");
            let selected = terms
                .iter()
                .find(|term| {
                    let condition = term.condition();
                    evaluate_condition(condition, &state)
                })
                .map(|term| term.level().value())
                .unwrap_or(0);
            assert_eq!(
                selected, expected,
                "at a = {a_level}, b = {b_level} (via the io-logical condition)"
            );
        }
    }
    // And through the format's own semantics, over the same states.
    let function = reread.update_function("b").expect("b has a function");
    for a_level in 0..=1u32 {
        for b_level in 0..=2u32 {
            let state = BTreeMap::from([("a".to_string(), a_level), ("b".to_string(), b_level)]);
            let expected = if a_level >= 1 && b_level <= 1 {
                2
            } else if a_level == 1 {
                1
            } else {
                0
            };
            assert_eq!(
                function.select(&state),
                expected,
                "at a = {a_level}, b = {b_level} (via the format)"
            );
        }
    }
}

/// Evaluates an io-logical condition over a state of levels.
fn evaluate_condition(condition: &Condition, state: &BTreeMap<String, u32>) -> bool {
    match condition {
        Condition::True => true,
        Condition::False => false,
        Condition::Comparison {
            variable,
            operator,
            level,
        } => {
            let value = state.get(variable.as_str()).copied().unwrap_or(0);
            let level = level.value();
            match operator {
                ComparisonOperator::Less => value < level,
                ComparisonOperator::LessOrEqual => value <= level,
                ComparisonOperator::Equal => value == level,
                ComparisonOperator::GreaterOrEqual => value >= level,
                ComparisonOperator::Greater => value > level,
            }
        }
        Condition::And(conditions) => conditions
            .iter()
            .all(|condition| evaluate_condition(condition, state)),
        Condition::Or(conditions) => conditions
            .iter()
            .any(|condition| evaluate_condition(condition, state)),
        Condition::Not(inner) => !evaluate_condition(inner, state),
        Condition::Call { .. } => panic!("a call has no meaning here"),
    }
}

/// An initial state that assigns a level above the maximum level of its node is a report entry,
/// and the variable keeps no initial level.
#[test]
fn an_initial_level_above_the_maximum_is_reported() {
    let model = read_ok(&archive(&[
        (
            GINML,
            &format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
                 <gxl>\n\
                 {}\n\
                 </gxl>\n",
                r#"  <graph id="m" class="regulatory" nodeorder="A B">
    <node id="A" maxvalue="1"/>
    <node id="B" maxvalue="2"/>
  </graph>"#
            ),
        ),
        (
            INITIAL,
            r#"<?xml version="1.0" encoding="UTF-8"?>
<initialStates>
  <initialState value="A;1 B;5"/>
</initialStates>
"#,
        ),
    ]));
    let conversion = ginsim::to_logical(&model).expect("the fixture converts");
    let logical = conversion.value().clone();
    assert!(
        conversion
            .report()
            .entries()
            .iter()
            .any(|entry| entry.code() == "initial-level-out-of-range"
                && entry.variable().is_some_and(|name| name.as_str() == "B")),
        "the report: {:?}",
        conversion.report().entries()
    );
    assert_eq!(
        logical
            .find_variable(&VariableName::new("B").unwrap())
            .unwrap()
            .initial_level(),
        None
    );
    assert_eq!(
        logical
            .find_variable(&VariableName::new("A").unwrap())
            .unwrap()
            .initial_level(),
        Some(Level::new(1))
    );
}

/// A function whose terms cannot hold selects its default level 0 in every state. A node
/// without a rule is read back without a function — an input is a different function — so the
/// converter writes one term whose condition never holds, as a contradiction over the variable,
/// and reports it.
#[test]
fn a_constant_function_survives_the_round_trip() {
    let a = VariableName::new("a").unwrap();
    let b = VariableName::new("b").unwrap();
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

    let written = ginsim::from_logical(&model, &ConversionOptions::default()).expect("writes");
    let written_codes = codes(written.report().entries());
    assert!(
        written_codes.contains(&"constant-function-expressed-as-contradiction".to_string()),
        "{written_codes:?}"
    );

    let bytes = written.value().write_bytes();
    let reread = GinsimModel::read_bytes(&bytes).expect("reads");
    let back = ginsim::to_logical(&reread.into_value()).expect("reads back");
    let b_variable = back.value().find_variable(&b).unwrap();
    assert!(
        !back.value().is_input(b_variable.identifier()),
        "the constant stayed a function"
    );
    assert!(
        matches!(
            b_variable.update_function(),
            UpdateFunction::Specified { .. }
        ),
        "the constant function is still specified"
    );
    // In every state the function selects level 0: the term never holds.
    let terms = b_variable.update_function().terms().unwrap();
    assert!(!terms.is_empty());
    for level_a in [0, 1] {
        let state: BTreeMap<String, u32> = [("a".to_string(), level_a)].into_iter().collect();
        for term in terms {
            assert!(!condition_holds(term.condition(), &state));
        }
    }
}

/// Whether a condition holds in a state of the two Boolean variables, evaluated directly.
fn condition_holds(
    condition: &biodivine_lib_io_logical::Condition,
    state: &BTreeMap<String, u32>,
) -> bool {
    use biodivine_lib_io_logical::Condition;
    match condition {
        Condition::True => true,
        Condition::False => false,
        Condition::Comparison {
            variable,
            operator,
            level,
        } => {
            let value = state.get(variable.as_str()).copied().unwrap_or(0);
            let bound = level.value();
            match operator {
                biodivine_lib_io_logical::ComparisonOperator::Less => value < bound,
                biodivine_lib_io_logical::ComparisonOperator::LessOrEqual => value <= bound,
                biodivine_lib_io_logical::ComparisonOperator::Equal => value == bound,
                biodivine_lib_io_logical::ComparisonOperator::GreaterOrEqual => value >= bound,
                biodivine_lib_io_logical::ComparisonOperator::Greater => value > bound,
            }
        }
        Condition::And(conditions) => conditions.iter().all(|c| condition_holds(c, state)),
        Condition::Or(conditions) => conditions.iter().any(|c| condition_holds(c, state)),
        Condition::Not(inner) => !condition_holds(inner, state),
        Condition::Call { .. } => panic!("the fixture holds no calls"),
    }
}
