//! The corpus test: every GINsim model of the corpus reads, with every warning explained.
//!
//!     BIODIVINE_CORPUS=/path/to/corpus cargo test -p biodivine-lib-io-ginsim --release
//!
//! The test needs the corpus at `<BIODIVINE_CORPUS>/ginsim/` (the directories matching
//! `^[0-9]{3}$`, each holding one `*.zginml` archive) and self-skips with a printed message when
//! `BIODIVINE_CORPUS` is unset. `scripts/verify.sh` runs it with `GINSIM_REQUIRE=1`, which turns
//! that skip into a failure, so the gate proves execution.
//!
//! The shapes the test asserts come from the files themselves: the counts of the corpus (the
//! multi-valued models, the two kinds of rule, the edges between the same nodes, the initial
//! states, the names that are not SBML identifiers) are measured from the archives in the test,
//! and the warnings the reading produces are asserted per model — a warning the test does not
//! know is a failure, which is the acceptance floor of the reading: no unexplained warning.

use std::sync::{Arc, Mutex};

use biodivine_lib_io_ginsim::{
    BundledGinmlDtds, DtdResolver, GinsimModel, ReadOptions, ResolvedDocumentType,
};

/// The identifiers of the document types the corpus writes, and the version each names.
const KNOWN_DOCUMENT_TYPES: &[(&str, &str)] = &[
    ("http://ginsim.org/GINML_2_2.dtd", "2.2"),
    ("http://gin.univ-mrs.fr/GINsim/GINML_2_1.dtd", "2.1"),
    (
        "file://fr/univmrs/ibdm/GINsim/ressources/GINML_2_1.dtd",
        "2.1",
    ),
];

/// The models whose initial states hold a token that is not a name and a level, and how many such
/// tokens each holds. GINsim writes `Name;0;1` in the initial states of these three models — two
/// level parts where the format has one; the reading keeps the token as written and reports it.
/// Every other model of the corpus reads without a single warning. The counts were verified
/// against the `initialState` entries of the three archives by hand.
const EXPECTED_MALFORMED_INITIAL_TOKENS: &[(&str, usize)] = &[("085", 1), ("164", 10), ("167", 23)];

/// The resolver as a trait object, so the reader can hold it.
fn dyn_resolver(resolver: &Arc<RecordingResolver>) -> Arc<dyn DtdResolver> {
    let cloned: Arc<RecordingResolver> = Arc::clone(resolver);
    cloned
}

#[test]
fn every_model_of_the_corpus_reads_with_every_warning_explained() {
    let corpus = match corpus_root() {
        Some(root) => root,
        None => return,
    };

    // Run on a thread with a large stack: the established pattern of the repository for corpus
    // walks, even though this reading does not walk deep expressions (it keeps them as text).
    let handle = std::thread::Builder::new()
        .stack_size(1 << 30)
        .spawn(move || run(&corpus))
        .expect("the thread spawns");
    handle.join().expect("the corpus walk runs");
}

fn corpus_root() -> Option<std::path::PathBuf> {
    match std::env::var("BIODIVINE_CORPUS") {
        Ok(root) => Some(std::path::Path::new(&root).join("ginsim")),
        Err(_) => {
            let message = "BIODIVINE_CORPUS is not set; skipping the GINsim corpus test";
            if std::env::var("GINSIM_REQUIRE").is_ok() {
                panic!("{message}, and GINSIM_REQUIRE is set");
            }
            eprintln!("{message}");
            None
        }
    }
}

