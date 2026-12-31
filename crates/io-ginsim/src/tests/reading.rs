//! Tests of the content of a model that was read from a document.

use super::{codes, document, read};
use crate::{Annotation, GinsimModel, Sign, XmlNode};

#[test]
fn variables_have_levels_names_and_flags() {
    let model = read(
        r#"<node id="A" maxvalue="2" basevalue="1" name="Gene &lt;A&gt;"/>
           <node id="B-1" input="true" name=""/>
           <node id="_c" input="false"/>"#,
    );
    let [a, b, c] = model.variables() else {
        panic!("expected three variables");
    };
    assert_eq!(
        (a.id(), a.name(), a.max_level()),
        ("A", Some("Gene <A>"), 2)
    );
    assert_eq!((a.base_level(), a.is_input()), (Some(1), false));
    assert_eq!((b.id(), b.name(), b.max_level()), ("B-1", None, 1));
    assert_eq!((b.base_level(), b.is_input()), (None, true));
    assert!(!c.is_input());
    assert_eq!(model.find_variable("B-1"), Some(b));
    assert_eq!(model.find_variable("B"), None);
    assert_eq!(model.id(), Some("g"));
}

#[test]
fn variables_have_the_order_of_the_attribute_nodeorder() {
    for (order, expected) in [
        ("", ["A", "B", "C"]),
        ("C B A", ["C", "B", "A"]),
        // Variables that are not mentioned are at the end, and unknown ones are ignored.
        ("C", ["C", "A", "B"]),
        ("X B B C A", ["B", "C", "A"]),
    ] {
        let text = document("<node id=\"A\"/><node id=\"B\"/><node id=\"C\"/>");
        let text = text.replace("<graph ", &format!("<graph nodeorder=\"{order}\" "));
        let model: GinsimModel = text.parse().expect("valid");
        let ids: Vec<_> = model.variables().iter().map(|v| v.id()).collect();
        assert_eq!(ids, expected, "{order}");
        super::check_writing(&model);
    }
}

#[test]
fn edges_have_levels_signs_and_effects() {
    let model = read(
        r#"<node id="A" maxvalue="3"/><node id="B"/>
           <edge id="A:B:1" from="A" to="B" minvalue="1" maxvalue="2" sign="positive"/>
           <edge from="A" to="B" sign=" negative "/>
           <edge id="B:B" from="B" to="B" effects="1:positive 3:dual"/>
           <edge id="B:A" from="B" to="A" sign="unknown"/>"#,
    );
    let edges = model.edges();
    let facts: Vec<_> = edges
        .iter()
        .map(|e| {
            (
                e.id(),
                e.source(),
                e.target(),
                e.min_level(),
                e.max_level(),
                e.sign(),
            )
        })
        .collect();
    assert_eq!(
        facts,
        [
            (
                Some("A:B:1"),
                "A",
                "B",
                Some(1),
                Some(2),
                Some(Sign::Positive)
            ),
            (None, "A", "B", None, None, Some(Sign::Negative)),
            (Some("B:B"), "B", "B", None, None, None),
            (Some("B:A"), "B", "A", None, None, Some(Sign::Unknown)),
        ]
    );
    let effects: Vec<_> = edges[2].effects().collect();
    assert_eq!(effects, [(1, Sign::Positive), (3, Sign::Dual)]);
    assert_eq!(edges[0].effects().count(), 0);
    assert_eq!(Sign::Dual.to_string(), "dual");
}

#[test]
fn parameters_and_expression_terms_keep_their_order() {
    let model = read(
        r#"<node id="A" maxvalue="2">
             <parameter val="1"/>
             <parameter idActiveInteractions=" A:A  A:A:2 " val="2"/>
             <value val="2"><exp str="A &amp; !A:2"/><exp str="(A"/></value>
             <value val="1"/>
             <value val="0"><exp str="A"/></value>
           </node>"#,
    );
    let variable = &model.variables()[0];
    let parameters: Vec<_> = variable.parameters().collect();
    let facts: Vec<_> = parameters
        .iter()
        .map(|p| (p.level(), p.interactions().len()))
        .collect();
    assert_eq!(facts, [(1, 0), (2, 2)]);
    assert_eq!(parameters[1].interactions(), ["A:A", "A:A:2"]);

    let terms: Vec<_> = variable.expression_terms().collect();
    let facts: Vec<_> = terms
        .iter()
        .map(|t| (t.level(), t.expressions().len()))
        .collect();
    assert_eq!(facts, [(2, 2), (0, 1)]);
    // Invalid expressions are only reported when the update function is computed.
    assert_eq!(terms[0].expressions(), ["A & !A:2", "(A"]);
}

