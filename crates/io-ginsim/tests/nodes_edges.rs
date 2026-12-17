//! Nodes and edges: every attribute the format gives them, the effects, and the edges between
//! the same nodes more than once.

mod common;

use biodivine_lib_io_ginsim::Sign;
use common::*;

#[test]
fn nodes_carry_their_attributes_and_keep_document_order() {
    let ginml = ginml(
        r#"  <graph id="m" class="regulatory" nodeorder="Z A M">
    <node id="Z" maxvalue="3" name="Zed">
      <nodevisualsetting x="1" y="2" style=""/>
    </node>
    <node id="A" maxvalue="1" input="true" basevalue="0">
      <nodevisualsetting x="3" y="4" style=""/>
    </node>
    <node id="M" maxvalue="1">
      <nodevisualsetting x="5" y="6" style=""/>
    </node>
  </graph>"#,
    );
    let model = read_ok(&archive(&[(GINML, &ginml)]));
    let graph = model.graph();

    // The variables keep the document order, not the node order.
    let ids: Vec<&str> = graph.variables().iter().map(|v| v.id()).collect();
    assert_eq!(ids, ["Z", "A", "M"]);
    // The node order is kept as its own list.
    assert_eq!(graph.node_order(), ["Z", "A", "M"]);

    let z = graph.find_variable("Z").unwrap();
    assert_eq!(z.name(), Some("Zed"));
    assert_eq!(z.max_level(), 3);
    assert_eq!(z.base_value(), None);
    assert!(!z.is_input());

    let a = graph.find_variable("A").unwrap();
    assert_eq!(a.name(), None);
    assert_eq!(a.max_level(), 1);
    assert!(a.is_input());
    assert_eq!(a.base_value(), Some(0));

    assert_eq!(graph.find_variable("nope"), None);
    assert_eq!(graph.id(), "m");
    assert_eq!(graph.class(), Some("regulatory"));
}

#[test]
fn a_max_value_of_two_makes_the_variable_multi_valued() {
    let ginml = ginml(
        r#"  <graph id="m" class="regulatory">
    <node id="A" maxvalue="2">
      <nodevisualsetting x="0" y="0" style=""/>
    </node>
  </graph>"#,
    );
    let model = read_ok(&archive(&[(GINML, &ginml)]));
    assert_eq!(model.graph().find_variable("A").unwrap().max_level(), 2);
}

#[test]
fn edges_carry_their_attributes_and_their_effects() {
    let ginml = ginml(
        r#"  <graph id="m" class="regulatory">
    <node id="A" maxvalue="2"><nodevisualsetting x="0" y="0" style=""/></node>
    <node id="B" maxvalue="2"><nodevisualsetting x="0" y="0" style=""/></node>
    <node id="C" maxvalue="2"><nodevisualsetting x="0" y="0" style=""/></node>
    <edge id="A:B" from="A" to="B" minvalue="1" maxvalue="2" sign="positive">
      <edgevisualsetting points="0,0" style=""/>
    </edge>
    <edge id="A:C:1" from="A" to="C" minvalue="1" sign="negative">
      <edgevisualsetting points="0,0" style=""/>
    </edge>
    <edge id="A:C:2" from="A" to="C" minvalue="2" sign="dual">
      <edgevisualsetting points="0,0" style=""/>
    </edge>
    <edge id="Bin:Bap" from="B" to="C" effects="1:positive 2:unknown">
      <edgevisualsetting points="0,0" style=""/>
    </edge>
  </graph>"#,
    );
    let model = read_ok(&archive(&[(GINML, &ginml)]));
    let edges = model.graph().edges();
    assert_eq!(edges.len(), 4);

    let ab = &edges[0];
    assert_eq!(ab.id(), Some("A:B"));
    assert_eq!(ab.source(), "A");
    assert_eq!(ab.target(), "B");
    assert_eq!(ab.min_value(), Some(1));
    assert_eq!(ab.max_value(), Some(2));
    assert_eq!(ab.sign(), Some(Sign::Positive));
    assert!(ab.effects().is_empty());

    // Two edges between the same pair of nodes: both are kept, each with its identity.
    let ac1 = &edges[1];
    let ac2 = &edges[2];
    assert_eq!((ac1.source(), ac1.target()), (ac2.source(), ac2.target()));
    assert_eq!(ac1.id(), Some("A:C:1"));
    assert_eq!(ac2.id(), Some("A:C:2"));
    assert_eq!(ac1.min_value(), Some(1));
    assert_eq!(ac2.min_value(), Some(2));
    assert_eq!(ac1.sign(), Some(Sign::Negative));
    assert_eq!(ac2.sign(), Some(Sign::Dual));
    // An edge without a maxvalue keeps none: the format leaves the level unbounded.
    assert_eq!(ac1.max_value(), None);

    // The effects shape: a per-level sign, in the order the attribute wrote them.
    let effects_edge = &edges[3];
    assert_eq!(effects_edge.sign(), None);
    let effects: Vec<(u32, Sign)> = effects_edge
        .effects()
        .iter()
        .map(|e| (e.level(), e.sign()))
        .collect();
    assert_eq!(effects, [(1, Sign::Positive), (2, Sign::Unknown)]);
}

