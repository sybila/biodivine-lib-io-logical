//! The format detection: every format is recognised from its content, the extension is the
//! fallback, and a wrong extension does not matter. The fixtures are hand-written.

use std::io::Write;
use std::path::Path;

use biodivine_lib_io_logical::ModelFormat;

const AEON: &str = "# a model\na -> b\n$b: !a\n";
const BNET: &str = "targets, factors\nb, a\n";
const BOOLEANNET: &str = "# ranks\na* = not b\nb = True\n";
const MABOSS: &str = "// a MaBoSS network\nnode a {\n  logic = !b;\n  rate_up = @logic ? $u : 0;\n  rate_down = @logic ? 0 : $u;\n}\n";
const SBML: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<sbml level=\"3\" version=\"5\" \
     xmlns=\"http://www.sbml.org/sbml/level3/version1/core\" \
     xmlns:qual=\"http://www.sbml.org/sbml/level3/version1/qual/version1\">\n  <model id=\"m\"/>\n\
     </sbml>\n";
const BMA_JSON: &str = r#"{"Model": {"Name": "", "Variables": [
  {"Id": 0, "Name": "a", "RangeFrom": 0, "RangeTo": 1, "Formula": "1"}]}}"#;
const BMA_XML: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<AnalysisInput ModelName=\"n\">\
     <Variables><Variable Id=\"0\"><Name>a</Name><RangeFrom>0</RangeFrom><RangeTo>1</RangeTo>\
     <Function>1</Function></Variable></Variables></AnalysisInput>";

/// Builds the bytes of a zip archive holding the given entries.
fn zip_bytes(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut buffer = std::io::Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut buffer);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        for (name, bytes) in entries {
            writer.start_file(*name, options).unwrap();
            writer.write_all(bytes).unwrap();
        }
        writer.finish().unwrap();
    }
    buffer.into_inner()
}

#[test]
fn the_three_boolean_text_formats_are_detected_from_content() {
    assert_eq!(ModelFormat::from_content(AEON), Some(ModelFormat::Aeon));
    assert_eq!(ModelFormat::from_content(BNET), Some(ModelFormat::Bnet));
    assert_eq!(
        ModelFormat::from_content(BOOLEANNET),
        Some(ModelFormat::Booleannet)
    );
}

#[test]
fn a_maboss_network_is_detected_from_its_node_declarations() {
    // The `//` comment opens the file; the node declarations decide.
    assert_eq!(ModelFormat::from_content(MABOSS), Some(ModelFormat::MaBoSS));
    // The keyword is not case-sensitive, and the brace may sit on the declaration line.
    assert_eq!(
        ModelFormat::from_content("Node a {\n  logic = a;\n}\n"),
        Some(ModelFormat::MaBoSS)
    );
    // A block comment before the declaration is skipped.
    assert_eq!(
        ModelFormat::from_content("/* a network */\nnode a {\n  logic = a;\n}\n"),
        Some(ModelFormat::MaBoSS)
    );
}

#[test]
fn an_sbml_document_is_detected_by_its_root_element() {
    assert_eq!(ModelFormat::from_content(SBML), Some(ModelFormat::Sbml));
    // A doctype before the root element does not hide it.
    let with_doctype = format!("<?xml version=\"1.0\"?>\n<!DOCTYPE sbml SYSTEM \"x.dtd\">\n{SBML}");
    assert_eq!(
        ModelFormat::from_content(&with_doctype),
        Some(ModelFormat::Sbml)
    );
}

#[test]
fn a_bma_model_is_detected_from_its_json_or_its_xml() {
    assert_eq!(ModelFormat::from_content(BMA_JSON), Some(ModelFormat::Bma));
    assert_eq!(ModelFormat::from_content(BMA_XML), Some(ModelFormat::Bma));
    // The spelling this workspace writes.
    assert_eq!(
        ModelFormat::from_content("<Model Name=\"n\"><Variables/></Model>"),
        Some(ModelFormat::Bma)
    );
    // A JSON object that is not a BMA model is no format.
    assert_eq!(ModelFormat::from_content("{\"hello\": 1}"), None);
}

