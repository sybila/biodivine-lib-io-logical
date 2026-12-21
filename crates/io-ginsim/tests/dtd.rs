//! The document type declarations: the three the format writes resolve against the local table,
//! every other identifier is refused — and nothing is ever fetched.
//!
//! The proof structure, following the acceptance criterion:
//!
//! 1. the reader resolves every declaration through the [`DtdResolver`] it holds (the recording
//!    resolver below counts the calls: a declaration bypasses the counter only if the reader ever
//!    resolves one without asking);
//! 2. the default resolver answers from a local table and refuses every other identifier — the
//!    refusal path is exercised by a fixture that the reader reports;
//! 3. the crate has no dependency that could fetch anything (the manifest check below), so there
//!    is no code path left that could contact the network.

mod common;

use std::sync::{Arc, Mutex};

use biodivine_lib_io_ginsim::{
    BundledGinmlDtds, DtdResolver, GinmlVersion, GinsimModel, ReadOptions, ResolvedDocumentType,
};
use common::*;

/// A resolver that records every question it is asked and answers from the local table, like the
/// default one; a test holds it to see what the reader asked.
#[derive(Debug)]
struct RecordingResolver {
    asked: Mutex<Vec<String>>,
}

impl RecordingResolver {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            asked: Mutex::new(Vec::new()),
        })
    }

    fn asked(&self) -> Vec<String> {
        self.asked
            .lock()
            .expect("the recorder is not poisoned")
            .clone()
    }
}

impl DtdResolver for RecordingResolver {
    fn resolve(&self, system_id: &str) -> Option<ResolvedDocumentType> {
        self.asked
            .lock()
            .expect("the recorder is not poisoned")
            .push(system_id.to_string());
        BundledGinmlDtds.resolve(system_id)
    }
}

/// A document with the given declaration in its prolog.
fn with_doctype(declaration: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         {declaration}\n\
         <gxl xmlns:xlink=\"http://www.w3.org/1999/xlink\">\n\
         <graph id=\"m\" class=\"regulatory\">\n\
           <node id=\"A\" maxvalue=\"1\"><nodevisualsetting x=\"0\" y=\"0\" style=\"\"/></node>\n\
         </graph>\n\
         </gxl>\n"
    )
}

fn read_with(resolver: &Arc<RecordingResolver>, declaration: &str) -> GinsimModel {
    let options = ReadOptions::default().with_dtd_resolver(dyn_resolver(resolver));
    let bytes = archive(&[(GINML, &with_doctype(declaration))]);
    match GinsimModel::read_bytes_with(&bytes, &options) {
        Ok(parsed) => parsed.into_value(),
        Err(e) => panic!("the fixture should read, but failed with: {e:?}"),
    }
}

/// The resolver as a trait object, so the reader can hold it.
fn dyn_resolver(resolver: &Arc<RecordingResolver>) -> Arc<dyn DtdResolver> {
    let cloned: Arc<RecordingResolver> = Arc::clone(resolver);
    cloned
}

#[test]
fn the_table_holds_exactly_the_identifiers_the_format_writes() {
    let identifiers: Vec<&str> = BundledGinmlDtds::identifiers().collect();
    assert_eq!(
        identifiers,
        [
            "http://ginsim.org/GINML_2_2.dtd",
            "http://gin.univ-mrs.fr/GINsim/GINML_2_1.dtd",
            "file://fr/univmrs/ibdm/GINsim/ressources/GINML_2_1.dtd",
        ]
    );
    for identifier in identifiers {
        let resolved = BundledGinmlDtds
            .resolve(identifier)
            .expect("every identifier of the table resolves");
        assert_eq!(resolved.system_id(), identifier);
    }
}

