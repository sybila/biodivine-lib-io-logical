//! Reading the zip container of a `.zginml` archive, within the limits of [`ReadOptions`].

use std::io::Read;

use biodivine_lib_io_core::{Diagnostic, ParseError, Position, Severity, Span};
use zip::ZipArchive;

use crate::options::ReadOptions;

/// One entry of the archive: its name and its bytes, exactly as the archive holds them.
///
/// The model keeps every entry of the archive it was read from — the document it reads and
/// every other entry as bytes — so that nothing in the archive is lost between reading and
/// writing it back.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ArchiveEntry {
    pub(crate) name: String,
    pub(crate) bytes: Vec<u8>,
}

impl ArchiveEntry {
    /// The name of the entry, as the archive spells it (zip names use `/` as their separator).
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The bytes of the entry, exactly as the archive holds them.
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
}

/// Reads every entry of the archive `bytes`, in archive order.
///
/// Fails with a [`ParseError`] holding every problem found: an archive that is not a zip, an
/// entry that is encrypted, an entry or an archive whose uncompressed size crosses a limit of
/// [`ReadOptions`]. A reading never allocates more than the limits allow: every entry is read
/// through a cap of one limit byte more than its allowance, so a corrupt size header cannot make
/// the reader ingest an unbounded stream.
pub(crate) fn read_archive(
    bytes: &[u8],
    options: &ReadOptions,
) -> Result<Vec<ArchiveEntry>, ParseError> {
    let mut archive = ZipArchive::new(std::io::Cursor::new(bytes))
        .map_err(|e| ParseError::single(unreadable_archive(&e.to_string())))?;

    let mut diagnostics = Vec::new();
    if archive.len() > options.max_entries() {
        diagnostics.push(Diagnostic::new(
            "archive-limit-exceeded",
            Severity::Error,
            Span::new(0, 0),
            Position::new(1, 1),
            format!(
                "the archive holds {} entries, more than the limit of {} (raise it with \
                 `ReadOptions::with_max_entries`)",
                archive.len(),
                options.max_entries()
            ),
        ));
    }

    let mut entries = Vec::with_capacity(archive.len().min(options.max_entries()));
    let mut total = 0u64;
    for index in 0..archive.len() {
        let name = match archive.name_for_index(index) {
            Some(Ok(name)) => name.into_owned(),
            Some(Err(e)) => {
                diagnostics.push(unreadable_entry(index, &e.to_string()));
                continue;
            }
            None => {
                diagnostics.push(unreadable_entry(index, "the archive holds no name for it"));
                continue;
            }
        };
        let mut file = match archive.by_index(index) {
            Ok(file) => file,
            Err(e) => {
                diagnostics.push(unreadable_entry(index, &e.to_string()));
                continue;
            }
        };
        if file.encrypted() {
            diagnostics.push(Diagnostic::new(
                "encrypted-entry",
                Severity::Error,
                Span::new(0, 0),
                Position::new(1, 1),
                format!(
                    "the archive entry `{name}` is encrypted; the format does not use encryption"
                ),
            ));
            continue;
        }
        // The size the central directory declares, when it declares one.
        let declared = file.size();
        if declared > options.max_entry_bytes() {
            diagnostics.push(entry_too_large(
                index,
                &name,
                declared,
                options.max_entry_bytes(),
            ));
            continue;
        }
        // Read through a cap of one byte more than the allowance, whatever the headers claim.
        let cap = options.max_entry_bytes().saturating_add(1);
        let mut buf: Vec<u8> = Vec::new();
        let read = file.by_ref().take(cap).read_to_end(&mut buf);
        match read {
            Ok(_) if buf.len() as u64 > options.max_entry_bytes() => {
                diagnostics.push(entry_too_large(
                    index,
                    &name,
                    buf.len() as u64,
                    options.max_entry_bytes(),
                ));
            }
            Ok(_) => {
                total = total.saturating_add(buf.len() as u64);
                if total > options.max_total_bytes() {
                    diagnostics.push(Diagnostic::new(
                        "archive-limit-exceeded",
                        Severity::Error,
                        Span::new(0, 0),
                        Position::new(1, 1),
                        format!(
                            "the archive expands past the total limit of {} bytes (raise it with \
                             `ReadOptions::with_max_total_bytes`)",
                            options.max_total_bytes()
                        ),
                    ));
                    break;
                }
                entries.push(ArchiveEntry { name, bytes: buf });
            }
            Err(e) => diagnostics.push(unreadable_entry(index, &e.to_string())),
        }
    }

    if diagnostics.iter().any(|d| d.severity().is_error()) {
        return Err(ParseError::new(diagnostics).expect("at least one diagnostic"));
    }
    Ok(entries)
}

/// The whole archive could not be opened as a zip.
fn unreadable_archive(detail: &str) -> Diagnostic {
    Diagnostic::new(
        "invalid-archive",
        Severity::Error,
        Span::new(0, 0),
        Position::new(1, 1),
        format!("the bytes are not a readable zip archive: {detail}"),
    )
}

/// One entry of the archive could not be opened.
fn unreadable_entry(index: usize, detail: &str) -> Diagnostic {
    Diagnostic::new(
        "invalid-archive",
        Severity::Error,
        Span::new(0, 0),
        Position::new(1, 1),
        format!("the archive entry at index {index} could not be read: {detail}"),
    )
}

/// One entry expands past its limit.
fn entry_too_large(index: usize, name: &str, size: u64, limit: u64) -> Diagnostic {
    Diagnostic::new(
        "archive-limit-exceeded",
        Severity::Error,
        Span::new(0, 0),
        Position::new(1, 1),
        format!(
            "the archive entry `{name}` (index {index}) expands to at least {size} bytes, past \
             the limit of {limit} bytes (raise it with `ReadOptions::with_max_entry_bytes`)"
        ),
    )
}
