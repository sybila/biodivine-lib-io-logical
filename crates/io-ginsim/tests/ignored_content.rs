//! Content outside the handled set: the entries of the archive the model does not read, and the
//! elements inside the document it does not interpret. Both survive the reading, exactly as they
//! were, so that writing a model back gives the archive it came from.

mod common;

use biodivine_lib_io_ginsim::GinsimModel;
use common::*;

/// The perturbations file, in the shape GINsim writes it (corpus model 146).
const MUTANT: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<mutantList>\n\
  <mutant name=\"cln1_delta\">\n\
    <change target=\"Cln2\" min=\"0\" max=\"0\"/>\n\
  </mutant>\n\
</mutantList>\n";

/// A simulation-parameters file, in the shape GINsim writes it.
const REG2DYN: &str = "<simulationParameters nodeOrder=\"A B\">\n\
  <priorityClassList id=\"priorities\">\n\
    <class name=\"class_2\" mode=\"0\" rank=\"1\" content=\"A,+ \"/>\n\
  </priorityClassList>\n\
</simulationParameters>\n";

#[test]
fn every_other_entry_of_the_archive_is_kept_byte_for_byte() {
    let ginml = minimal_ginml();
    let entries = [
        (GINML, ginml.as_str()),
        ("GINsim-data/mutant", MUTANT),
        ("GINsim-data/reg2dyn_parameters", REG2DYN),
        (
            "GINsim-data/biblio",
            "<biblio>\n  <files/>\n  <refs/>\n</biblio>\n",
        ),
    ];
    let bytes = archive(&entries);
    let model = read_ok(&bytes);

    // Every entry is there, in archive order, with its bytes.
    assert_eq!(model.entries().len(), 4);
    for (name, content) in &entries {
        let entry = model.find_entry(name).expect("the entry is kept");
        assert_eq!(entry.name(), *name);
        assert_eq!(
            entry.bytes(),
            content.as_bytes(),
            "the entry `{name}` is kept as bytes"
        );
    }

    // The ignored entries are exactly the ones the model does not read.
    let ignored: Vec<&str> = model.ignored_entries().map(|e| e.name()).collect();
    assert_eq!(
        ignored,
        [
            "GINsim-data/mutant",
            "GINsim-data/reg2dyn_parameters",
            "GINsim-data/biblio"
        ]
    );
}

#[test]
fn unknown_entries_survive_the_read_and_stay_ignored() {
    // An entry the format has never heard of: kept like any other.
    let ginml = minimal_ginml();
    let model = read_ok(&archive(&[
        (GINML, &ginml),
        ("GINsim-data/whatever", "not xml at all, and that is fine"),
    ]));
    assert_eq!(
        model.find_entry("GINsim-data/whatever").unwrap().bytes(),
        b"not xml at all, and that is fine"
    );
    assert_eq!(
        model
            .ignored_entries()
            .map(|e| e.name())
            .collect::<Vec<_>>(),
        ["GINsim-data/whatever"]
    );
}

#[test]
fn unknown_elements_inside_the_document_are_kept_as_ignored_content() {
    let ginml = ginml(
        r#"  <graph id="m" class="regulatory">
    <rel id="r1">
      <relend target="A"/>
    </rel>
    <node id="A" maxvalue="1">
      <attr id="a1" name="kind"><int>42</int></attr>
      <nodevisualsetting x="0" y="0" style=""/>
    </node>
    <node id="B" maxvalue="1"><nodevisualsetting x="0" y="0" style=""/></node>
    <edge id="A:B" from="A" to="B" minvalue="1" sign="positive">
      <edgevisualsetting points="0,0" style=""/>
    </edge>
  </graph>"#,
    );
    let model = read_ok(&archive(&[(GINML, &ginml)]));

    // The `<rel>` beside the nodes of the graph is ignored content of the graph.
    let graph_ignored = model.graph().ignored();
    assert_eq!(graph_ignored.len(), 1);
    assert_eq!(graph_ignored[0].name(), "rel");
    assert_eq!(
        graph_ignored[0]
            .attributes()
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect::<Vec<_>>(),
        [("id", "r1")]
    );
    let relend = graph_ignored[0]
        .child_elements()
        .next()
        .expect("the relend");
    assert_eq!(relend.name(), "relend");
    assert_eq!(
        relend.attributes()[0],
        ("target".to_string(), "A".to_string())
    );

    // The `<attr>` inside the node is ignored content of the node, with its child.
    let a = model.graph().find_variable("A").unwrap();
    assert_eq!(a.ignored().len(), 1);
    assert_eq!(a.ignored()[0].name(), "attr");
    let int = a.ignored()[0].child_elements().next().expect("the int");
    assert_eq!(int.name(), "int");
}

