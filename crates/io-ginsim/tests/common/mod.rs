//! The fixtures of the test suites: small archives built in memory, from the pieces the tests
//! name. Every fixture here is hand-written; the corpus tests read the real archives from
//! `BIODIVINE_CORPUS`.
//!
//! Each integration test compiles this module on its own, so a fixture one suite does not use
//! would be dead code there; the allow is for that, and nothing else.

#![allow(dead_code)]

use std::io::Write;

use biodivine_lib_io_ginsim::GinsimModel;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

/// The name the GINsim software gives the model document.
pub const GINML: &str = "GINsim-data/regulatoryGraph.ginml";
/// The name the GINsim software gives the initial states.
pub const INITIAL: &str = "GINsim-data/initialState";

/// Builds an archive from `(entry name, entry bytes)` pairs, in order.
pub fn archive(entries: &[(&str, &str)]) -> Vec<u8> {
    archive_with_bytes(
        &entries
            .iter()
            .map(|(n, c)| (*n, c.as_bytes().to_vec()))
            .collect::<Vec<_>>(),
    )
}

/// Builds an archive from `(entry name, entry bytes)` pairs, in order.
pub fn archive_with_bytes(entries: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut cursor = std::io::Cursor::new(Vec::new());
    {
        let mut writer = ZipWriter::new(&mut cursor);
        for (name, content) in entries {
            writer
                .start_file(*name, SimpleFileOptions::default())
                .expect("the fixture names are valid");
            writer
                .write_all(content)
                .expect("writing to memory cannot fail");
        }
        writer.finish().expect("the fixture finishes");
    }
    cursor.into_inner()
}

/// A `.ginml` document with the given graph content, carrying the GINML 2.2 declaration.
pub fn ginml(graph: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE gxl SYSTEM \"http://ginsim.org/GINML_2_2.dtd\">\n\
         <gxl xmlns:xlink=\"http://www.w3.org/1999/xlink\">\n\
         {graph}\n\
         </gxl>\n"
    )
}

/// A minimal but complete document: two Boolean variables and one positive regulation.
pub fn minimal_ginml() -> String {
    ginml(
        r#"  <graph id="m" class="regulatory" nodeorder="A B">
    <node id="A" maxvalue="1">
      <value val="1"><exp str="B"/></value>
      <nodevisualsetting x="0" y="0" style=""/>
    </node>
    <node id="B" maxvalue="1">
      <nodevisualsetting x="10" y="20" style=""/>
    </node>
    <edge id="B:A" from="B" to="A" minvalue="1" sign="positive">
      <edgevisualsetting points="0,0" style=""/>
    </edge>
  </graph>"#,
    )
}

/// Reads the minimal model and panics with the diagnostics when it does not read.
pub fn minimal_model() -> GinsimModel {
    read_ok(&archive(&[(GINML, &minimal_ginml())]))
}

/// Reads an archive and fails the test with every diagnostic when it does not read.
pub fn read_ok(bytes: &[u8]) -> GinsimModel {
    match GinsimModel::read_bytes(bytes) {
        Ok(parsed) => parsed.into_value(),
        Err(e) => panic!("the fixture should read, but failed with: {e:?}"),
    }
}
