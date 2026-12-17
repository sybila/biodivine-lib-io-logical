//! Annotations on the graph, the nodes and the edges: their links and their comments.

mod common;

use common::*;

#[test]
fn annotations_carry_links_and_comments_on_every_element() {
    let ginml = ginml(
        r#"  <graph id="m" class="regulatory">
    <annotation>
      <linklist>
        <link xlink:href="http://example.org/model"/>
        <link xlink:href="pubmed:12345"/>
      </linklist>
      <comment>The whole model.</comment>
    </annotation>
    <node id="A" maxvalue="1">
      <annotation>
        <linklist>
          <link xlink:href="http://www.uniprot.org/uniprot/Q00362"/>
        </linklist>
        <comment>Type 2A phosphatase.
Queralt et al. (2006).</comment>
      </annotation>
      <nodevisualsetting x="0" y="0" style=""/>
    </node>
    <node id="B" maxvalue="1"><nodevisualsetting x="0" y="0" style=""/></node>
    <edge id="A:B" from="A" to="B" minvalue="1" sign="positive">
      <annotation>
        <linklist>
          <link xlink:href="http://example.org/interaction"/>
        </linklist>
      </annotation>
      <edgevisualsetting points="0,0" style=""/>
    </edge>
  </graph>"#,
    );
    let model = read_ok(&archive(&[(GINML, &ginml)]));

    let graph_annotations = model.graph().annotations();
    assert_eq!(
        graph_annotations.links(),
        ["http://example.org/model", "pubmed:12345"]
    );
    assert_eq!(graph_annotations.comment(), Some("The whole model."));

    let a = model.graph().find_variable("A").unwrap();
    assert_eq!(
        a.annotations().links(),
        ["http://www.uniprot.org/uniprot/Q00362"]
    );
    assert_eq!(
        a.annotations().comment(),
        Some("Type 2A phosphatase.\nQueralt et al. (2006).")
    );

    let edge = &model.graph().edges()[0];
    assert_eq!(
        edge.annotations().links(),
        ["http://example.org/interaction"]
    );
    assert_eq!(edge.annotations().comment(), None);

    let b = model.graph().find_variable("B").unwrap();
    assert!(b.annotations().is_empty());
}

#[test]
fn a_link_without_a_target_is_a_warning_and_the_link_stays_without_one() {
    let ginml = ginml(
        r#"  <graph id="m" class="regulatory">
    <node id="A" maxvalue="1">
      <annotation>
        <linklist>
          <link/>
          <link xlink:href="http://example.org/ok"/>
        </linklist>
      </annotation>
      <nodevisualsetting x="0" y="0" style=""/>
    </node>
  </graph>"#,
    );
    let parsed = biodivine_lib_io_ginsim::GinsimModel::read_bytes(&archive(&[(GINML, &ginml)]))
        .expect("the model reads with a warning");
    assert_eq!(parsed.warnings()[0].code(), "invalid-annotation");
    let a = parsed
        .into_value()
        .graph()
        .find_variable("A")
        .unwrap()
        .clone();
    assert_eq!(a.annotations().links(), ["http://example.org/ok"]);
}
