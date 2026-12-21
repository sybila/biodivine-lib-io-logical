//! The limits of the reading: an archive or a document that crosses one fails with a diagnostic,
//! never with a panic and never with memory out of proportion to the input.

mod common;

use biodivine_lib_io_ginsim::{GinsimModel, ReadOptions};
use common::*;

#[test]
fn bytes_that_are_not_an_archive_fail_with_a_diagnostic() {
    let error =
        GinsimModel::read_bytes(b"this is not a zip file, at all").expect_err("not an archive");
    assert!(
        error
            .diagnostics()
            .iter()
            .any(|d| d.code() == "invalid-archive")
    );
}

#[test]
fn an_archive_without_a_model_document_fails_with_a_diagnostic() {
    let error = GinsimModel::read_bytes(&archive(&[("GINsim-data/mutant", "<mutantList/>")]))
        .expect_err("no model document");
    assert!(
        error
            .diagnostics()
            .iter()
            .any(|d| d.code() == "missing-model-document")
    );
}

#[test]
fn an_archive_with_two_ambiguous_model_documents_fails_with_a_diagnostic() {
    let ginml = minimal_ginml();
    let error = GinsimModel::read_bytes(&archive(&[
        ("some/other.ginml", &ginml),
        ("another/one.ginml", &ginml),
    ]))
    .expect_err("two model documents");
    assert!(
        error
            .diagnostics()
            .iter()
            .any(|d| d.code() == "missing-model-document" && d.message().contains("ambiguous"))
    );
}

#[test]
fn a_model_document_that_is_not_utf8_fails_with_a_diagnostic() {
    let mut bytes = minimal_ginml().into_bytes();
    // An invalid UTF-8 sequence inside the document.
    bytes.push(0xff);
    let raw = archive_with_bytes(&[(GINML, bytes)]);
    let error = GinsimModel::read_bytes(&raw).expect_err("not valid UTF-8");
    assert!(
        error
            .diagnostics()
            .iter()
            .any(|d| d.code() == "entry-not-utf8")
    );
}

#[test]
fn an_entry_past_its_size_limit_fails_rather_than_expanding() {
    let ginml = minimal_ginml();
    let options = ReadOptions::default().with_max_entry_bytes(100);
    let error = GinsimModel::read_bytes_with(&archive(&[(GINML, &ginml)]), &options)
        .expect_err("the document is past the limit");
    assert!(
        error
            .diagnostics()
            .iter()
            .any(|d| d.code() == "archive-limit-exceeded")
    );
    // And the same archive reads with the limit raised.
    let raised = ReadOptions::default().with_max_entry_bytes(1024 * 1024);
    assert!(GinsimModel::read_bytes_with(&archive(&[(GINML, &ginml)]), &raised).is_ok());
}

#[test]
fn an_archive_with_too_many_entries_fails_with_a_diagnostic() {
    let ginml = minimal_ginml();
    let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
    for i in 0..10 {
        entries.push((format!("GINsim-data/extra{i}"), b"x".to_vec()));
    }
    entries.push((GINML.to_string(), ginml.into_bytes()));
    let options = ReadOptions::default().with_max_entries(5);
    let error = GinsimModel::read_parts_with(entries, &options).expect_err("too many entries");
    assert!(
        error
            .diagnostics()
            .iter()
            .any(|d| d.code() == "archive-limit-exceeded" && d.message().contains("entries"))
    );
}

#[test]
fn a_truncated_archive_fails_with_a_diagnostic() {
    // Cut the archive in half: the central directory is gone, and the reading must say so.
    let bytes = archive(&[(GINML, &minimal_ginml())]);
    let truncated = &bytes[..bytes.len() / 2];
    let error = GinsimModel::read_bytes(truncated).expect_err("the archive is truncated");
    assert!(
        error
            .diagnostics()
            .iter()
            .any(|d| d.code() == "invalid-archive")
    );
}