#[test]
fn models_variables_and_edges_have_annotations() {
    let note = r#"<annotation>
        <linklist><link xlink:href="pubmed:1"/><link xlink:href="http://x.org/?a=1&amp;b=2"/></linklist>
        <comment> First.
  Second &lt;b&gt; <![CDATA[<c>]]></comment>
    </annotation>"#;
    let model = read(&format!(
        "<node id=\"A\">{note}</node><edge from=\"A\" to=\"A\">{note}</edge>{note}"
    ));
    let variable = &model.variables()[0];
    for annotation in [
        model.annotation(),
        variable.annotation(),
        model.edges()[0].annotation(),
    ] {
        assert_eq!(annotation.links(), ["pubmed:1", "http://x.org/?a=1&b=2"]);
        assert_eq!(annotation.comment(), " First.\n  Second <b> <c>");
        assert!(!annotation.is_empty());
    }
    assert_eq!(read("<node id=\"A\"/>").annotation(), Annotation::new());
}

#[test]
fn positions_can_be_in_the_layout_or_in_its_shape() {
    for (layout, position) in [
        (
            "<nodevisualsetting x=\"1\" y=\"-2\" style=\"\"/>",
            Some((1, -2)),
        ),
        (
            "<nodevisualsetting><rect x=\"3\" y=\"4\"/></nodevisualsetting>",
            Some((3, 4)),
        ),
        (
            "<nodevisualsetting><ellipse x=\"5\" y=\"6\"/></nodevisualsetting>",
            Some((5, 6)),
        ),
        ("<nodevisualsetting x=\"1\"/>", None),
        ("<nodevisualsetting/>", None),
        ("", None),
    ] {
        let model = read(&format!("<node id=\"A\">{layout}</node>"));
        assert_eq!(model.variables()[0].position(), position, "{layout}");
    }
}

#[test]
fn content_that_is_not_interpreted_is_kept_and_listed() {
    let text = r##"<gxl>
        <graph class="regulatory" id="g" extra="1">
          <nodestyle background="#fff" name="n"/>
          <node id="A" tags="t"><custom a="1"> text <b/> </custom></node>
          <edge from="A" to="A"><edgevisualsetting style="s"><polyline points="1,2"/></edgevisualsetting>
            <attr name="q"/></edge>
          <annotation><other/></annotation>
          loose text
        </graph>
        <foreign/>
    </gxl>"##;
    let model: GinsimModel = text.parse().expect("valid");
    super::check_writing(&model);

    let names = |elements: Vec<&crate::XmlElement>| {
        let names = elements.into_iter().map(|e| e.name().to_owned());
        names.collect::<Vec<_>>()
    };
    let unknown = names(model.unknown_elements().collect());
    assert_eq!(unknown, ["foreign", "nodestyle", "other"]);
    let unknown: Vec<_> = model.unknown_attributes().collect();
    assert_eq!(unknown, [("extra", "1")]);
    let variable = &model.variables()[0];
    assert_eq!(names(variable.unknown_elements().collect()), ["custom"]);
    assert_eq!(
        names(model.edges()[0].unknown_elements().collect()),
        ["attr"]
    );

    assert_eq!(variable.element().attribute("tags"), Some("t"));
    let custom = variable.element().find_child("custom").expect("it is kept");
    assert_eq!(custom.attributes().collect::<Vec<_>>(), [("a", "1")]);
    assert!(
        matches!(custom.children(), [XmlNode::Text(a), XmlNode::Element(_), XmlNode::Text(_)]
        if a == " text ")
    );
    assert_eq!(custom.text(), " text  ");

    let written = model.to_string();
    for kept in [
        "extra=\"1\"",
        "loose text",
        "<polyline points=\"1,2\"/>",
        "#fff",
    ] {
        assert!(written.contains(kept), "{kept}");
    }
}

