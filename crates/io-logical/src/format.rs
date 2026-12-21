//! Recognising which file format a model is in, from its path and from its content.
//!
//! [`ModelFormat::detect`] and [`ModelFormat::detect_bytes`] look at the content first and only
//! fall back to the file extension when the content says nothing. The content is the reliable
//! signal: a BooleanNet file is recognised by its `name* = expression` rules whatever it is
//! called, an `.aeon` file by its regulations and `$`-functions, a `.bnet` file by its
//! `targets, factors` header, an SBML document by its `<sbml>` root element, a BMA model by its
//! JSON object or XML document, a MaBoSS network by its `node … { … }` declarations, and the two
//! archive formats by what they are: a `.zginml` is a zip holding a GINsim document, an XLSX
//! workbook a zip holding `[Content_Types].xml`. Picking a format from the extension alone is
//! what loses information in some tools — for example a BooleanNet reader that keeps a mapping
//! from the names it sanitised back to the names as written, and drops that mapping when it
//! trusts the extension. The formats of this workspace do not need such a mapping:
//! [`biodivine-lib-io-booleannet`](https://docs.rs/biodivine-lib-io-booleannet) keeps every name
//! exactly as the file writes it (a `+` in a name is a perfectly good BooleanNet name), so the
//! names survive a read whatever the extension says, and a name a target format cannot write is
//! rewritten injectively by the converters rather than escaped into a collision.
//!
//! # What each format is recognised by
//!
//! - **`.aeon`**: a `$`-function or a regulation line (`a -> b`).
//! - **`.bnet`**: the `targets, factors` header in any accepted spelling.
//! - **BooleanNet**: a `name* = expression` rule or an initial-value statement.
//! - **MaBoSS**: a `node Name { … }` declaration. The comment styles `//`, `/* … */` and `#` are
//!   skipped before the decision, because a `.bnd` file usually opens with them. A lone `.cfg`
//!   configuration is *not* a model and is not recognised from its content (its `key=value;`
//!   lines are plain text); the `.bnd` extension and the node declarations are the signals.
//! - **SBML-qual**: an XML document whose root element is `<sbml>`.
//! - **BMA**: a JSON object with the `"Model"` and `"Variables"` keys, or an XML document whose
//!   root element is `<Model>`, `<AnalysisInput>` or `<BMA>` (the spellings the BMA tools write).
//! - **GINsim**: a zip archive holding an entry under `GINsim-data/` (zip entry names are stored
//!   uncompressed, so this is a byte scan, not an unpacking).
//! - **TabularQual**: an XLSX workbook — a zip holding `[Content_Types].xml` — or a CSV file
//!   named `<prefix>_<Sheet>.csv` for one of the four sheets of the format. A CSV *directory* is
//!   a bundle rather than a file; the detection of a path decides that, not the content.
//!
//! Anything else — a text file in no known format, an empty file, a zip of unknown content — is
//! `None` from the content side; the extension is consulted only as a fallback.

use std::path::Path;

/// The first four bytes of every zip archive: the local file header signature `PK\x03\x04`.
const ZIP_MAGIC: &[u8] = b"PK\x03\x04";

/// A model file format this library can read and write.
///
/// The set grows as formats are added; match it with a wildcard arm.
///
/// # Scope
///
/// Every format of the workspace has a variant and content detection: the three Boolean text
/// formats (`.aeon`, `.bnet`, BooleanNet), TabularQual (CSV and XLSX), GINsim (`.zginml`),
/// MaBoSS (`.bnd`), SBML-qual and BMA (JSON and XML). The module documentation says what each
/// format is recognised by and what is left to the extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ModelFormat {
    /// The `.aeon` format: regulations and `$`-functions with uninterpreted function parameters.
    Aeon,
    /// The `.bnet` truth-table format: a `targets, factors` header and one line per target.
    Bnet,
    /// The BooleanNet text format: `name* = expression` rules with the operators `not`, `and`,
    /// `or`.
    Booleannet,
    /// The TabularQual format: a directory of CSV sheets or an XLSX workbook.
    TabularQual,
    /// The GINsim format: a `.zginml` archive with a GINML document, layout and initial states.
    Ginsim,
    /// The MaBoSS format: a `.bnd` network whose rates define the dynamics, with `.cfg`
    /// configurations.
    MaBoSS,
    /// An SBML document with qualified (multi-valued) transitions.
    Sbml,
    /// The BMA format: its JSON and XML documents.
    Bma,
}

