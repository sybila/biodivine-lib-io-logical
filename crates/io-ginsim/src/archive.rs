use std::io::{Cursor, Read, Write};
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

/// Limits for reading an archive. They protect from small files with a huge content.
///
/// ```
/// use biodivine_lib_io_ginsim::ReadOptions;
///
/// let options = ReadOptions::default().with_max_total_bytes(1024 * 1024 * 1024);
/// # let _ = options;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct ReadOptions {
    max_entries: usize,
    max_total_bytes: u64,
}

impl Default for ReadOptions {
    /// Allows 1,000 entries with 256 MiB in total.
    fn default() -> Self {
        Self {
            max_entries: 1000,
            max_total_bytes: 256 * 1024 * 1024,
        }
    }
}

impl ReadOptions {
    /// Sets the highest number of entries (files) in the archive.
    pub fn with_max_entries(mut self, limit: usize) -> Self {
        self.max_entries = limit;
        self
    }

    /// Sets the highest size of all entries together, after they are decompressed.
    pub fn with_max_total_bytes(mut self, limit: u64) -> Self {
        self.max_total_bytes = limit;
        self
    }
}

/// A file in an archive that this crate does not interpret, such as the simulation settings.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ArchiveEntry {
    pub(crate) name: String,
    pub(crate) content: Vec<u8>,
}

impl ArchiveEntry {
    /// The name with the path in the archive, for example `GINsim-data/mutant`.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The content of the file.
    pub fn content(&self) -> &[u8] {
        &self.content
    }
}

/// Reads all entries of an archive. The error is a code and a message.
pub(crate) fn read_archive(
    bytes: &[u8],
    options: &ReadOptions,
) -> Result<Vec<ArchiveEntry>, (&'static str, String)> {
    let invalid = |error: &dyn std::fmt::Display| {
        (
            "invalid-archive",
            format!("cannot read the archive: {error}"),
        )
    };
    let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(|error| invalid(&error))?;
    if archive.len() > options.max_entries {
        let limit = options.max_entries;
        let message = format!("the archive has more than {limit} entries, which is the limit");
        return Err(("archive-limit-exceeded", message));
    }
    let mut entries = Vec::new();
    let mut remaining = options.max_total_bytes;
    for index in 0..archive.len() {
        let mut file = archive.by_index(index).map_err(|error| invalid(&error))?;
        let name = file.name().map_err(|error| invalid(&error))?.into_owned();
        let mut content = Vec::new();
        // The size in the header can be wrong, so it is not used. One more byte shows that the
        // limit is exceeded.
        let mut limited = file.by_ref().take(remaining.saturating_add(1));
        let size = limited.read_to_end(&mut content);
        let size = u64::try_from(size.map_err(|error| invalid(&error))?);
        let size = size.expect("a size fits into 64 bits");
        remaining = remaining.checked_sub(size).ok_or_else(|| {
            let limit = options.max_total_bytes;
            let message = format!("the archive contains more than {limit} bytes, the limit");
            ("archive-limit-exceeded", message)
        })?;
        entries.push(ArchiveEntry { name, content });
    }
    Ok(entries)
}

/// Writes an archive. The same entries always give the same bytes.
pub(crate) fn write_archive<'a>(entries: impl IntoIterator<Item = (&'a str, &'a [u8])>) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, content) in entries {
        let is_large = u32::try_from(content.len()).is_err();
        let options = SimpleFileOptions::default()
            .last_modified_time(zip::DateTime::default())
            .unix_permissions(0o644)
            .large_file(is_large);
        writer
            .start_file(name, options)
            .and_then(|()| Ok(writer.write_all(content)?))
            .expect("writing to memory does not fail");
    }
    let bytes = writer.finish().expect("writing to memory does not fail");
    bytes.into_inner()
}
