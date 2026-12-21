//! The layout of nodes and edges, in both of the representations the format uses, and the named
//! styles.

mod common;

use biodivine_lib_io_ginsim::{EdgeLayoutKind, NodeLayoutKind};
use common::*;

#[test]
fn the_attributed_layout_of_ginsim_3_is_kept_as_attributes() {
    let ginml = ginml(
        r##"  <graph id="m" class="regulatory">
    <node id="A" maxvalue="1">
      <nodevisualsetting x="923" y="13" style="Node style 15"/>
    </node>
    <node id="B" maxvalue="1">
      <nodevisualsetting x="0" y="0" style=""/>
    </node>
    <edge id="A:B" from="A" to="B" minvalue="1" sign="positive">
      <edgevisualsetting points="940,294" anchor="0.5" style="+ Proven"/>
    </edge>
  </graph>"##,
    );
    let model = read_ok(&archive(&[(GINML, &ginml)]));

    let a = model.graph().find_variable("A").unwrap();
    assert_eq!(a.layout().kind(), NodeLayoutKind::Attributed);
    assert_eq!(a.layout().x(), Some("923"));
    assert_eq!(a.layout().y(), Some("13"));
    assert_eq!(a.layout().style(), Some("Node style 15"));
    // Every attribute stays, including the ones the model does not name.
    let attributes: Vec<(&str, &str)> = a
        .layout()
        .attributes()
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    assert_eq!(
        attributes,
        [("style", "Node style 15"), ("x", "923"), ("y", "13")]
    );

    let edge = &model.graph().edges()[0];
    assert_eq!(edge.layout().kind(), EdgeLayoutKind::Attributed);
    assert_eq!(edge.layout().points(), Some("940,294"));
    assert_eq!(edge.layout().style(), Some("+ Proven"));
}

#[test]
fn the_shaped_layout_of_ginsim_2_is_kept_as_its_shape() {
    let ginml = ginml(
        r##"  <graph id="m" class="regulatory">
    <node id="A" maxvalue="1">
      <nodevisualsetting>
        <rect x="462" y="1156" width="103" height="25" backgroundColor="#ff99ff" foregroundColor="#000000"/>
      </nodevisualsetting>
    </node>
    <node id="B" maxvalue="1">
      <nodevisualsetting>
        <ellipse x="1" y="2" width="3" height="4" backgroundColor="#ffffff" foregroundColor="#000000" textColor="#000000"/>
      </nodevisualsetting>
    </node>
    <node id="C" maxvalue="1">
      <nodevisualsetting>
        <point x="7" y="8"/>
      </nodevisualsetting>
    </node>
    <edge id="A:B" from="A" to="B" minvalue="1" sign="positive">
      <edgevisualsetting>
        <polyline points="513,1168 502,1128" line_style="straight" line_color="#00cc00" line_width="4" routage="manual"/>
      </edgevisualsetting>
    </edge>
  </graph>"##,
    );
    let model = read_ok(&archive(&[(GINML, &ginml)]));

    let a = model.graph().find_variable("A").unwrap();
    assert_eq!(a.layout().kind(), NodeLayoutKind::Rect);
    let geometry = a.layout().shape().expect("a shaped layout has geometry");
    assert_eq!(geometry.x(), Some("462"));
    assert_eq!(geometry.y(), Some("1156"));
    assert_eq!(geometry.width(), Some("103"));
    assert_eq!(geometry.height(), Some("25"));
    assert_eq!(geometry.background_color(), Some("#ff99ff"));
    assert_eq!(geometry.foreground_color(), Some("#000000"));

    let b = model.graph().find_variable("B").unwrap();
    assert_eq!(b.layout().kind(), NodeLayoutKind::Ellipse);
    assert_eq!(b.layout().shape().unwrap().text_color(), Some("#000000"));

    let c = model.graph().find_variable("C").unwrap();
    assert_eq!(c.layout().kind(), NodeLayoutKind::Point);

    let edge = &model.graph().edges()[0];
    assert_eq!(edge.layout().kind(), EdgeLayoutKind::Polyline);
    assert_eq!(edge.layout().points(), Some("513,1168 502,1128"));
    assert_eq!(edge.layout().line_style(), Some("straight"));
    assert_eq!(edge.layout().line_color(), Some("#00cc00"));
    assert_eq!(edge.layout().line_width(), Some("4"));
}

#[test]
fn an_empty_visual_setting_is_an_empty_layout() {
    let ginml = ginml(
        r##"  <graph id="m" class="regulatory">
    <node id="A" maxvalue="1">
      <nodevisualsetting/>
    </node>
  </graph>"##,
    );
    let model = read_ok(&archive(&[(GINML, &ginml)]));
    assert_eq!(
        model.graph().find_variable("A").unwrap().layout().kind(),
        NodeLayoutKind::Empty
    );
}

#[test]
fn the_named_styles_are_kept_with_every_attribute() {
    let ginml = ginml(
        r##"  <graph id="m" class="regulatory">
    <nodestyle background="#ffffff" foreground="#000000" text="#000000" shape="ELLIPSE" width="80" height="45" properties="intermediate:#ffff00 active:#ffc800"/>
    <nodestyle name="Node style" background="#ffff00" foreground="#ffff00" text="#000000" shape="ELLIPSE"/>
    <edgestyle color="#000000" pattern="SIMPLE" line_width="2" properties="positive:#000000 negative:#c80000 dual:#0000c8"/>
    <edgestyle name="Edge style" line_width="3"/>
    <node id="A" maxvalue="1">
      <nodevisualsetting x="0" y="0" style="Node style"/>
    </node>
  </graph>"##,
    );
    let model = read_ok(&archive(&[(GINML, &ginml)]));
    let graph = model.graph();

    assert_eq!(graph.node_styles().len(), 2);
    assert_eq!(graph.node_styles()[0].name(), None);
    assert_eq!(graph.node_styles()[0].shape(), Some("ELLIPSE"));
    assert_eq!(graph.node_styles()[0].width(), Some("80"));
    assert_eq!(
        graph.node_styles()[0].properties(),
        Some("intermediate:#ffff00 active:#ffc800")
    );
    assert_eq!(graph.node_styles()[1].name(), Some("Node style"));

    assert_eq!(graph.edge_styles().len(), 2);
    assert_eq!(graph.edge_styles()[0].color(), Some("#000000"));
    assert_eq!(graph.edge_styles()[0].pattern(), Some("SIMPLE"));
    assert_eq!(graph.edge_styles()[0].line_width(), Some("2"));
    assert_eq!(
        graph.edge_styles()[0].properties(),
        Some("positive:#000000 negative:#c80000 dual:#0000c8")
    );
    assert_eq!(graph.edge_styles()[1].name(), Some("Edge style"));
}