impl ModelFormat {
    /// The format the file extension suggests, or `None` when the extension is not one of the
    /// known ones. This is only a hint: [`detect`](ModelFormat::detect) prefers the content,
    /// because the extension alone can be wrong or missing.
    ///
    /// The extensions follow the formats as they are conventionally named: `.aeon`, `.bnet`,
    /// `.booleannet`, and a `.txt` whose stem ends in `.booleannet` (the `model.booleannet.txt`
    /// convention); `.zginml`, `.xlsx`, `.bnd`, `.sbml` and `.xml` (the extension of the
    /// workspace's XML model formats, where SBML is the one a bare name suggests); a `.csv`
    /// whose stem ends in one of the four sheet names of TabularQual (`<prefix>_<Sheet>.csv`);
    /// and a `.json` whose stem ends in `.bma` (the `model.bma.json` convention).
    ///
    /// ```
    /// use biodivine_lib_io_logical::ModelFormat;
    /// use std::path::Path;
    ///
    /// assert_eq!(ModelFormat::from_path(Path::new("model.aeon")), Some(ModelFormat::Aeon));
    /// assert_eq!(ModelFormat::from_path(Path::new("model.bnet")), Some(ModelFormat::Bnet));
    /// assert_eq!(
    ///     ModelFormat::from_path(Path::new("model.booleannet.txt")),
    ///     Some(ModelFormat::Booleannet)
    /// );
    /// assert_eq!(ModelFormat::from_path(Path::new("model.zginml")), Some(ModelFormat::Ginsim));
    /// assert_eq!(ModelFormat::from_path(Path::new("model.bnd")), Some(ModelFormat::MaBoSS));
    /// assert_eq!(
    ///     ModelFormat::from_path(Path::new("Example_Species.csv")),
    ///     Some(ModelFormat::TabularQual)
    /// );
    /// assert_eq!(ModelFormat::from_path(Path::new("model.xyz")), None);
    /// ```
    pub fn from_path(path: &Path) -> Option<ModelFormat> {
        let extension = path.extension().and_then(|e| e.to_str());
        match extension {
            Some("aeon") => Some(ModelFormat::Aeon),
            Some("bnet") => Some(ModelFormat::Bnet),
            Some("booleannet") => Some(ModelFormat::Booleannet),
            // The `model.booleannet.txt` convention: a `.txt` whose stem ends in `.booleannet`.
            Some("txt") if is_booleannet_txt(path) => Some(ModelFormat::Booleannet),
            Some("zginml") => Some(ModelFormat::Ginsim),
            Some("xlsx") => Some(ModelFormat::TabularQual),
            Some("bnd") => Some(ModelFormat::MaBoSS),
            Some("sbml") => Some(ModelFormat::Sbml),
            // `.xml` is the extension of the workspace's XML model formats; SBML is the one a
            // bare name suggests, and the content decides between the two when there is any:
            // a BMA XML document is recognized by its root element whatever the extension.
            Some("xml") => Some(ModelFormat::Sbml),
            // The `<prefix>_<Sheet>.csv` convention of the TabularQual CSV export.
            Some("csv") if is_tabular_qual_csv(path) => Some(ModelFormat::TabularQual),
            // The `model.bma.json` convention: a `.json` whose stem ends in `.bma`.
            Some("json") if is_bma_json(path) => Some(ModelFormat::Bma),
            _ => None,
        }
    }