#[test]
fn a_ginsim_archive_is_detected_by_its_zip_content() {
    let archive = zip_bytes(&[("GINsim-data/regulatoryGraph.ginml", b"<gxl/>")]);
    assert_eq!(ModelFormat::from_bytes(&archive), Some(ModelFormat::Ginsim));
    assert_eq!(
        ModelFormat::detect_bytes(Some(Path::new("mystery.bin")), &archive),
        Some(ModelFormat::Ginsim)
    );
}

#[test]
fn an_xlsx_workbook_is_detected_by_its_zip_content() {
    let workbook = zip_bytes(&[("[Content_Types].xml", b"<Types/>")]);
    assert_eq!(
        ModelFormat::from_bytes(&workbook),
        Some(ModelFormat::TabularQual)
    );
}

#[test]
fn a_tabular_qual_csv_is_detected_by_its_file_name() {
    assert_eq!(
        ModelFormat::from_path(Path::new("Example_Species.csv")),
        Some(ModelFormat::TabularQual)
    );
    assert_eq!(
        ModelFormat::from_path(Path::new("csv/Example_Transitions.csv")),
        Some(ModelFormat::TabularQual)
    );
    // An ordinary CSV is no format.
    assert_eq!(ModelFormat::from_path(Path::new("data.csv")), None);
    // `.xml` suggests the workspace's XML model format, SBML ...
    assert_eq!(
        ModelFormat::from_path(Path::new("model.xml")),
        Some(ModelFormat::Sbml)
    );
    // ... but a BMA XML document is recognized by its content inside a `.xml` file.
    assert_eq!(
        ModelFormat::detect(Some(Path::new("model.xml")), BMA_XML),
        Some(ModelFormat::Bma)
    );
}

#[test]
fn a_bma_json_file_is_detected_by_its_file_name() {
    assert_eq!(
        ModelFormat::from_path(Path::new("model.bma.json")),
        Some(ModelFormat::Bma)
    );
    assert_eq!(ModelFormat::from_path(Path::new("model.json")), None);
}

#[test]
fn the_extension_falls_back_when_the_content_says_nothing() {
    assert_eq!(
        ModelFormat::detect_bytes(Some(Path::new("model.zginml")), b""),
        Some(ModelFormat::Ginsim)
    );
    assert_eq!(
        ModelFormat::detect_bytes(Some(Path::new("model.xlsx")), b""),
        Some(ModelFormat::TabularQual)
    );
    assert_eq!(
        ModelFormat::detect_bytes(Some(Path::new("model.bnd")), b"// only a comment\n"),
        Some(ModelFormat::MaBoSS)
    );
    assert_eq!(
        ModelFormat::detect_bytes(Some(Path::new("model.sbml")), b"<!-- nothing -->\n"),
        Some(ModelFormat::Sbml)
    );
    assert_eq!(
        ModelFormat::detect_bytes(Some(Path::new("model.aeon")), b""),
        Some(ModelFormat::Aeon)
    );
}

#[test]
fn the_content_wins_over_a_wrong_extension() {
    assert_eq!(
        ModelFormat::detect_bytes(Some(Path::new("model.aeon")), BNET.as_bytes()),
        Some(ModelFormat::Bnet)
    );
    assert_eq!(
        ModelFormat::detect_bytes(Some(Path::new("mystery.txt")), SBML.as_bytes()),
        Some(ModelFormat::Sbml)
    );
    assert_eq!(
        ModelFormat::detect(Some(Path::new("wrong.bnet")), MABOSS),
        Some(ModelFormat::MaBoSS)
    );
}

#[test]
fn unknown_content_is_no_format() {
    assert_eq!(ModelFormat::from_content("hello, world\n"), None);
    assert_eq!(ModelFormat::from_bytes(b"\x80\x81 not utf-8"), None);
    assert_eq!(ModelFormat::from_bytes(b"PK\x03\x04unknown zip"), None);
    assert_eq!(ModelFormat::detect(None, "hello"), None);
    assert_eq!(ModelFormat::detect_bytes(None, b"hello"), None);
    // An XML document of no known format is no format either.
    assert_eq!(ModelFormat::from_content("<html><body/></html>"), None);
}