/// A resolver that records every question and answers from the local table, like the default.
#[derive(Debug)]
struct RecordingResolver {
    asked: Mutex<Vec<String>>,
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

fn run(corpus: &std::path::Path) {
    let mut directories: Vec<std::path::PathBuf> = std::fs::read_dir(corpus)
        .unwrap_or_else(|e| {
            panic!(
                "cannot read the corpus directory `{}`: {e}",
                corpus.display()
            )
        })
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .map(|name| name.len() == 3 && name.chars().all(|c| c.is_ascii_digit()))
                .unwrap_or(false)
        })
        .collect();
    directories.sort();
    assert_eq!(
        directories.len(),
        86,
        "the corpus holds 86 GINsim models; found {}",
        directories.len()
    );

    let resolver = Arc::new(RecordingResolver {
        asked: Mutex::new(Vec::new()),
    });
    let options = ReadOptions::default().with_dtd_resolver(dyn_resolver(&resolver));

    // The counts the corpus test measures from the files.
    let mut multi_valued = 0usize;
    let mut with_expression_rules = 0usize;
    let mut with_parameter_rules = 0usize;
    let mut with_both_rules = 0usize;
    let mut with_several_edges_between_the_same_nodes = 0usize;
    let mut with_initial_states = 0usize;
    let mut nodes_with_non_sbml_identifiers = 0usize;
    let mut document_types_seen: Vec<String> = Vec::new();
    let mut warned_models: Vec<(String, Vec<String>)> = Vec::new();

    for directory in &directories {
        let id = directory
            .file_name()
            .and_then(|name| name.to_str())
            .expect("the directory name is text")
            .to_string();

        // The archive: the one `*.zginml` file of the directory (names may hold spaces).
        let archives: Vec<std::path::PathBuf> = std::fs::read_dir(directory)
            .unwrap_or_else(|e| panic!("cannot read `{}`: {e}", directory.display()))
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| {
                path.extension()
                    .and_then(|ext| ext.to_str())
                    .map(|ext| ext == "zginml")
                    .unwrap_or(false)
            })
            .collect();
        assert_eq!(
            archives.len(),
            1,
            "the model `{id}` holds {} zginml archives",
            archives.len()
        );
        let bytes = std::fs::read(&archives[0])
            .unwrap_or_else(|e| panic!("cannot read the archive of `{id}`: {e}"));

        // The reading, with the recording resolver.
        let parsed = GinsimModel::read_bytes_with(&bytes, &options)
            .unwrap_or_else(|e| panic!("the model `{id}` must read, but failed: {e:?}"));

        // Every warning is one the test knows.
        let warnings: Vec<String> = parsed
            .warnings()
            .iter()
            .map(|w| format!("{}: {}", w.code(), w.message()))
            .collect();
        let model = parsed.into_value();
        if !warnings.is_empty() {
            warned_models.push((id.clone(), warnings.clone()));
            for warning in &warnings {
                assert!(
                    warning.starts_with("malformed-initial-assignment:"),
                    "the model `{id}` holds an unexplained warning: {warning}"
                );
            }
        }

        // The document type resolved locally, and the question went through the resolver.
        let document_type = model.document_type();
        let system_id = document_type
            .system_id()
            .unwrap_or_else(|| panic!("the model `{id}` carries a document type declaration"));
        assert!(
            document_type.is_resolved(),
            "the model `{id}` declares `{system_id}`, which must resolve locally"
        );
        let version = document_type.resolution().unwrap().version();
        let (_, expected_version) = KNOWN_DOCUMENT_TYPES
            .iter()
            .find(|(identifier, _)| *identifier == system_id)
            .unwrap_or_else(|| panic!("the model `{id}` declares the unknown `{system_id}`"));
        assert_eq!(version.as_str(), *expected_version);
        document_types_seen.push(system_id.to_string());

        // Every entry of the archive is kept, byte for byte.
        let mut source = zip::ZipArchive::new(std::io::Cursor::new(&bytes))
            .unwrap_or_else(|e| panic!("the archive of `{id}` is not a zip: {e}"));
        assert_eq!(
            source.len(),
            model.entries().len(),
            "the model `{id}` keeps every entry of its archive"
        );
        for index in 0..source.len() {
            let mut file = source
                .by_index(index)
                .unwrap_or_else(|e| panic!("the entry {index} of `{id}`: {e}"));
            let name = file
                .name()
                .unwrap_or_else(|e| panic!("the entry name of `{id}`: {e}"))
                .into_owned();
            let mut expected = Vec::new();
            use std::io::Read;
            file.read_to_end(&mut expected)
                .unwrap_or_else(|e| panic!("the entry `{name}` of `{id}`: {e}"));
            let kept = model
                .find_entry(&name)
                .unwrap_or_else(|| panic!("the model `{id}` lost the entry `{name}`"));
            assert_eq!(
                kept.bytes(),
                expected.as_slice(),
                "the entry `{name}` of `{id}`"
            );
        }

        // The counts, measured from the model the reader built.
        let graph = model.graph();
        if graph.variables().iter().any(|v| v.max_level() >= 2) {
            multi_valued += 1;
        }
        let expressions = graph.variables().iter().any(|v| !v.terms().is_empty());
        let parameters = graph.variables().iter().any(|v| !v.parameters().is_empty());
        if expressions {
            with_expression_rules += 1;
        }
        if parameters {
            with_parameter_rules += 1;
        }
        if expressions && parameters {
            with_both_rules += 1;
        }
        let mut pairs: Vec<(&str, &str)> = graph
            .edges()
            .iter()
            .map(|e| (e.source(), e.target()))
            .collect();
        pairs.sort_unstable();
        let mut runs = 0;
        for window in pairs.windows(2) {
            if window[0] == window[1] {
                runs += 1;
            }
        }
        if runs > 0 {
            with_several_edges_between_the_same_nodes += 1;
        }
        if model.find_entry("GINsim-data/initialState").is_some() {
            with_initial_states += 1;
        }
        for variable in graph.variables() {
            if !is_sbml_identifier(variable.id()) {
                nodes_with_non_sbml_identifiers += 1;
            }
        }
    }

    // The resolver was asked once per model, and only for identifiers of the local table.
    let asked = resolver.asked.lock().expect("the recorder is not poisoned");
    assert_eq!(
        asked.len(),
        86,
        "every model's declaration went through the resolver, once"
    );
    for identifier in asked.iter() {
        assert!(
            KNOWN_DOCUMENT_TYPES
                .iter()
                .any(|(known, _)| known == identifier),
            "the resolver was asked for `{identifier}`, which is not in the local table"
        );
    }
    let mut seen = document_types_seen.clone();
    seen.sort();
    seen.dedup();
    assert_eq!(seen.len(), 3, "the corpus writes three document types");
    for identifier in &seen {
        assert!(
            KNOWN_DOCUMENT_TYPES
                .iter()
                .any(|(known, _)| known == identifier),
            "an unexpected document type: {identifier}"
        );
    }

    // The warnings: exactly the three models whose initial states hold a two-level token.
    let mut expected_warned: Vec<(String, usize)> = EXPECTED_MALFORMED_INITIAL_TOKENS
        .iter()
        .map(|(id, count)| (id.to_string(), *count))
        .collect();
    expected_warned.sort();
    let mut actual_warned: Vec<(String, usize)> = warned_models
        .iter()
        .map(|(id, warnings)| (id.clone(), warnings.len()))
        .collect();
    actual_warned.sort();
    assert_eq!(
        actual_warned, expected_warned,
        "the warned models are exactly the ones the test knows"
    );

    // The shapes of the corpus, measured from the files. Every number here was checked against
    // the archives by hand before the test was written; a deviation fails the test and must be
    // investigated against the files, not adjusted away.
    assert_eq!(multi_valued, 50, "multi-valued models");
    assert_eq!(with_expression_rules, 63, "models with expression rules");
    assert_eq!(with_parameter_rules, 49, "models with parameter rules");
    assert_eq!(with_both_rules, 26, "models with both kinds of rule");
    // The corpus documentation says 20 models use several edges between the same nodes; the
    // files hold 21 under the definition "two or more edges with the same `from` and `to`".
    // The difference is recorded in the run's decisions.md; the test asserts what the files hold.
    assert_eq!(
        with_several_edges_between_the_same_nodes, 21,
        "models with several edges between the same nodes"
    );
    assert_eq!(
        with_initial_states, 74,
        "models with an initial-states entry"
    );
    assert_eq!(
        nodes_with_non_sbml_identifiers, 21,
        "nodes whose id is not an SBML identifier"
    );

    println!(
        "the GINsim corpus: {} models read, {} multi-valued, {} with expression rules, \
         {} with parameter rules, {} with both, {} with several edges between the same nodes, \
         {} with initial states, {} nodes with non-SBML ids, {} warned models (all explained), \
         3 document types all resolved locally",
        directories.len(),
        multi_valued,
        with_expression_rules,
        with_parameter_rules,
        with_both_rules,
        with_several_edges_between_the_same_nodes,
        with_initial_states,
        nodes_with_non_sbml_identifiers,
        warned_models.len(),
    );
}

