//! Document type declarations: what a GINML document declares, how the declaration is read from
//! the document text, and how it is resolved **locally**.
//!
//! GINsim writes a `<!DOCTYPE gxl SYSTEM "...">` declaration at the top of every `.ginml`
//! document, pointing at one of the DTDs of the GINML format. The declaration is data the model
//! keeps; reading a document never needs the DTD itself, and **no reading path ever fetches
//! anything**: a declaration is resolved against the table of document type identifiers the GINsim
//! project is known to write ([`BundledGinmlDtds`]), and an identifier that is not in that table
//! is *refused* — the reading continues and reports
//! [`unresolvable-document-type`](crate#diagnostic-codes), it does not go looking for the DTD.
//!
//! [`DtdResolver`] exists so that a caller can see every resolution the reader performs (and so
//! that the tests can prove the reader never resolves anything else); the default implementation
//! is the local table.

use std::fmt;

/// The version of the GINML format a document type declaration names.
///
/// The GINsim project publishes one DTD per version of the format; the versions it publishes are
/// 2.0, 2.1 and 2.2. The enum is open because a later release of GINsim may add one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum GinmlVersion {
    /// The GINML 2.0 format.
    V2_0,
    /// The GINML 2.1 format: the multi-valued extension of GXL that GINsim 2.x writes.
    V2_1,
    /// The GINML 2.2 format: the attribute-shaped layout of GINsim 3.x.
    V2_2,
}

impl GinmlVersion {
    /// The version as the GINsim project spells it in the DTD file name (`2.1`).
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::V2_0 => "2.0",
            Self::V2_1 => "2.1",
            Self::V2_2 => "2.2",
        }
    }
}

impl fmt::Display for GinmlVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A document type declaration that resolved against the local table.
///
/// Resolution is recognition: the system identifier is one the GINsim project is known to write,
/// and the resolved value says which version of the GINML format it names. Nothing is fetched —
/// the DTD text itself plays no part in reading a model.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ResolvedDocumentType {
    version: GinmlVersion,
    system_id: String,
}

impl ResolvedDocumentType {
    pub(crate) fn new(version: GinmlVersion, system_id: impl Into<String>) -> Self {
        Self {
            version,
            system_id: system_id.into(),
        }
    }

    /// The version of the GINML format the declaration names.
    pub fn version(&self) -> GinmlVersion {
        self.version
    }

    /// The system identifier the declaration carried, exactly as written.
    pub fn system_id(&self) -> &str {
        &self.system_id
    }
}

/// The document type declaration a `.ginml` document carries, and how reading resolved it.
///
/// `root_name` is the name the declaration gives the root element (`gxl` in every document the
/// GINsim project writes); `system_id` is the identifier of the `SYSTEM` (or second identifier of
/// the `PUBLIC`) part, exactly as written; `resolution` is [`None`] when the identifier is not in
/// the resolver's table — the reading reported it and continued without it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DocumentType {
    root_name: String,
    system_id: Option<String>,
    resolution: Option<ResolvedDocumentType>,
}

impl DocumentType {
    pub(crate) fn new(
        root_name: impl Into<String>,
        system_id: Option<String>,
        resolution: Option<ResolvedDocumentType>,
    ) -> Self {
        Self {
            root_name: root_name.into(),
            system_id,
            resolution,
        }
    }

    /// The root element name the declaration gives (`gxl` in the documents of the corpus).
    pub fn root_name(&self) -> &str {
        &self.root_name
    }

    /// The system identifier of the declaration, exactly as written, or [`None`] when the
    /// declaration carries none.
    pub fn system_id(&self) -> Option<&str> {
        self.system_id.as_deref()
    }

    /// How reading resolved the declaration: the version it names when the identifier is in the
    /// resolver's table, [`None`] when it is not (the reading then reported
    /// `unresolvable-document-type`).
    pub fn resolution(&self) -> Option<&ResolvedDocumentType> {
        self.resolution.as_ref()
    }

    /// Whether the declaration resolved against the resolver's table.
    pub fn is_resolved(&self) -> bool {
        self.resolution.is_some()
    }
}

