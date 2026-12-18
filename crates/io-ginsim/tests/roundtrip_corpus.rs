//! The corpus round trip: every GINsim model of the corpus, read, written and read again, gives
//! an equal model — and the archive that was not the model document passes through byte for byte.
//!
//!     BIODIVINE_CORPUS=/path/to/corpus cargo test -p biodivine-lib-io-ginsim --release
//!
//! The test needs the corpus at `<BIODIVINE_CORPUS>/ginsim/` (the directories matching `^[0-9]{3}$`,
//! each holding one `*.zginml` archive) and self-skips with a printed message when
//! `BIODIVINE_CORPUS` is unset. `scripts/verify.sh` runs it with `GINSIM_REQUIRE=1`, which turns
//! that skip into a failure, so the gate proves execution.
//!
//! For every model the test asserts, with the model id in every failure message:
//!
//! 1. `read(write(m)) == m` — the model equality of `GinsimModel`: the structured graph, the
//!    ignored elements, the initial conditions, the document type declaration and every archive
//!    entry except the bytes of the model document (the writer regenerates that document, so its
//!    byte representation is not model content; everything else the model holds must survive);
//! 2. the writing is deterministic: two writes of the same model give byte-identical archives;
//! 3. every entry that is not the model document is byte-identical between the source archive and
//!    the written one, in the same order — the pass-through is checked against the source zip,
//!    not against the model;
//! 4. the reading of the written archive gives the same warnings as the reading of the source;
//! 5. the written document declares the same document type identifier as the source did.
//!
//! The coverage of the layout and the annotations is counted from the models and asserted
//! non-empty: the corpus holds both layout representations and annotated elements, and the round
//! trip covers all 86 models, so every model that has them carries them through.

use biodivine_lib_io_ginsim::{EdgeLayoutKind, GinsimModel, NodeLayoutKind};

#[test]
fn every_model_of_the_corpus_survives_the_round_trip() {
    let Some(corpus) = corpus_root() else {
        return;
    };

    // The established pattern of the repository for corpus walks: a thread with a large stack.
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
            let message = "BIODIVINE_CORPUS is not set; skipping the GINsim round-trip test";
            if std::env::var("GINSIM_REQUIRE").is_ok() {
                panic!("{message}, and GINSIM_REQUIRE is set");
            }
            eprintln!("{message}");
            None
        }
    }
}