#[test]
fn an_edge_without_an_id_is_kept_without_one() {
    let ginml = ginml(
        r#"  <graph id="m" class="regulatory">
    <node id="A" maxvalue="1"><nodevisualsetting x="0" y="0" style=""/></node>
    <node id="B" maxvalue="1"><nodevisualsetting x="0" y="0" style=""/></node>
    <edge from="A" to="B" minvalue="1" sign="positive">
      <edgevisualsetting points="0,0" style=""/>
    </edge>
  </graph>"#,
    );
    let model = read_ok(&archive(&[(GINML, &ginml)]));
    assert_eq!(model.graph().edges()[0].id(), None);
}

#[test]
fn an_edge_without_endpoints_is_an_error_that_names_it() {
    let ginml = ginml(
        r#"  <graph id="m" class="regulatory">
    <node id="A" maxvalue="1"><nodevisualsetting x="0" y="0" style=""/></node>
    <edge id="A:?2" from="A" sign="positive">
      <edgevisualsetting points="0,0" style=""/>
    </edge>
  </graph>"#,
    );
    let error = biodivine_lib_io_ginsim::GinsimModel::read_bytes(&archive(&[(GINML, &ginml)]))
        .expect_err("an edge without a target cannot be keyed");
    assert!(
        error
            .diagnostics()
            .iter()
            .any(|d| d.code() == "invalid-document" && d.message().contains("`to`"))
    );
}

#[test]
fn a_node_without_an_id_is_an_error() {
    let ginml = ginml(
        r#"  <graph id="m" class="regulatory">
    <node maxvalue="1"><nodevisualsetting x="0" y="0" style=""/></node>
  </graph>"#,
    );
    let error = biodivine_lib_io_ginsim::GinsimModel::read_bytes(&archive(&[(GINML, &ginml)]))
        .expect_err("a node without an id cannot be keyed");
    assert!(
        error
            .diagnostics()
            .iter()
            .any(|d| d.code() == "invalid-document" && d.message().contains("id"))
    );
}

#[test]
fn a_level_that_is_not_a_number_is_a_warning_and_the_default_is_read() {
    let ginml = ginml(
        r#"  <graph id="m" class="regulatory">
    <node id="A" maxvalue="high">
      <nodevisualsetting x="0" y="0" style=""/>
    </node>
  </graph>"#,
    );
    let parsed = biodivine_lib_io_ginsim::GinsimModel::read_bytes(&archive(&[(GINML, &ginml)]))
        .expect("the model reads with a warning");
    assert_eq!(parsed.warnings().len(), 1);
    assert_eq!(parsed.warnings()[0].code(), "invalid-level");
    let model = parsed.into_value();
    // The format default is read, and the attribute stays as written.
    assert_eq!(model.graph().find_variable("A").unwrap().max_level(), 1);
    let attributes: Vec<(&str, &str)> = model
        .graph()
        .find_variable("A")
        .unwrap()
        .attributes()
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    assert_eq!(attributes, [("id", "A"), ("maxvalue", "high")]);
}

#[test]
fn a_sign_the_format_does_not_define_is_a_warning() {
    let ginml = ginml(
        r#"  <graph id="m" class="regulatory">
    <node id="A" maxvalue="1"><nodevisualsetting x="0" y="0" style=""/></node>
    <node id="B" maxvalue="1"><nodevisualsetting x="0" y="0" style=""/></node>
    <edge id="A:B" from="A" to="B" minvalue="1" sign="sometimes">
      <edgevisualsetting points="0,0" style=""/>
    </edge>
  </graph>"#,
    );
    let parsed = biodivine_lib_io_ginsim::GinsimModel::read_bytes(&archive(&[(GINML, &ginml)]))
        .expect("the model reads with a warning");
    assert_eq!(parsed.warnings()[0].code(), "invalid-sign");
    assert_eq!(parsed.into_value().graph().edges()[0].sign(), None);
}

#[test]
fn an_effects_pair_the_format_does_not_define_is_a_warning() {
    let ginml = ginml(
        r#"  <graph id="m" class="regulatory">
    <node id="A" maxvalue="2"><nodevisualsetting x="0" y="0" style=""/></node>
    <node id="B" maxvalue="2"><nodevisualsetting x="0" y="0" style=""/></node>
    <edge id="A:B" from="A" to="B" effects="1:positive maybe 3:nope">
      <edgevisualsetting points="0,0" style=""/>
    </edge>
  </graph>"#,
    );
    let parsed = biodivine_lib_io_ginsim::GinsimModel::read_bytes(&archive(&[(GINML, &ginml)]))
        .expect("the model reads with warnings");
    assert_eq!(parsed.warnings().len(), 2);
    assert!(
        parsed
            .warnings()
            .iter()
            .all(|w| w.code() == "invalid-effects")
    );
    let model = parsed.into_value();
    // The one well-formed pair is read; the other two are warnings and stay in the attribute.
    assert_eq!(
        model.graph().edges()[0]
            .effects()
            .iter()
            .map(|e| (e.level(), e.sign()))
            .collect::<Vec<_>>(),
        [(1, Sign::Positive)]
    );
}