/// Resolves the system identifiers of document type declarations **locally**.
///
/// A resolver answers one question — *is this system identifier one you know, and what does it
/// name?* — and its answer is a value the caller already holds or a local recognition. There is
/// no method that could fetch anything: an identifier the resolver does not know is refused
/// ([`None`]), and the reader reports it instead of looking it up elsewhere.
///
/// The default resolver, [`BundledGinmlDtds`], knows the identifiers the GINsim project writes.
/// A caller may supply its own through [`crate::ReadOptions::with_dtd_resolver`]; doing so cannot
/// make the reader fetch, because the reader only ever asks the resolver it holds.
pub trait DtdResolver: Send + Sync {
    /// Resolves `system_id` locally, or returns [`None`] to refuse it.
    ///
    /// Implementations must not contact the network or read the file system; the reader treats
    /// [`None`] as "unresolvable", reports it and continues.
    fn resolve(&self, system_id: &str) -> Option<ResolvedDocumentType>;
}

/// The default resolver: a local table of the document type identifiers the GINsim project is
/// known to write, with no way to fetch anything.
///
/// The table holds exactly the identifiers the GINsim software writes in the archives it
/// produces: the DTD of GINML 2.2 under the project's current domain, the DTD of GINML 2.1 under
/// the domain the software ran on when it wrote that identifier, and the same 2.1 DTD under the
/// `file://` identifier an older build wrote. An identifier outside the table is refused, and the
/// reading reports `unresolvable-document-type`.
#[derive(Debug, Default, Clone, Copy)]
pub struct BundledGinmlDtds;

/// The identifiers of [`BundledGinmlDtds`], paired with the version each names. Kept as data so
/// the tests can assert the table is exactly what the corpus writes.
const TABLE: &[(&str, GinmlVersion)] = &[
    ("http://ginsim.org/GINML_2_2.dtd", GinmlVersion::V2_2),
    (
        "http://gin.univ-mrs.fr/GINsim/GINML_2_1.dtd",
        GinmlVersion::V2_1,
    ),
    (
        "file://fr/univmrs/ibdm/GINsim/ressources/GINML_2_1.dtd",
        GinmlVersion::V2_1,
    ),
];

impl DtdResolver for BundledGinmlDtds {
    fn resolve(&self, system_id: &str) -> Option<ResolvedDocumentType> {
        TABLE
            .iter()
            .find(|(identifier, _)| *identifier == system_id)
            .map(|(_, version)| ResolvedDocumentType::new(*version, system_id))
    }
}

impl BundledGinmlDtds {
    /// The system identifiers in the table, in table order. Exposed so that a test (and a
    /// reader wondering what the crate knows) can see the whole table.
    pub fn identifiers() -> impl Iterator<Item = &'static str> {
        TABLE.iter().map(|(identifier, _)| *identifier)
    }
}

/// What the prolog scanner found where a document type declaration could be.
#[derive(Debug)]
pub(crate) enum ScanResult {
    /// The prolog carries no declaration.
    Absent,
    /// A well-formed declaration.
    Found(ScannedDoctype),
    /// Something starts with `<!DOCTYPE` but is not a declaration the scanner can read; the
    /// range of the malformed text is reported.
    Malformed(std::ops::Range<usize>),
}

/// A document type declaration as the prolog scanner read it.
#[derive(Debug)]
pub(crate) struct ScannedDoctype {
    /// The range of the whole `<!DOCTYPE ... >` declaration in the document text.
    pub span: std::ops::Range<usize>,
    /// The root element name the declaration gives.
    pub root_name: String,
    /// The `SYSTEM` identifier, when the declaration carries one.
    pub system_id: Option<String>,
}

/// Scans the prolog of an XML document (everything before the root element) for a document type
/// declaration.
///
/// Hand-written and deliberately conservative: it walks the prolog token by token (whitespace,
/// comments, processing instructions) and reads a `<!DOCTYPE` declaration when it meets one.
/// It accepts the two declaration shapes the format uses — `SYSTEM "id"` and `PUBLIC "pub"
/// "id"` — and reports everything else that starts with `<!DOCTYPE` as malformed rather than
/// guessing. A declaration inside a comment is not a declaration, and the scanner skips comments.
pub(crate) fn scan_doctype(text: &str) -> ScanResult {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        // Whitespace.
        if matches!(bytes[i], b' ' | b'\t' | b'\r' | b'\n') {
            i += 1;
            continue;
        }
        if !text[i..].starts_with("<") {
            // The root element (or something that is not a prolog construct): stop.
            break;
        }
        if text[i..].starts_with("<!--") {
            match text[i..].find("-->") {
                Some(end) => i += end + 3,
                None => break,
            }
            continue;
        }
        if text[i..].starts_with("<?") {
            match text[i..].find("?>") {
                Some(end) => i += end + 2,
                None => break,
            }
            continue;
        }
        if text[i..].starts_with("<!") {
            // A declaration of some kind; only DOCTYPE concerns us, and a malformed one must be
            // reported rather than skipped.
            let rest = &text[i..];
            if !rest.starts_with("<!DOCTYPE") && !rest.starts_with("<!doctype") {
                break;
            }
            return scan_one_doctype(text, i);
        }
        break;
    }
    ScanResult::Absent
}