#[test]
fn each_of_the_three_declarations_resolves_to_its_version() {
    let cases = [
        (
            "<!DOCTYPE gxl SYSTEM \"http://ginsim.org/GINML_2_2.dtd\">",
            GinmlVersion::V2_2,
        ),
        (
            "<!DOCTYPE gxl SYSTEM \"http://gin.univ-mrs.fr/GINsim/GINML_2_1.dtd\">",
            GinmlVersion::V2_1,
        ),
        (
            "<!DOCTYPE gxl SYSTEM \"file://fr/univmrs/ibdm/GINsim/ressources/GINML_2_1.dtd\">",
            GinmlVersion::V2_1,
        ),
    ];
    for (declaration, version) in cases {
        let resolver = RecordingResolver::new();
        let model = read_with(&resolver, declaration);
        let document_type = model.document_type();
        assert!(
            document_type.is_resolved(),
            "{declaration} should resolve locally"
        );
        assert_eq!(document_type.resolution().unwrap().version(), version);
        assert_eq!(document_type.root_name(), "gxl");
        // The reader asked the resolver exactly once, for the declaration it carries.
        assert_eq!(
            resolver.asked(),
            [document_type.system_id().unwrap().to_string()]
        );
    }
}

#[test]
fn a_declaration_outside_the_table_is_refused_and_reported_not_fetched() {
    // An identifier that looks like a fetch target: http, https, a local file, anything. The
    // reader must refuse all of them the same way, and say so.
    for system_id in [
        "http://example.com/GINML_2_1.dtd",
        "https://evil.example/anything.dtd",
        "file:///etc/passwd",
        "ftp://example.com/x.dtd",
    ] {
        let declaration = format!("<!DOCTYPE gxl SYSTEM \"{system_id}\">");
        let resolver = RecordingResolver::new();
        let parsed = GinsimModel::read_bytes_with(
            &archive(&[(GINML, &with_doctype(&declaration))]),
            &ReadOptions::default().with_dtd_resolver(dyn_resolver(&resolver)),
        )
        .expect("an unresolvable declaration does not prevent reading");
        assert_eq!(
            parsed
                .warnings()
                .iter()
                .filter(|w| w.code() == "unresolvable-document-type")
                .count(),
            1,
            "{system_id} must be reported exactly once"
        );
        let model = parsed.into_value();
        assert!(
            !model.document_type().is_resolved(),
            "{system_id} must not resolve"
        );
        // The refusal went through the resolver: it was asked, once.
        assert_eq!(resolver.asked(), [system_id.to_string()]);
    }
}

#[test]
fn a_document_without_a_declaration_never_asks_the_resolver() {
    let ginml = "<gxl xmlns:xlink=\"http://www.w3.org/1999/xlink\">\n\
<graph id=\"m\" class=\"regulatory\">\n\
  <node id=\"A\" maxvalue=\"1\"><nodevisualsetting x=\"0\" y=\"0\" style=\"\"/></node>\n\
</graph>\n\
</gxl>\n";
    let resolver = RecordingResolver::new();
    let model = GinsimModel::read_bytes_with(
        &archive(&[(GINML, ginml)]),
        &ReadOptions::default().with_dtd_resolver(dyn_resolver(&resolver)),
    )
    .expect("a document without a declaration reads")
    .into_value();
    assert!(!model.document_type().is_resolved());
    assert_eq!(model.document_type().system_id(), None);
    assert!(resolver.asked().is_empty(), "no declaration, no question");
}

#[test]
fn a_malformed_declaration_is_an_error_that_says_what_it_read() {
    let ginml = with_doctype("<!DOCTYPE gxl SYSTEM>");
    let error = GinsimModel::read_bytes(&archive(&[(GINML, &ginml)]))
        .expect_err("a declaration without an identifier is malformed");
    assert!(
        error
            .diagnostics()
            .iter()
            .any(|d| d.code() == "invalid-document-type"),
        "got: {error:?}"
    );
}

#[test]
fn the_crate_has_no_dependency_that_could_fetch_anything() {
    // The structural half of the proof: reading resolves declarations through the resolver and
    // through nothing else, and the crate's dependencies contain no network stack. If a future
    // change adds one, this test fails and the resolver design has to be revisited.
    let manifest = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"))
        .expect("the manifest of the crate under test");
    const FORBIDDEN: &[&str] = &[
        "reqwest",
        "ureq",
        "hyper",
        "curl",
        "isahc",
        "surf",
        "attohttpc",
        "http-client",
        "axum",
        "warp",
        "actix-web",
        "webbrowser",
    ];
    for line in manifest.lines() {
        let Some((name, _)) = line.split_once('=') else {
            continue;
        };
        let name = name.trim();
        for forbidden in FORBIDDEN {
            assert!(
                !name.contains(forbidden),
                "the dependency `{name}` could fetch from the network; the format reading must \
                 never do so"
            );
        }
    }
}
