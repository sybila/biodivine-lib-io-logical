//! Writing a model: the round trip of the fixtures, the pass-through of the entries the model
//! does not interpret, the preservation of the ignored document content, the editing surface and
//! the invariants of the written document (the document type declaration, the determinism).
//!
//! Every fixture here is hand written (see `common/mod.rs`); the corpus round trip is
//! `roundtrip_corpus.rs`.

mod common;

use common::*;

use biodivine_lib_io_ginsim::{EditError, GinsimModel, Variable};

/// The round trip of the minimal model, and the determinism of the writing.
#[test]
fn the_minimal_model_survives_the_round_trip_and_the_writing_is_deterministic() {
    let model = minimal_model();
    let written = model.write_bytes();
    assert_eq!(
        written,
        model.write_bytes(),
        "two writes must give the same bytes"
    );
    let reread = read_ok(&written);
    assert_eq!(reread, model);
    // The document keeps its declaration and its variables.
    let ginml = std::str::from_utf8(
        reread
            .find_entry(GINML)
            .expect("the written archive holds the model document")
            .bytes(),
    )
    .expect("the written document is UTF-8");
    assert!(ginml.contains(r#"<!DOCTYPE gxl SYSTEM "http://ginsim.org/GINML_2_2.dtd">"#));
    assert_eq!(reread.graph().variables().len(), 2);
    assert_eq!(
        reread.graph().find_variable("A").unwrap().terms()[0].conditions(),
        ["B"]
    );
}

/// Editing and saving preserves the entries the crate does not interpret, byte for byte, and the
/// edited part is the one that changed.
#[test]
fn editing_and_saving_preserves_the_uninterpreted_entries() {
    let ginml = minimal_ginml();
    let archive = archive_with_bytes(&[
        (GINML, ginml.as_bytes().to_vec()),
        ("GINsim-data/mutant", b"<mutants/>\n".to_vec()),
        ("GINsim-data/reg2dyn_parameters", b"key=value\n".to_vec()),
        // A bibliography entry that is not even valid UTF-8: it must pass through as bytes.
        ("GINsim-data/biblio", vec![0xff, 0xfe, 0x00, 0x42]),
    ]);
    let mut model = read_ok(&archive);

    // Edit: add a variable to the graph the model holds.
    model
        .add_variable(
            Variable::builder("C")
                .with_name("C prime")
                .with_max_level(2)
                .build(),
        )
        .expect("the new variable is added");

    let written = model.write_bytes();
    let reread = read_ok(&written);

    // The uninterpreted entries are byte-identical, in the same order, and the document is the
    // only entry that changed.
    assert_eq!(
        reread.entries().len(),
        model.entries().len(),
        "the written archive holds the same entries as the model"
    );
    for name in [
        "GINsim-data/mutant",
        "GINsim-data/reg2dyn_parameters",
        "GINsim-data/biblio",
    ] {
        assert_eq!(
            reread.find_entry(name).expect("the entry survives").bytes(),
            model.find_entry(name).expect("the model keeps it").bytes(),
            "the entry `{name}` must pass through byte for byte"
        );
    }
    // The order of the entries is kept: the document first, then the others.
    let names: Vec<&str> = reread.entries().iter().map(|e| e.name()).collect();
    assert_eq!(
        names,
        [
            GINML,
            "GINsim-data/mutant",
            "GINsim-data/reg2dyn_parameters",
            "GINsim-data/biblio"
        ]
    );

    // The edited part is the one that changed: the new variable is there, with its attributes.
    let c = reread.graph().find_variable("C").expect("the new variable");
    assert_eq!(c.name(), Some("C prime"));
    assert_eq!(c.max_level(), 2);
    assert!(!c.is_input());
    // The graph the model holds is otherwise the one it had.
    assert_eq!(reread.graph().node_order(), ["A", "B", "C"]);
    assert_eq!(reread, model, "the reread model equals the edited one");
}

/// The editing surface refuses what would break an invariant.
#[test]
fn the_editing_surface_refuses_broken_invariants() {
    let mut model = minimal_model();
    let duplicate = model.add_variable(Variable::builder("A").build());
    match duplicate {
        Err(EditError::DuplicateVariable { id }) => assert_eq!(id, "A"),
        other => panic!("a duplicate id must fail, got {other:?}"),
    }
    match model.set_variable_name("NoSuchVariable", Some("x")) {
        Err(EditError::UnknownVariable { id }) => assert_eq!(id, "NoSuchVariable"),
        other => panic!("an unknown id must fail, got {other:?}"),
    }
    // The failed edits changed nothing.
    assert_eq!(model, minimal_model());
}

/// Setting the display name of an existing variable changes exactly that.
#[test]
fn setting_a_display_name_edits_the_model_and_round_trips() {
    let mut model = minimal_model();
    model
        .set_variable_name("A", Some("A renamed"))
        .expect("the variable exists");
    let reread = read_ok(&model.write_bytes());
    assert_eq!(reread, model);
    let a = reread.graph().find_variable("A").unwrap();
    assert_eq!(a.name(), Some("A renamed"));
    let attributes: Vec<(&str, &str)> = a
        .attributes()
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    assert_eq!(
        attributes,
        [("id", "A"), ("maxvalue", "1"), ("name", "A renamed")]
    );
    // Removing the name again.
    let mut model = reread;
    model
        .set_variable_name("A", None)
        .expect("the variable exists");
    let reread = read_ok(&model.write_bytes());
    assert_eq!(reread, model);
    assert_eq!(reread.graph().find_variable("A").unwrap().name(), None);
}

/// A constructed model writes a document that reads back to an equal model, with the default
/// document type declaration.
#[test]
fn a_constructed_model_writes_a_readable_document() {
    let mut model = GinsimModel::new();
    model
        .add_variable(Variable::builder("x").with_max_level(3).as_input().build())
        .expect("the variable is added");
    let written = model.write_bytes();
    let reread = read_ok(&written);
    assert_eq!(reread, model);
    let ginml = std::str::from_utf8(
        reread
            .find_entry("GINsim-data/regulatoryGraph.ginml")
            .expect("the document")
            .bytes(),
    )
    .unwrap();
    assert!(ginml.contains(r#"<!DOCTYPE gxl SYSTEM "http://ginsim.org/GINML_2_2.dtd">"#));
    let x = reread.graph().find_variable("x").unwrap();
    assert!(x.is_input());
    assert_eq!(x.max_level(), 3);
    assert_eq!(reread.model_document(), "GINsim-data/regulatoryGraph.ginml");
}

/// The ignored document content — the elements the model does not interpret, with their text —
/// survives the round trip as the same tree.
#[test]
fn ignored_document_content_survives_the_round_trip() {
    let ginml = ginml(
        r#"  <graph id="m" class="regulatory">
    <unknown graph-attr="v">graph text <inner a="1">deep</inner> tail</unknown>
    <node id="A" maxvalue="1">
      <unknown node-attr="w">node text</unknown>
      <nodevisualsetting x="0" y="0" style=""/>
    </node>
    <edge id="A:A" from="A" to="A" minvalue="1">
      <unknown edge-attr="u"/>
      <edgevisualsetting points="0,0" style=""/>
    </edge>
    <annotation>
      <linklist>
        <link xlink:href="http://example.org/ok"/>
        <strange/>
      </linklist>
      <odd annotation-attr="t">annotation text</odd>
    </annotation>
  </graph>"#,
    );
    let model = read_ok(&archive(&[(GINML, &ginml)]));

    // The reader kept the ignored content.
    assert_eq!(model.graph().ignored().len(), 1);
    assert_eq!(model.graph().ignored()[0].name(), "unknown");
    assert_eq!(
        model.graph().ignored()[0].children()[0],
        biodivine_lib_io_ginsim::IgnoredChild::Text("graph text ".to_string())
    );
    assert_eq!(
        model.graph().find_variable("A").unwrap().ignored()[0].name(),
        "unknown"
    );

    let reread = read_ok(&model.write_bytes());
    assert_eq!(reread, model, "the ignored content survives the round trip");
    // And the written document holds it, with its text.
    let written =
        std::str::from_utf8(reread.find_entry(GINML).expect("the document").bytes()).unwrap();
    assert!(written.contains("graph text"));
    assert!(written.contains("<inner a=\"1\">deep</inner>"));
    assert!(written.contains("annotation text"));
}

/// Both layout representations, the styles, the annotations with their special characters and
/// the values that need XML escaping all survive the round trip.
#[test]
fn layouts_styles_annotations_and_escaped_values_survive_the_round_trip() {
    let ginml = ginml(
        r##"  <graph id="m" class="regulatory" nodeorder="A  B C D">
    <nodestyle name="Outputs" background="#000000" text="#ffffff" height="35"/>
    <edgestyle color="#000000" pattern="SIMPLE" properties="positive:#00c800 negative:#c80000"/>
    <node id="A" maxvalue="2" name="A &quot;quoted&quot; &amp; more">
      <value val="2"><exp str="B &amp; !C | D"/></value>
      <annotation>
        <linklist>
          <link xlink:href="pubmed:1&amp;2"/>
        </linklist>
        <comment>A &lt; b &gt; c
with a new line	 and a tab</comment>
      </annotation>
      <nodevisualsetting x="10" y="20" style="Outputs"/>
    </node>
    <node id="B" maxvalue="1" basevalue="1">
      <parameter val="1" idActiveInteractions="C:B:1"/>
      <nodevisualsetting>
        <rect x="1" y="2" width="95" height="30" backgroundColor="#ccccff"/>
      </nodevisualsetting>
    </node>
    <node id="C" maxvalue="1" input="true">
      <nodevisualsetting><ellipse cx="1" cy="2" rx="3" ry="4"/></nodevisualsetting>
    </node>
    <node id="D" maxvalue="1">
      <nodevisualsetting><point x="5" y="6"/></nodevisualsetting>
    </node>
    <edge id="A:B" from="A" to="B" minvalue="1" maxvalue="2" sign="positive">
      <edgevisualsetting points="1,2 3,4" anchor="0.5" curve="1" style=""/>
    </edge>
    <edge from="C" to="D" minvalue="1">
      <edgevisualsetting>
        <polyline points="1,2 3,4" line_style="solid" line_color="#000000"/>
      </edgevisualsetting>
    </edge>
  </graph>"##,
    );
    let model = read_ok(&archive(&[(GINML, &ginml)]));

    let reread = read_ok(&model.write_bytes());
    assert_eq!(reread, model, "everything survives the round trip");

    // The values that needed escaping read back exactly.
    let a = reread.graph().find_variable("A").unwrap();
    assert_eq!(a.name(), Some("A \"quoted\" & more"));
    assert_eq!(a.terms()[0].conditions(), ["B & !C | D"]);
    assert_eq!(a.annotations().links(), ["pubmed:1&2"]);
    assert_eq!(
        a.annotations().comment(),
        Some("A < b > c\nwith a new line\t and a tab")
    );
    // The nodeorder kept its double space in the attribute, and split into two ids.
    assert_eq!(reread.graph().node_order(), ["A", "B", "C", "D"]);
    let graph_attributes: Vec<(&str, &str)> = reread
        .graph()
        .attributes()
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    assert_eq!(
        graph_attributes,
        [
            ("class", "regulatory"),
            ("id", "m"),
            ("nodeorder", "A  B C D")
        ]
    );
    // The layouts kept their kind and their attributes.
    let b = reread.graph().find_variable("B").unwrap();
    assert_eq!(
        b.layout().kind(),
        biodivine_lib_io_ginsim::NodeLayoutKind::Rect
    );
    assert_eq!(b.layout().shape().unwrap().x(), Some("1"));
    let c = reread.graph().find_variable("C").unwrap();
    assert!(c.is_input());
    assert_eq!(
        c.layout().kind(),
        biodivine_lib_io_ginsim::NodeLayoutKind::Ellipse
    );
    // The edge without an id kept none, and the polyline kept its line style.
    let edges = reread.graph().edges();
    assert_eq!(edges[1].id(), None);
    assert_eq!(
        edges[1].layout().kind(),
        biodivine_lib_io_ginsim::EdgeLayoutKind::Polyline
    );
    assert_eq!(edges[1].layout().line_style(), Some("solid"));
}

/// The initial states pass through byte for byte, read back to the same structured conditions,
/// and keep their warnings.
#[test]
fn the_initial_states_pass_through_and_read_back() {
    let ginml = minimal_ginml();
    let initial = r#"<?xml version="1.0" encoding="UTF-8"?>
<initialStates>
  <initialState name="wild type" value="A;0 B;1"/>
  <initialState name="mutant" value="A;1 B;0"/>
  <input name="ext" value="A;0"/>
</initialStates>
"#;
    let model = read_ok(&archive(&[(GINML, &ginml), (INITIAL, initial)]));
    let conditions = model.initial_conditions().expect("the initial states read");
    assert_eq!(conditions.states().len(), 2);
    assert_eq!(conditions.inputs().len(), 1);

    let written = model.write_bytes();
    // Byte for byte.
    let written_entry = written_entry(&written, INITIAL);
    assert_eq!(written_entry, initial.as_bytes());
    let reread = read_ok(&written);
    assert_eq!(reread, model);
    assert_eq!(
        reread.initial_conditions().unwrap().states()[0].value(),
        "A;0 B;1"
    );
}

/// The empty initial-states entry and the malformed tokens pass through and keep their warnings.
#[test]
fn the_malformed_initial_tokens_pass_through_with_their_warnings() {
    let ginml = minimal_ginml();
    for initial in [
        "<initialStates/>",
        r#"<initialStates><initialState name="odd" value="CDH1;1;2 A;0"/></initialStates>"#,
    ] {
        let parsed = GinsimModel::read_bytes(&archive(&[(GINML, &ginml), (INITIAL, initial)]))
            .expect("the model reads");
        let warnings: Vec<String> = parsed
            .warnings()
            .iter()
            .map(|w| w.code().to_string())
            .collect();
        let model = parsed.into_value();
        let reread_parsed =
            GinsimModel::read_bytes(&model.write_bytes()).expect("the written model reads");
        let reread_warnings: Vec<String> = reread_parsed
            .warnings()
            .iter()
            .map(|w| w.code().to_string())
            .collect();
        assert_eq!(
            reread_warnings, warnings,
            "the warnings survive for `{initial}`"
        );
        assert_eq!(read_ok(&model.write_bytes()), model);
    }
}

/// Every document type identifier the local table knows is written back as it was; an identifier
/// outside the table is kept as written and reported again on the reread (never fetched).
#[test]
fn the_document_type_declarations_survive_the_round_trip() {
    for identifier in [
        "http://ginsim.org/GINML_2_2.dtd",
        "http://gin.univ-mrs.fr/GINsim/GINML_2_1.dtd",
        "file://fr/univmrs/ibdm/GINsim/ressources/GINML_2_1.dtd",
        "http://example.com/unknown.dtd",
    ] {
        let ginml = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <!DOCTYPE gxl SYSTEM \"{identifier}\">\n\
             <gxl xmlns:xlink=\"http://www.w3.org/1999/xlink\">\n\
             \x20 <graph id=\"m\" class=\"regulatory\">\n\
             \x20   <node id=\"A\" maxvalue=\"1\"><nodevisualsetting x=\"0\" y=\"0\" style=\"\"/></node>\n\
             \x20 </graph>\n\
             </gxl>\n"
        );
        let parsed = GinsimModel::read_bytes(&archive(&[(GINML, &ginml)])).expect("it reads");
        let model = parsed.into_value();
        assert_eq!(model.document_type().system_id(), Some(identifier));
        let written = model.write_bytes();
        let document = written_entry(&written, GINML);
        let written_text = std::str::from_utf8(&document).unwrap();
        assert!(
            written_text.contains(&format!(r#"<!DOCTYPE gxl SYSTEM "{identifier}">"#)),
            "the written document declares `{identifier}`"
        );
        let reread = read_ok(&written);
        assert_eq!(reread, model, "the model `{identifier}` round trips");
        assert_eq!(
            reread.document_type().is_resolved(),
            identifier != "http://example.com/unknown.dtd"
        );
    }
}

/// A document without a document type declaration writes one without.
#[test]
fn a_document_without_a_declaration_writes_one_without() {
    let ginml = r#"<?xml version="1.0" encoding="UTF-8"?>
<gxl>
  <graph id="m">
    <node id="A" maxvalue="1"><nodevisualsetting x="0" y="0" style=""/></node>
  </graph>
</gxl>
"#;
    let model = read_ok(&archive(&[(GINML, ginml)]));
    assert_eq!(model.document_type().system_id(), None);
    let written = model.write_bytes();
    let document = written_entry(&written, GINML);
    let text = std::str::from_utf8(&document).unwrap();
    assert!(!text.contains("<!DOCTYPE"));
    assert_eq!(read_ok(&written), model);
}

/// XML comments in the source document are not model content: the reading does not keep them and
/// the writing does not invent them; the model still round trips (this records the reading's
/// choice, it does not ask for the comments back).
#[test]
fn comments_in_the_source_are_not_model_content() {
    let ginml = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE gxl SYSTEM "http://ginsim.org/GINML_2_2.dtd">
<gxl xmlns:xlink="http://www.w3.org/1999/xlink">
  <!-- a comment before the graph -->
  <graph id="m" class="regulatory">
    <!-- a comment inside the graph -->
    <node id="A" maxvalue="1"><nodevisualsetting x="0" y="0" style=""/></node>
  </graph>
</gxl>
"#;
    let model = read_ok(&archive(&[(GINML, ginml)]));
    let written = model.write_bytes();
    let document = written_entry(&written, GINML);
    let text = std::str::from_utf8(&document).unwrap();
    assert!(
        !text.contains("<!--"),
        "the writer does not invent comments"
    );
    assert_eq!(read_ok(&written), model);
}

/// `write_path` writes the archive to the file system and it reads back.
#[test]
fn write_path_writes_a_readable_archive() {
    let model = minimal_model();
    let path = std::env::temp_dir().join(format!(
        "biodivine-ginsim-write-test-{}-{}.zginml",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or(0)
    ));
    model.write_path(&path).expect("the file is written");
    let bytes = std::fs::read(&path).expect("the file reads");
    assert_eq!(bytes, model.write_bytes());
    assert_eq!(read_ok(&bytes), model);
    std::fs::remove_file(&path).expect("the file is removed");
}

/// Reads one entry of a zip archive.
fn written_entry(archive_bytes: &[u8], name: &str) -> Vec<u8> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(archive_bytes))
        .expect("the written archive is a zip");
    let mut file = zip.by_name(name).expect("the entry exists");
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut file, &mut bytes).expect("the entry reads");
    bytes
}

/// A model built entirely through the editing surface — variables with expression terms and
/// annotations, edges, initial conditions and the graph annotation — writes a document that
/// reads back as the same model, and the semantics of the written model resolves its references.
#[test]
fn a_constructed_model_with_rules_and_regulations_round_trips() {
    let mut model = GinsimModel::new();
    model
        .add_variable(
            biodivine_lib_io_ginsim::Variable::builder("A")
                .with_max_level(2)
                .with_annotation_link("pubmed:12345")
                .with_annotation_link("http://example.org/model")
                .with_annotation_comment("the target of B")
                .with_expression_term(1, ["B:1"])
                .with_expression_term(2, ["B:1 | C"])
                .build(),
        )
        .expect("A is new");
    model
        .add_variable(
            biodivine_lib_io_ginsim::Variable::builder("B")
                .with_expression_term(1, ["C"])
                .build(),
        )
        .expect("B is new");
    model
        .add_variable(
            biodivine_lib_io_ginsim::Variable::builder("C")
                .as_input()
                .build(),
        )
        .expect("C is new");
    model
        .add_edge(
            biodivine_lib_io_ginsim::Edge::builder("B", "A")
                .with_id("B:A")
                .with_min_value(1)
                .with_sign(biodivine_lib_io_ginsim::Sign::Positive)
                .build(),
        )
        .expect("B and A exist");
    model
        .add_edge(
            biodivine_lib_io_ginsim::Edge::builder("C", "A")
                .with_id("C:A")
                .with_sign(biodivine_lib_io_ginsim::Sign::Negative)
                .build(),
        )
        .expect("C and A exist");
    model
        .add_edge(
            biodivine_lib_io_ginsim::Edge::builder("C", "B")
                .with_id("C:B")
                .with_min_value(1)
                .with_max_value(1)
                .with_sign(biodivine_lib_io_ginsim::Sign::Positive)
                .build(),
        )
        .expect("C and B exist");
    model.set_graph_annotations(
        vec!["pubmed:999".to_string()],
        Some("the whole model"),
    );
    model.set_initial_conditions(Some(biodivine_lib_io_ginsim::InitialConditions::new(
        vec![biodivine_lib_io_ginsim::InitialCondition::new(
            Some("start"),
            vec![
                ("A".to_string(), 1),
                ("B".to_string(), 0),
                ("C".to_string(), 1),
            ],
        )],
        vec![biodivine_lib_io_ginsim::InitialCondition::new(
            None,
            vec![("C".to_string(), 1)],
        )],
    )));

    let written = model.write_bytes();
    assert_eq!(written, model.write_bytes(), "the writing is deterministic");
    let reread = read_ok(&written);
    assert_eq!(reread, model, "the constructed model round trips");

    // The written document holds the parts the editing surface set.
    let ginml = std::str::from_utf8(
        reread
            .find_entry(GINML)
            .expect("the written archive holds the model document")
            .bytes(),
    )
    .expect("the written document is UTF-8");
    assert!(ginml.contains(r#"<exp str="B:1 | C"/>"#), "{ginml}");
    assert!(ginml.contains("xlink:href=\"pubmed:12345\""), "{ginml}");
    assert!(ginml.contains("<comment>the target of B</comment>"), "{ginml}");
    assert!(ginml.contains(r#"minvalue="1""#), "{ginml}");
    let initial = std::str::from_utf8(
        reread
            .find_entry(INITIAL)
            .expect("the written archive holds the initial states")
            .bytes(),
    )
    .expect("the initial states are UTF-8");
    assert!(initial.contains(r#"name="start" value="A;1 B;0 C;1""#), "{initial}");
    assert!(initial.contains(r#"<input value="C;1"/>"#), "{initial}");

    // The semantics of the written model resolves its references: `B:1` names the edge whose
    // explicit minvalue is 1, and `C` is the level reference at the edge default.
    let function = reread.update_function("A").expect("A has a rule");
    assert_eq!(function.default_level(), 0);
    assert_eq!(function.terms().len(), 2);
    let states: &[(u32, u32, u32)] = &[
        (0, 0, 0),
        (0, 0, 1),
        (0, 1, 0),
        (0, 1, 1),
        (1, 0, 0),
        (1, 0, 1),
        (1, 1, 0),
        (1, 1, 1),
        (2, 0, 0),
        (2, 0, 1),
        (2, 1, 0),
        (2, 1, 1),
    ];
    for (a, b, c) in states {
        let state = std::collections::BTreeMap::from([
            ("A".to_string(), *a),
            ("B".to_string(), *b),
            ("C".to_string(), *c),
        ]);
        // Level 2 when B:1 (B >= 1) or C (C >= 1); level 1 when B:1; otherwise 0.
        let b1 = *b >= 1;
        let c1 = *c >= 1;
        let expected = if b1 || c1 { 2 } else { 0 };
        assert_eq!(
            function.select(&state),
            expected,
            "at A = {a}, B = {b}, C = {c}"
        );
    }
    // The graph annotation and the initial conditions read back.
    assert_eq!(
        reread.graph().annotations().links(),
        ["pubmed:999".to_string()]
    );
    assert_eq!(
        reread.graph().annotations().comment(),
        Some("the whole model")
    );
    let conditions = reread.initial_conditions().expect("the initial conditions");
    assert_eq!(conditions.states().len(), 1);
    assert_eq!(conditions.states()[0].name(), Some("start"));
    assert_eq!(conditions.inputs().len(), 1);
}

/// An edge whose endpoint the graph does not hold is refused.
#[test]
fn add_edge_refuses_unknown_endpoints() {
    let mut model = GinsimModel::new();
    model
        .add_variable(
            biodivine_lib_io_ginsim::Variable::builder("A").build(),
        )
        .expect("A is new");
    let edge = biodivine_lib_io_ginsim::Edge::builder("A", "Ghost").build();
    match model.add_edge(edge) {
        Err(EditError::UnknownVariable { id }) => assert_eq!(id, "Ghost"),
        other => panic!("an edge to a missing variable must be refused, got {other:?}"),
    }
    let edge = biodivine_lib_io_ginsim::Edge::builder("Ghost", "A").build();
    match model.add_edge(edge) {
        Err(EditError::UnknownVariable { id }) => assert_eq!(id, "Ghost"),
        other => panic!("an edge from a missing variable must be refused, got {other:?}"),
    }
    assert!(model.graph().edges().is_empty());
}

/// Replacing the initial conditions of a read model regenerates the entry in place; removing
/// them removes the entry.
#[test]
fn set_initial_conditions_replaces_and_removes_the_entry() {
    let model = minimal_model();
    let mut edited = model.clone();
    edited.set_initial_conditions(Some(
        biodivine_lib_io_ginsim::InitialConditions::new(
            vec![biodivine_lib_io_ginsim::InitialCondition::new(
                None,
                vec![("A".to_string(), 1), ("B".to_string(), 0)],
            )],
            Vec::new(),
        ),
    ));
    let reread = read_ok(&edited.write_bytes());
    assert_eq!(reread, edited);
    let conditions = reread.initial_conditions().expect("the conditions read");
    assert_eq!(conditions.states().len(), 1);
    assert_eq!(conditions.states()[0].value(), "A;1 B;0");

    let mut removed = edited;
    removed.set_initial_conditions(None);
    assert!(removed.initial_conditions().is_none());
    assert!(removed.find_entry(INITIAL).is_none());
    let reread = read_ok(&removed.write_bytes());
    assert_eq!(reread, removed);
    assert!(reread.initial_conditions().is_none());
}