/// Reads one `<!DOCTYPE ...>` declaration starting at `start`.
///
/// The declaration ends at the first `>`. The shapes accepted are `SYSTEM "id"` and
/// `PUBLIC "pub" "id"` (the second identifier is kept); anything else — a malformed name, an
/// unquoted identifier, an internal subset, trailing junk — is [`ScanResult::Malformed`].
fn scan_one_doctype(text: &str, start: usize) -> ScanResult {
    let rest = &text[start..];
    let Some(close) = rest.find('>') else {
        return ScanResult::Malformed(start..text.len());
    };
    let malformed = || ScanResult::Malformed(start..start + close + 1);
    let decl = &rest[..close]; // without the closing `>`
    let end = start + close + 1;

    let mut p = "<!DOCTYPE".len();
    p += skipped_whitespace(decl, p);
    // The root element name: up to whitespace or the end.
    let name_start = p;
    while p < decl.len() && !decl[p..].chars().next().unwrap().is_whitespace() {
        p += 1;
    }
    let root_name = &decl[name_start..p];
    let Some(first) = root_name.chars().next() else {
        return malformed();
    };
    if !is_name_start(first) {
        return malformed();
    }
    p += skipped_whitespace(decl, p);

    let mut system_id = None;
    let tail = &decl[p..];
    if let Some(after) = strip_keyword(tail, "SYSTEM") {
        // The bytes the keyword and the whitespace after it took.
        let keyword_width = tail.len() - after.len();
        let Some((content, consumed)) = parse_quoted(after) else {
            return malformed();
        };
        system_id = Some(content.to_string());
        p += keyword_width + consumed;
    } else if let Some(after) = strip_keyword(tail, "PUBLIC") {
        let keyword_width = tail.len() - after.len();
        let Some((_first_id, consumed)) = parse_quoted(after) else {
            return malformed();
        };
        let after_first = &after[consumed..];
        let between = skipped_whitespace(after_first, 0);
        let after_ws = &after_first[between..];
        let Some((second, consumed2)) = parse_quoted(after_ws) else {
            return malformed();
        };
        system_id = Some(second.to_string());
        p += keyword_width + consumed + between + consumed2;
    } else if tail.starts_with('[') {
        // An internal subset: outside the shapes the format uses.
        return malformed();
    }

    // Everything after the last part of the declaration must be whitespace.
    if !decl[p..].trim().is_empty() {
        return malformed();
    }

    ScanResult::Found(ScannedDoctype {
        span: start..end,
        root_name: root_name.to_string(),
        system_id,
    })
}

/// The number of whitespace bytes at or after `p` in `text`.
fn skipped_whitespace(text: &str, p: usize) -> usize {
    let mut n = 0;
    let mut rest = &text[p..];
    loop {
        let trimmed = rest.trim_start_matches(|c: char| c.is_whitespace());
        n += rest.len() - trimmed.len();
        if rest.len() == trimmed.len() {
            return n;
        }
        rest = trimmed;
    }
}

/// If `text` starts with `keyword` followed by whitespace, returns the rest.
fn strip_keyword<'a>(text: &'a str, keyword: &str) -> Option<&'a str> {
    let after = text.strip_prefix(keyword)?;
    let mut chars = after.chars();
    match chars.next() {
        Some(c) if c.is_whitespace() => Some(&after[c.len_utf8()..]),
        _ => None,
    }
}

/// Reads a quoted string at the start of `text`; returns its content and the number of bytes
/// consumed, closing quote included. The quote is `"` or `'`; the content is taken verbatim.
fn parse_quoted(text: &str) -> Option<(&str, usize)> {
    let mut chars = text.char_indices();
    let (_, open) = chars.next()?;
    if open != '"' && open != '\'' {
        return None;
    }
    let mut end = None;
    for (index, c) in chars {
        if c == open {
            end = Some(index);
            break;
        }
    }
    let end = end?;
    Some((&text[1..end], end + 1))
}

/// Whether `c` can start an XML name (a letter or `_`; the rest of the name is the XML parser's
/// business, and it rejects anything the name rules forbid).
fn is_name_start(c: char) -> bool {
    c.is_alphabetic() || c == '_'
}