    /// The format the text is in, decided by its first meaningful content, or `None` when that
    /// (or the absence of one) matches no format.
    ///
    /// A `.bnet` file is recognised by its `targets, factors` header in any accepted spelling; an
    /// `.aeon` file by a `$`-function or a regulation; a BooleanNet file by a `name* = expression`
    /// rule or an initial-value statement; a MaBoSS network by a `node Name { … }` declaration.
    /// An XML document is recognised by its root element (`<sbml>` is SBML-qual; `<Model>`,
    /// `<AnalysisInput>` or `<BMA>` is BMA), and a JSON object by its `"Model"` and `"Variables"`
    /// keys (BMA).
    ///
    /// ```
    /// use biodivine_lib_io_logical::ModelFormat;
    ///
    /// assert_eq!(ModelFormat::from_content("targets, factors\na, b\n"), Some(ModelFormat::Bnet));
    /// assert_eq!(ModelFormat::from_content("a -> b\n$b: a\n"), Some(ModelFormat::Aeon));
    /// assert_eq!(ModelFormat::from_content("a* = b and c\n"), Some(ModelFormat::Booleannet));
    /// // A wrong extension does not matter: the content decides.
    /// assert_eq!(ModelFormat::from_content("# a comment\n\na* = not b\n"), Some(ModelFormat::Booleannet));
    /// assert_eq!(
    ///     ModelFormat::from_content("<?xml version=\"1.0\"?>\n<sbml level=\"3\" version=\"5\"/>"),
    ///     Some(ModelFormat::Sbml)
    /// );
    /// assert_eq!(
    ///     ModelFormat::from_content("{\"Model\": {\"Variables\": []}}"),
    ///     Some(ModelFormat::Bma)
    /// );
    /// assert_eq!(
    ///     ModelFormat::from_content("// a MaBoSS network\nnode a {\n  logic = a;\n}\n"),
    ///     Some(ModelFormat::MaBoSS)
    /// );
    /// ```
    pub fn from_content(text: &str) -> Option<ModelFormat> {
        // A leading byte-order mark is not part of the content.
        let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
        let trimmed = text.trim_start();
        // A JSON object is a BMA model when it has the shape of one.
        if trimmed.starts_with('{') {
            return is_bma_json_text(trimmed).then_some(ModelFormat::Bma);
        }
        // An XML document is decided by its root element.
        if trimmed.starts_with('<') {
            return match xml_root_tag(trimmed) {
                Some("sbml") => Some(ModelFormat::Sbml),
                // The three spellings of a BMA XML document: the one this workspace writes, and
                // the two the BMA tools write.
                Some("Model") | Some("AnalysisInput") | Some("BMA") => Some(ModelFormat::Bma),
                _ => None,
            };
        }
        // The first meaningful line of a line-based format decides; the comment styles of every
        // line-based format here are `#`, `//` and `/* … */`.
        let mut in_block_comment = false;
        for line in text.lines() {
            let trimmed = line.trim();
            if in_block_comment {
                if trimmed.contains("*/") {
                    in_block_comment = false;
                }
                continue;
            }
            if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with("//") {
                continue;
            }
            if trimmed.starts_with("/*") {
                if !trimmed.contains("*/") {
                    in_block_comment = true;
                }
                continue;
            }
            // The first meaningful line decides; anything else is not one of these formats.
            if is_bnet_header(trimmed) {
                return Some(ModelFormat::Bnet);
            }
            if trimmed.starts_with('$') || is_aeon_regulation(trimmed) {
                return Some(ModelFormat::Aeon);
            }
            if is_booleannet_rule(trimmed) || is_booleannet_initial(trimmed) {
                return Some(ModelFormat::Booleannet);
            }
            if is_maboss_node(trimmed) {
                return Some(ModelFormat::MaBoSS);
            }
            return None;
        }
        None
    }