#[test]
fn unknown_elements_beside_the_graph_are_kept_as_ignored_content() {
    let ginml = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE gxl SYSTEM \"http://ginsim.org/GINML_2_2.dtd\">\n\
         <gxl xmlns:xlink=\"http://www.w3.org/1999/xlink\">\n\
         <somethingElse id=\"x\"/>\n\
         <graph id=\"m\" class=\"regulatory\">\n\
           <node id=\"A\" maxvalue=\"1\"><nodevisualsetting x=\"0\" y=\"0\" style=\"\"/></node>\n\
         </graph>\n\
         </gxl>\n";
    let model = read_ok(&archive(&[(GINML, ginml)]));
    let ignored = model.ignored_elements();
    assert_eq!(ignored.len(), 1);
    assert_eq!(ignored[0].name(), "somethingElse");
    assert_eq!(
        ignored[0].attributes()[0],
        ("id".to_string(), "x".to_string())
    );
}

#[test]
fn the_read_model_holds_everything_a_writer_needs() {
    // The read-write cycle that exists before the writer lands: the model is the storage, and
    // every byte of the archive it was read from is in it, so a writer can give the archive back.
    let ginml = minimal_ginml();
    let entries = [
        (GINML, ginml.as_str()),
        (
            "GINsim-data/initialState",
            "<initialStates><initialState name=\"s\" value=\"A;1\"/></initialStates>",
        ),
        ("GINsim-data/mutant", MUTANT),
    ];
    let bytes = archive(&entries);
    let model = GinsimModel::read_bytes(&bytes).expect("reads").into_value();

    // Every entry, name and bytes, in order.
    let kept: Vec<(&str, &[u8])> = model
        .entries()
        .iter()
        .map(|e| (e.name(), e.bytes()))
        .collect();
    assert_eq!(
        kept,
        entries
            .iter()
            .map(|(name, content)| (*name, content.as_bytes()))
            .collect::<Vec<_>>()
    );
    // And the ignored elements of the document are there too.
    assert!(model.graph().ignored().is_empty());
}

#[test]
fn children_the_format_does_not_give_an_element_are_kept_or_reported() {
    // A `<parameter>` and a `<value>` are empty in the format; anything else they hold is kept
    // as ignored content of the node, and a style or an initial state that holds one reports it.
    let ginml = ginml(
        r##"  <graph id="m" class="regulatory">
    <nodestyle name="s"><stray/></nodestyle>
    <node id="A" maxvalue="1">
      <parameter val="1"><strayParameter/></parameter>
      <value val="1"><exp str="B"/><strayValue/></value>
      <nodevisualsetting x="0" y="0" style=""/>
    </node>
    <node id="B" maxvalue="1"><nodevisualsetting x="0" y="0" style=""/></node>
  </graph>"##,
    );
    let parsed = biodivine_lib_io_ginsim::GinsimModel::read_bytes(&archive(&[(GINML, &ginml)]))
        .expect("the model reads with a warning");
    assert_eq!(parsed.warnings().len(), 1);
    assert_eq!(parsed.warnings()[0].code(), "unexpected-element");
    let model = parsed.into_value();
    let a = model.graph().find_variable("A").unwrap();
    // The two stray children are kept as ignored content of the node, in document order.
    let names: Vec<&str> = a.ignored().iter().map(|e| e.name()).collect();
    assert_eq!(names, ["strayParameter", "strayValue"]);
    assert_eq!(a.parameters()[0].value(), 1);
    assert_eq!(a.terms()[0].conditions(), ["B"]);
}

#[test]
fn an_initial_state_that_holds_an_unexpected_element_reports_it() {
    let ginml = minimal_ginml();
    let initial = "<initialStates><initialState name=\"s\" value=\"A;1\"><stray/></initialState></initialStates>";
    let parsed = biodivine_lib_io_ginsim::GinsimModel::read_bytes(&archive(&[
        (GINML, &ginml),
        (INITIAL, initial),
    ]))
    .expect("the model reads with a warning");
    assert!(
        parsed
            .warnings()
            .iter()
            .any(|w| w.code() == "unexpected-element")
    );
    let model = parsed.into_value();
    // The state itself is read: the stray child does not hide the assignment.
    let state = &model.initial_conditions().unwrap().states()[0];
    assert_eq!(state.assignments().len(), 1);
}
