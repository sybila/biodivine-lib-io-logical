//! Recognising which file format a model is in, from its path and from its content.
//!
//! [`ModelFormat::detect`] looks at the content first and only falls back to the file extension
//! when the content says nothing. The content is the reliable signal: a BooleanNet file is
//! recognised by its `name* = expression` rules whatever it is called, an `.aeon` file by its
//! regulations and `$`-functions, and a `.bnet` file by its `targets, factors` header. Picking a
//! format from the extension alone is what loses information in some tools — for example a
//! BooleanNet reader that keeps a mapping from the names it sanitised back to the names as
//! written, and drops that mapping when it trusts the extension. The formats of this workspace do
//! not need such a mapping: [`biodivine-lib-io-booleannet`](https://docs.rs/biodivine-lib-io-booleannet)
//! keeps every name exactly as the file writes it (a `+` in a name is a perfectly good BooleanNet
//! name), so the names survive a read whatever the extension says, and a name a target format
//! cannot write is rewritten injectively by the converters rather than escaped into a collision.

use std::path::Path;

/// A model file format this library can read and write.
///
/// The set grows as formats are added; match it with a wildcard arm.
///
/// # Scope
///
/// The variants are the three text Boolean formats (`.aeon`, `.bnet`, BooleanNet), which the
/// workspace's text-format goals delivered together with detection. The other formats of the
/// workspace — TabularQual, GINsim, MaBoSS, SBML-qual and BMA — have converters but no variant
/// and no content detection here yet; detection for them (a `.zginml` is a zip with a GINsim
/// doctype, a workbook a zip with `[Content_Types].xml`, …) arrives with the `biodivine.convert`
/// entry point of the Python bindings, which picks formats from files.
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
}

impl ModelFormat {
    /// The format the file extension suggests, or `None` when the extension is not one of the
    /// known ones. This is only a hint: [`detect`](ModelFormat::detect) prefers the content,
    /// because the extension alone can be wrong or missing.
    ///
    /// The extensions follow the formats as they are conventionally named: `.aeon`, `.bnet`,
    /// `.booleannet`, and a `.txt` whose stem ends in `.booleannet` (the `model.booleannet.txt`
    /// convention).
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
            _ => None,
        }
    }

    /// The format the content is in, decided by the first line that is neither blank nor a
    /// comment, or `None` when that line (or the absence of one) matches no format.
    ///
    /// A `.bnet` file is recognised by its `targets, factors` header in any accepted spelling; an
    /// `.aeon` file by a `$`-function or a regulation; a BooleanNet file by a `name* = expression`
    /// rule or an initial-value statement.
    ///
    /// ```
    /// use biodivine_lib_io_logical::ModelFormat;
    ///
    /// assert_eq!(ModelFormat::from_content("targets, factors\na, b\n"), Some(ModelFormat::Bnet));
    /// assert_eq!(ModelFormat::from_content("a -> b\n$b: a\n"), Some(ModelFormat::Aeon));
    /// assert_eq!(ModelFormat::from_content("a* = b and c\n"), Some(ModelFormat::Booleannet));
    /// // A wrong extension does not matter: the content decides.
    /// assert_eq!(ModelFormat::from_content("# a comment\n\na* = not b\n"), Some(ModelFormat::Booleannet));
    /// ```
    pub fn from_content(text: &str) -> Option<ModelFormat> {
        // A leading byte-order mark is not part of the first line.
        let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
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
            return None;
        }
        None
    }

    /// The format of a model given its path and content: the content decides, and the extension
    /// is the fallback when the content is only comments or empty.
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
}

/// Whether a `.txt` path is the `model.booleannet.txt` convention: its stem ends in `.booleannet`.
fn is_booleannet_txt(path: &Path) -> bool {
    path.file_stem()
        .and_then(|stem| stem.to_str())
        .is_some_and(|stem| stem.ends_with(".booleannet"))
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