    /// The format the bytes are in: the zip containers (GINsim, XLSX) by their signature and
    /// their entry names, every text format by its content read as UTF-8.
    ///
    /// The zip entry names are stored uncompressed, so the archive formats are recognised by a
    /// byte scan without unpacking: an entry under `GINsim-data/` is GINsim, and
    /// `[Content_Types].xml` marks an XLSX workbook (TabularQual). Bytes that are not UTF-8 and
    /// not a zip are `None`.
    ///
    /// ```
    /// use biodivine_lib_io_logical::ModelFormat;
    ///
    /// assert_eq!(
    ///     ModelFormat::from_bytes(b"a* = b and c\n"),
    ///     Some(ModelFormat::Booleannet)
    /// );
    /// assert_eq!(ModelFormat::from_bytes(&[0x80, 0x81, 0x82]), None);
    /// ```
    pub fn from_bytes(bytes: &[u8]) -> Option<ModelFormat> {
        if bytes.starts_with(ZIP_MAGIC) {
            return if contains_subsequence(bytes, b"GINsim-data/") {
                Some(ModelFormat::Ginsim)
            } else if contains_subsequence(bytes, b"[Content_Types].xml") {
                // Every XLSX workbook is a zip with `[Content_Types].xml`; of the formats of
                // this workspace, only TabularQual reads workbooks.
                Some(ModelFormat::TabularQual)
            } else {
                None
            };
        }
        std::str::from_utf8(bytes).ok().and_then(Self::from_content)
    }

    /// The format of a model given its path and content as text: the content decides, and the
    /// extension is the fallback when the content is only comments or empty.
    ///
    /// ```
    /// use biodivine_lib_io_logical::ModelFormat;
    /// use std::path::Path;
    ///
    /// // The content wins even when the extension would suggest otherwise.
    /// assert_eq!(
    ///     ModelFormat::detect(Some(Path::new("model.aeon")), "a* = b\n"),
    ///     Some(ModelFormat::Booleannet)
    /// );
    /// // With nothing to read, the extension is the fallback.
    /// assert_eq!(
    ///     ModelFormat::detect(Some(Path::new("model.bnet")), "# only a comment\n"),
    ///     Some(ModelFormat::Bnet)
    /// );
    /// ```
    pub fn detect(path: Option<&Path>, text: &str) -> Option<ModelFormat> {
        Self::from_content(text).or_else(|| path.and_then(Self::from_path))
    }

    /// The format of a model given its path and content as bytes: [`from_bytes`](Self::from_bytes)
    /// decides, and the extension is the fallback when the bytes say nothing.
    ///
    /// ```
    /// use biodivine_lib_io_logical::ModelFormat;
    /// use std::path::Path;
    ///
    /// assert_eq!(
    ///     ModelFormat::detect_bytes(None, b"targets, factors\na, b\n"),
    ///     Some(ModelFormat::Bnet)
    /// );
    /// // An empty file is decided by its extension.
    /// assert_eq!(
    ///     ModelFormat::detect_bytes(Some(Path::new("model.zginml")), b""),
    ///     Some(ModelFormat::Ginsim)
    /// );
    /// ```
    pub fn detect_bytes(path: Option<&Path>, bytes: &[u8]) -> Option<ModelFormat> {
        Self::from_bytes(bytes).or_else(|| path.and_then(Self::from_path))
    }
}

/// Whether a `.txt` path is the `model.booleannet.txt` convention: its stem ends in `.booleannet`.
fn is_booleannet_txt(path: &Path) -> bool {
    path.file_stem()
        .and_then(|stem| stem.to_str())
        .is_some_and(|stem| stem.ends_with(".booleannet"))
}

/// Whether a `.csv` path is the `<prefix>_<Sheet>.csv` convention of TabularQual: its stem ends
/// in one of the four sheet names of the format, preceded by an underscore.
fn is_tabular_qual_csv(path: &Path) -> bool {
    let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
        return false;
    };
    ["_Model", "_Species", "_Transitions", "_Interactions"]
        .iter()
        .any(|sheet| stem.len() > sheet.len() && stem.ends_with(sheet))
}

/// Whether a `.json` path is the `model.bma.json` convention: its stem ends in `.bma`.
fn is_bma_json(path: &Path) -> bool {
    path.file_stem()
        .and_then(|stem| stem.to_str())
        .is_some_and(|stem| stem.ends_with(".bma"))
}