/// Counts the annotations that hold links and the ones that hold a comment.
fn count_annotations(
    annotations: &biodivine_lib_io_ginsim::Annotations,
    links: &mut usize,
    comments: &mut usize,
) {
    if annotations.is_empty() {
        return;
    }
    if !annotations.links().is_empty() {
        *links += 1;
    }
    if annotations.comment().is_some() {
        *comments += 1;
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

    // The coverage of the layout and the annotations, counted from the models.
    let mut node_attributed_layouts = 0usize;
    let mut node_shaped_layouts = 0usize;
    let mut edge_attributed_layouts = 0usize;
    let mut edge_polyline_layouts = 0usize;
    let mut annotations_with_links = 0usize;
    let mut annotations_with_comments = 0usize;
    let mut models_with_initial_states = 0usize;
    let mut models_with_ignored_document_elements = 0usize;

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
        let source = std::fs::read(&archives[0])
            .unwrap_or_else(|e| panic!("cannot read the archive of `{id}`: {e}"));

        // 1. read -> write -> read gives an equal model.
        let parsed = GinsimModel::read_bytes(&source)
            .unwrap_or_else(|e| panic!("the model `{id}` must read, but failed: {e:?}"));
        let source_warnings = parsed.warnings().to_vec();
        let model = parsed.into_value();

        let written = model.write_bytes();
        let rewritten = GinsimModel::read_bytes(&written)
            .unwrap_or_else(|e| panic!("the model `{id}` did not survive its round trip: {e:?}"))
            .into_value();
        assert_eq!(
            rewritten, model,
            "the model `{id}` is not equal after read -> write -> read"
        );

        // 2. The writing is deterministic.
        let written_again = model.write_bytes();
        assert_eq!(
            written, written_again,
            "two writes of the model `{id}` differ; the writing must be deterministic"
        );

        // 3. Every entry that is not the model document passes through byte for byte,
        //    checked against the source archive itself.
        let document_name = model.model_document();
        let mut source_zip = zip::ZipArchive::new(std::io::Cursor::new(&source))
            .unwrap_or_else(|e| panic!("the archive of `{id}` is not a zip: {e}"));
        let mut written_zip = zip::ZipArchive::new(std::io::Cursor::new(&written))
            .unwrap_or_else(|e| panic!("the written archive of `{id}` is not a zip: {e}"));
        assert_eq!(
            written_zip.len(),
            source_zip.len(),
            "the written archive of `{id}` holds {} entries, the source holds {}",
            written_zip.len(),
            source_zip.len()
        );
        for index in 0..source_zip.len() {
            let mut source_file = source_zip
                .by_index(index)
                .unwrap_or_else(|e| panic!("the entry {index} of `{id}`: {e}"));
            let mut written_file = written_zip.by_index(index).unwrap_or_else(|e| {
                panic!("the entry {index} of the written archive of `{id}`: {e}")
            });
            let name = source_file
                .name()
                .unwrap_or_else(|e| panic!("the entry name of `{id}`: {e}"))
                .into_owned();
            assert_eq!(
                written_file
                    .name()
                    .expect("the written entry name")
                    .as_ref(),
                name.as_str(),
                "the entry {index} of `{id}` changed its name"
            );
            if name == document_name {
                continue;
            }
            let mut source_bytes = Vec::new();
            std::io::Read::read_to_end(&mut source_file, &mut source_bytes)
                .unwrap_or_else(|e| panic!("the entry `{name}` of `{id}`: {e}"));
            let mut written_bytes = Vec::new();
            std::io::Read::read_to_end(&mut written_file, &mut written_bytes).unwrap_or_else(|e| {
                panic!("the entry `{name}` of the written archive of `{id}`: {e}")
            });
            assert_eq!(
                written_bytes, source_bytes,
                "the entry `{name}` of `{id}` did not pass through byte for byte"
            );
        }

        // 4. The reading of the written archive gives the same warnings.
        let rewritten_warnings = GinsimModel::read_bytes(&written)
            .expect("the written archive reads")
            .warnings()
            .to_vec();
        let format = |diagnostics: &[biodivine_lib_io_core::Diagnostic]| {
            diagnostics
                .iter()
                .map(|d| format!("{}: {}", d.code(), d.message()))
                .collect::<Vec<String>>()
        };
        assert_eq!(
            format(&rewritten_warnings),
            format(&source_warnings),
            "the model `{id}` reads the written archive with different warnings"
        );

        // 5. The written document declares the same document type identifier.
        assert_eq!(
            rewritten.document_type().system_id(),
            model.document_type().system_id(),
            "the model `{id}` changed its document type identifier"
        );
        let ginml = rewritten
            .find_entry(document_name)
            .expect("the written archive holds the model document")
            .bytes();
        let ginml_text = std::str::from_utf8(ginml).expect("the written document is UTF-8");
        if let Some(system_id) = model.document_type().system_id() {
            let declaration = format!(
                "<!DOCTYPE {} SYSTEM \"{}\">",
                model.document_type().root_name(),
                system_id
            );
            assert!(
                ginml_text.contains(&declaration),
                "the model `{id}` does not declare `{declaration}`"
            );
        }

        // The coverage counts.
        for variable in model.graph().variables() {
            match variable.layout().kind() {
                NodeLayoutKind::Attributed => node_attributed_layouts += 1,
                NodeLayoutKind::Rect | NodeLayoutKind::Ellipse | NodeLayoutKind::Point => {
                    node_shaped_layouts += 1
                }
                NodeLayoutKind::Empty => {}
                _ => {}
            }
        }
        for edge in model.graph().edges() {
            match edge.layout().kind() {
                EdgeLayoutKind::Attributed => edge_attributed_layouts += 1,
                EdgeLayoutKind::Polyline => edge_polyline_layouts += 1,
                EdgeLayoutKind::Empty => {}
                _ => {}
            }
        }
        let mut links = 0usize;
        let mut comments = 0usize;
        count_annotations(model.graph().annotations(), &mut links, &mut comments);
        for variable in model.graph().variables() {
            count_annotations(variable.annotations(), &mut links, &mut comments);
        }
        for edge in model.graph().edges() {
            count_annotations(edge.annotations(), &mut links, &mut comments);
        }
        annotations_with_links += links;
        annotations_with_comments += comments;
        if model.initial_conditions().is_some() {
            models_with_initial_states += 1;
        }
        if !model.graph().ignored().is_empty()
            || !model.ignored_elements().is_empty()
            || model
                .graph()
                .variables()
                .iter()
                .any(|v| !v.ignored().is_empty())
            || model
                .graph()
                .edges()
                .iter()
                .any(|e| !e.ignored().is_empty())
        {
            models_with_ignored_document_elements += 1;
        }
    }

    // The coverage assertions: the corpus holds every shape the round trip must carry, and the
    // round trip covered all 86 models, so each shape survived in at least one of them. The
    // equality above is the per-model proof; these counts make the coverage explicit.
    assert!(
        node_attributed_layouts > 0,
        "no model holds an attributed node layout"
    );
    assert!(
        node_shaped_layouts > 0,
        "no model holds a shaped node layout"
    );
    assert!(
        edge_attributed_layouts > 0,
        "no model holds an attributed edge layout"
    );
    assert!(
        edge_polyline_layouts > 0,
        "no model holds a polyline edge layout"
    );
    assert!(
        annotations_with_links > 0,
        "no model holds a link annotation"
    );
    assert!(
        annotations_with_comments > 0,
        "no model holds a comment annotation"
    );
    assert_eq!(
        models_with_initial_states, 74,
        "the corpus holds 74 models with initial states"
    );

    println!(
        "the GINsim round trip: {} models, read -> write -> read equal in every one; \
         {} attributed and {} shaped node layouts, {} attributed and {} polyline edge layouts, \
         {} annotations with links and {} with comments across the corpus, {} models with \
         initial states, {} models with ignored document elements, every non-document entry \
         byte-identical, every writing deterministic",
        directories.len(),
        node_attributed_layouts,
        node_shaped_layouts,
        edge_attributed_layouts,
        edge_polyline_layouts,
        annotations_with_links,
        annotations_with_comments,
        models_with_initial_states,
        models_with_ignored_document_elements,
    );
}
