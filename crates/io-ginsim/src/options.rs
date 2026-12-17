//! The options of reading a model.

use std::sync::Arc;

use crate::dtd::{BundledGinmlDtds, DtdResolver};

/// The default limit on the number of entries of an archive.
pub const DEFAULT_MAX_ENTRIES: usize = 128;
/// The default limit on the uncompressed size of one archive entry, in bytes (64 MiB).
pub const DEFAULT_MAX_ENTRY_BYTES: u64 = 64 * 1024 * 1024;
/// The default limit on the total uncompressed size of an archive, in bytes (256 MiB).
pub const DEFAULT_MAX_TOTAL_BYTES: u64 = 256 * 1024 * 1024;
/// The default limit on how deeply the elements of a document may nest.
///
/// The GINML format nests at most a handful of levels (a node holds an annotation, an annotation
/// holds a link list, a link list holds links); the limit exists so that a corrupt or hostile
/// document cannot drive the reader into unbounded recursion or unbounded memory, and a
/// legitimate document never reaches it.
pub const DEFAULT_MAX_DOCUMENT_DEPTH: usize = 64;

/// How to read a model: the limits of the archive and the resolver of document type
/// declarations.
///
/// Every limit exists so that input from a file cannot use memory out of proportion to its size
/// (a zip entry can expand far beyond its compressed size); the `with_*` methods raise them
/// for archives that legitimately need more. The default resolver is [`BundledGinmlDtds`], which
/// resolves document type declarations against a local table and refuses every other identifier
/// without fetching it.
#[derive(Clone)]
#[non_exhaustive]
pub struct ReadOptions {
    max_entries: usize,
    max_entry_bytes: u64,
    max_total_bytes: u64,
    max_document_depth: usize,
    dtd_resolver: Arc<dyn DtdResolver>,
}

impl Default for ReadOptions {
    fn default() -> Self {
        Self {
            max_entries: DEFAULT_MAX_ENTRIES,
            max_entry_bytes: DEFAULT_MAX_ENTRY_BYTES,
            max_total_bytes: DEFAULT_MAX_TOTAL_BYTES,
            max_document_depth: DEFAULT_MAX_DOCUMENT_DEPTH,
            dtd_resolver: Arc::new(BundledGinmlDtds),
        }
    }
}

impl std::fmt::Debug for ReadOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ReadOptions")
            .field("max_entries", &self.max_entries)
            .field("max_entry_bytes", &self.max_entry_bytes)
            .field("max_total_bytes", &self.max_total_bytes)
            .field("max_document_depth", &self.max_document_depth)
            .field("dtd_resolver", &"a resolver")
            .finish()
    }
}

impl ReadOptions {
    /// Reads the options.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the largest number of entries the archive may hold.
    pub fn with_max_entries(mut self, limit: usize) -> Self {
        self.max_entries = limit;
        self
    }

    /// Sets the largest uncompressed size, in bytes, of one entry.
    pub fn with_max_entry_bytes(mut self, limit: u64) -> Self {
        self.max_entry_bytes = limit;
        self
    }

    /// Sets the largest total uncompressed size, in bytes, of the archive.
    pub fn with_max_total_bytes(mut self, limit: u64) -> Self {
        self.max_total_bytes = limit;
        self
    }

    /// Sets how deeply the elements of a document may nest.
    pub fn with_max_document_depth(mut self, limit: usize) -> Self {
        self.max_document_depth = limit;
        self
    }

    /// Sets the resolver of document type declarations. The resolver must be local: the reader
    /// only ever asks it, and never fetches anything on its own.
    pub fn with_dtd_resolver(mut self, resolver: Arc<dyn DtdResolver>) -> Self {
        self.dtd_resolver = resolver;
        self
    }

    pub(crate) fn max_entries(&self) -> usize {
        self.max_entries
    }

    pub(crate) fn max_entry_bytes(&self) -> u64 {
        self.max_entry_bytes
    }

    pub(crate) fn max_total_bytes(&self) -> u64 {
        self.max_total_bytes
    }

    pub(crate) fn max_document_depth(&self) -> usize {
        self.max_document_depth
    }

    pub(crate) fn dtd_resolver(&self) -> &Arc<dyn DtdResolver> {
        &self.dtd_resolver
    }
}