/// Whether a text is a BMA JSON model: an object with the `"Model"` and `"Variables"` keys that
/// every BMA document holds. The check is on the content's shape, not a full parse: the reader
/// reports what the document really is.
fn is_bma_json_text(text: &str) -> bool {
    text.contains("\"Model\"") && text.contains("\"Variables\"")
}

/// The name of the root element of an XML document, or `None` when the text opens with no
/// element: the XML declaration `<?xml …?>`, the comments `<!-- … -->` and the doctype
/// `<!DOCTYPE …>` are skipped.
fn xml_root_tag(text: &str) -> Option<&str> {
    let mut rest = text;
    loop {
        let open = rest.find('<')?;
        rest = &rest[open + 1..];
        // Skip the declarations, the comments and the doctypes; anything else opens the root.
        if rest.starts_with('?') {
            rest = &rest[rest.find("?>")? + 2..];
            continue;
        }
        if rest.starts_with("!--") {
            rest = &rest[rest.find("-->")? + 3..];
            continue;
        }
        if rest.starts_with('!') {
            rest = &rest[rest.find('>')? + 1..];
            continue;
        }
        let end = rest
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == ':'))
            .unwrap_or(rest.len());
        if end == 0 {
            return None;
        }
        return Some(&rest[..end]);
    }
}

/// Whether `line` is a `.bnet` header in any accepted spelling: `targets` then a comma then
/// `factors` or `functions`, optionally then `, probabilities`, in any case and spacing.
fn is_bnet_header(line: &str) -> bool {
    let parts: Vec<&str> = line.split(',').map(|part| part.trim()).collect();
    let second = matches!(parts.get(1).map(|p| p.to_lowercase()), Some(word) if word == "factors" || word == "functions");
    match parts.len() {
        2 => parts[0].eq_ignore_ascii_case("targets") && second,
        3 => {
            parts[0].eq_ignore_ascii_case("targets")
                && second
                && parts[2].eq_ignore_ascii_case("probabilities")
        }
        _ => false,
    }
}

/// Whether `line` is an `.aeon` regulation: a source, one of the six regulation arrows, and a
/// target, as three whitespace-separated tokens.
fn is_aeon_regulation(line: &str) -> bool {
    let tokens: Vec<&str> = line.split_whitespace().collect();
    tokens.len() == 3 && matches!(tokens[1], "->" | "->?" | "-?" | "-??" | "-|" | "-|?")
}

/// Whether `line` is a MaBoSS node declaration: the `node` keyword and a name, with or without
/// the opening brace.
fn is_maboss_node(line: &str) -> bool {
    let mut tokens = line.split_whitespace();
    matches!(tokens.next(), Some(first) if first.eq_ignore_ascii_case("node"))
        && tokens.next().is_some()
}

/// Removes a leading rank label (`5: `) from a BooleanNet line, if it has one.
fn strip_rank(line: &str) -> &str {
    let trimmed = line.trim_start();
    let Some(colon) = trimmed.find(':') else {
        return trimmed;
    };
    let (rank, rest) = trimmed.split_at(colon);
    if !rank.is_empty() && rank.chars().all(|c| c.is_ascii_digit()) {
        rest.trim_start()
    } else {
        trimmed
    }
}

/// Whether `line` is a BooleanNet update rule: a target ending in `*`, then `=`, after an optional
/// rank label.
fn is_booleannet_rule(line: &str) -> bool {
    let line = strip_rank(line);
    match line.find('*') {
        Some(star) => line[star + 1..].trim_start().starts_with('='),
        None => false,
    }
}

/// Whether `line` is a BooleanNet initial-value statement: names chained with `=`, ending in
/// `True`, `False` or `Random`, and with no `*` (which would make it a rule).
fn is_booleannet_initial(line: &str) -> bool {
    if line.contains('*') {
        return false;
    }
    let trimmed = line.trim_end();
    trimmed.contains('=')
        && (trimmed.ends_with("True") || trimmed.ends_with("False") || trimmed.ends_with("Random"))
}

/// Whether `needle` occurs in `haystack`. The archives are scanned for entry names, which the
/// zip format stores uncompressed, so no unpacking is needed; a plain scan is the whole job.
fn contains_subsequence(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}