#[test]
fn namespaces_are_kept() {
    let model: GinsimModel = "<gxl xmlns=\"urn:a\" xmlns:p=\"urn:b\"><graph>\
        <node id=\"A\" p:x=\"1\"><p:y xmlns:q=\"urn:c\" q:z=\"2\"/></node></graph></gxl>"
        .parse()
        .expect("valid");
    super::check_writing(&model);
    let written = model.to_string();
    for kept in [
        "xmlns=\"urn:a\"",
        "xmlns:p=\"urn:b\"",
        "p:x=\"1\"",
        "q:z=\"2\"",
        "xmlns:xlink",
    ] {
        assert!(written.contains(kept), "{kept}");
    }
}

#[test]
fn special_characters_are_escaped() {
    let model = read(
        "<node id=\"A\" name=\"&quot;&#9;&#10;&#13;&amp;'\"><annotation>\
         <comment>a&#13;\n\t]]&gt;</comment></annotation></node>",
    );
    let variable = &model.variables()[0];
    assert_eq!(variable.name(), Some("\"\t\n\r&'"));
    assert_eq!(variable.annotation().comment(), "a\r\n\t]]>");
}

#[test]
fn the_document_type_is_kept() {
    let declaration = "<!DOCTYPE gxl SYSTEM \"http://ginsim.org/GINML_2_1.dtd\">";
    for (start, expected) in [
        ("", None),
        ("<?xml version=\"1.0\"?>\n<!-- a <!DOCTYPE b> -->\n", None),
        (declaration, Some("http://ginsim.org/GINML_2_1.dtd")),
        (
            "\u{FEFF}<?xml version=\"1.0\"?><!-- a --><!DOCTYPE gxl SYSTEM 'a\"b' >",
            Some("a\"b"),
        ),
    ] {
        let text = format!("{start}{}", document(""));
        let parsed = GinsimModel::parse(&text).expect("valid");
        assert_eq!(parsed.warnings(), []);
        let model = parsed.into_value();
        assert_eq!(model.document_type(), expected);
        super::check_writing(&model);
    }
    for declaration in [
        "<!DOCTYPE gxl>",
        "<!DOCTYPE gxl PUBLIC \"a\" \"b\">",
        "<!DOCTYPE gxl [<!ENTITY a \"b\">]>",
        "<!DOCTYPE gxl SYSTEM \"a\" [<!ENTITY a \"b\">]>",
    ] {
        let parsed = GinsimModel::parse(&format!("{declaration}{}", document("")));
        assert_eq!(
            parsed.as_ref().expect("valid").value().document_type(),
            None
        );
        assert_eq!(codes(parsed).1, ["invalid-document-type"], "{declaration}");
    }
}

#[test]
fn other_encodings_are_errors() {
    let text = format!(
        "<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?>{}",
        document("<node id=\"A\" name=\"?\"/>")
    );
    let bytes: Vec<_> = text
        .replace("name=\"?\"", "name=\"\u{e9}\"")
        .chars()
        .map(|c| u8::try_from(c).expect("Latin-1"))
        .collect();
    let error = GinsimModel::read_bytes(&bytes).expect_err("the encoding is not supported");
    assert_eq!(error.first().code(), "invalid-xml");
}

#[test]
fn a_model_is_written_in_a_readable_form() {
    let model = read(
        "<node id=\"A\"><value val=\"1\"><exp str=\"!A\"/></value></node><edge from=\"A\" to=\"A\"/>",
    );
    assert_eq!(
        model.to_string(),
        r#"<?xml version="1.0" encoding="UTF-8"?>
<gxl xmlns:xlink="http://www.w3.org/1999/xlink">
  <graph class="regulatory" id="g" nodeorder="A">
    <node id="A">
      <value val="1">
        <exp str="!A"/>
      </value>
    </node>
    <edge from="A" to="A"/>
  </graph>
</gxl>
"#
    );
}
