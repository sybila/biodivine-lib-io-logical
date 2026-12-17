//! The two kinds of update function: the expression rules (`<value>` with `<exp>`) and the
//! parameter entries (`<parameter>` with `idActiveInteractions`), and both at once.

mod common;

use common::*;

#[test]
fn expression_rules_keep_level_order_and_their_expressions() {
    let ginml = ginml(
        r#"  <graph id="m" class="regulatory">
    <node id="A" maxvalue="3">
      <value val="1"><exp str="B &amp; !C"/></value>
      <value val="2">
        <exp str="B"/>
        <exp str="C"/>
      </value>
      <value val="0"><exp str="!B &amp; !C"/></value>
      <nodevisualsetting x="0" y="0" style=""/>
    </node>
    <node id="B" maxvalue="1"><nodevisualsetting x="0" y="0" style=""/></node>
    <node id="C" maxvalue="1"><nodevisualsetting x="0" y="0" style=""/></node>
  </graph>"#,
    );
    let model = read_ok(&archive(&[(GINML, &ginml)]));
    let a = model.graph().find_variable("A").unwrap();
    // The document order, not the level order.
    let levels: Vec<u32> = a.terms().iter().map(|t| t.level()).collect();
    assert_eq!(levels, [1, 2, 0]);
    assert_eq!(a.terms()[0].conditions(), ["B & !C"]);
    // More than one expression per level: the format allows it, the model keeps them all.
    assert_eq!(a.terms()[1].conditions(), ["B", "C"]);
    assert_eq!(a.terms()[2].conditions(), ["!B & !C"]);
    assert!(a.parameters().is_empty());
}

#[test]
fn parameter_entries_keep_their_interactions_and_their_levels() {
    let ginml = ginml(
        r#"  <graph id="m" class="regulatory">
    <node id="A" maxvalue="2">
      <parameter idActiveInteractions=" B:A:1" val="1"/>
      <parameter idActiveInteractions=" B:A:2" val="2"/>
      <parameter val="0"/>
      <nodevisualsetting x="0" y="0" style=""/>
    </node>
    <node id="B" maxvalue="1"><nodevisualsetting x="0" y="0" style=""/></node>
    <edge id="B:A:1" from="B" to="A" minvalue="1" sign="positive">
      <edgevisualsetting points="0,0" style=""/>
    </edge>
    <edge id="B:A:2" from="B" to="A" minvalue="2" sign="positive">
      <edgevisualsetting points="0,0" style=""/>
    </edge>
  </graph>"#,
    );
    let model = read_ok(&archive(&[(GINML, &ginml)]));
    let a = model.graph().find_variable("A").unwrap();
    assert!(a.terms().is_empty());
    let entries: Vec<(Option<&str>, u32)> = a
        .parameters()
        .iter()
        .map(|p| (p.active_interactions(), p.value()))
        .collect();
    assert_eq!(
        entries,
        [(Some(" B:A:1"), 1), (Some(" B:A:2"), 2), (None, 0),]
    );
}

#[test]
fn a_node_can_carry_both_kinds_of_rule_at_once() {
    let ginml = ginml(
        r#"  <graph id="m" class="regulatory">
    <node id="A" maxvalue="2">
      <parameter idActiveInteractions=" B:A" val="2"/>
      <value val="1"><exp str="B"/></value>
      <nodevisualsetting x="0" y="0" style=""/>
    </node>
    <node id="B" maxvalue="1"><nodevisualsetting x="0" y="0" style=""/></node>
    <edge id="B:A" from="B" to="A" minvalue="1" sign="positive">
      <edgevisualsetting points="0,0" style=""/>
    </edge>
  </graph>"#,
    );
    let model = read_ok(&archive(&[(GINML, &ginml)]));
    let a = model.graph().find_variable("A").unwrap();
    assert_eq!(a.parameters().len(), 1);
    assert_eq!(a.terms().len(), 1);
}

#[test]
fn an_expression_without_its_text_is_a_warning() {
    let ginml = ginml(
        r#"  <graph id="m" class="regulatory">
    <node id="A" maxvalue="1">
      <value val="1"><exp/></value>
      <nodevisualsetting x="0" y="0" style=""/>
    </node>
  </graph>"#,
    );
    let parsed = biodivine_lib_io_ginsim::GinsimModel::read_bytes(&archive(&[(GINML, &ginml)]))
        .expect("the model reads with a warning");
    assert_eq!(parsed.warnings()[0].code(), "invalid-expression-term");
    assert!(
        parsed
            .into_value()
            .graph()
            .find_variable("A")
            .unwrap()
            .terms()
            .is_empty()
    );
}

#[test]
fn an_empty_expression_list_is_not_a_term() {
    let ginml = ginml(
        r#"  <graph id="m" class="regulatory">
    <node id="A" maxvalue="1">
      <value val="1"></value>
      <nodevisualsetting x="0" y="0" style=""/>
    </node>
  </graph>"#,
    );
    let model = read_ok(&archive(&[(GINML, &ginml)]));
    assert!(model.graph().find_variable("A").unwrap().terms().is_empty());
}