/// Whether `id` is an SBML identifier: a letter or `_`, then letters, digits or `_`.
fn is_sbml_identifier(id: &str) -> bool {
    let mut chars = id.chars();
    match chars.next() {
        Some(first) if first.is_ascii_alphabetic() || first == '_' => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// The canonical example of the format's trap: in model 146 a level written after a colon
/// (`SeparaseEsp1:1`) names an *edge*, and the two edges from `SeparaseEsp1` to `PP2ACdc55`
/// carry the identity that makes the difference — edge 1 acts at level exactly 1
/// (`minvalue="1" maxvalue="1"`), edge 2 at level 2 and more (`minvalue="2"`, unbounded).
/// The reader keeps that identity as first-class data; whoever gives the model semantics builds
/// conditions on it.
#[test]
fn the_canonical_edge_identity_of_model_146_is_first_class_data() {
    let Some(corpus) = corpus_root() else {
        return;
    };
    let directory = corpus.join("146");
    let archives: Vec<std::path::PathBuf> = std::fs::read_dir(&directory)
        .expect("the model directory reads")
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            path.extension()
                .and_then(|ext| ext.to_str())
                .map(|ext| ext == "zginml")
                .unwrap_or(false)
        })
        .collect();
    let bytes = std::fs::read(&archives[0]).expect("the archive reads");
    let model = GinsimModel::read_bytes(&bytes)
        .expect("model 146 reads")
        .into_value();

    let edges: Vec<&biodivine_lib_io_ginsim::Edge> = model
        .graph()
        .edges()
        .iter()
        .filter(|edge| edge.source() == "SeparaseEsp1" && edge.target() == "PP2ACdc55")
        .collect();
    assert_eq!(
        edges.len(),
        2,
        "the two edges from SeparaseEsp1 to PP2ACdc55"
    );

    let edge1 = edges
        .iter()
        .find(|e| e.id() == Some("SeparaseEsp1:PP2ACdc55:1"))
        .expect("edge 1");
    assert_eq!(edge1.min_value(), Some(1));
    assert_eq!(edge1.max_value(), Some(1), "edge 1 acts at level exactly 1");
    assert_eq!(edge1.sign(), Some(biodivine_lib_io_ginsim::Sign::Negative));

    let edge2 = edges
        .iter()
        .find(|e| e.id() == Some("SeparaseEsp1:PP2ACdc55:2"))
        .expect("edge 2");
    assert_eq!(edge2.min_value(), Some(2));
    assert_eq!(edge2.max_value(), None, "edge 2 acts at level 2 and more");
    assert_eq!(edge2.sign(), Some(biodivine_lib_io_ginsim::Sign::Negative));
}
