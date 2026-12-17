//! The text form of a whole model: the sheets of the model, one section per sheet.
//!
//! The format itself is a set of CSV files — a directory of `<prefix>_<Sheet>.csv` files — and a
//! directory has no single text. The text form of [`crate::TabularQualModel`] therefore holds
//! the sheets in order, each introduced by a section marker:
//!
//! ```text
//! === Species.csv
//! Species_ID,Name
//! A,RELA
//!
//! === Transitions.csv
//! Target,Rule
//! A,TRUE
//! ```
//!
//! A marker is a line that starts with `=== ` and ends with `.csv`; the rest is the name of the
//! file the sheet would live in. The scanner that splits the sections is quote-aware, so a cell
//! that holds a line break — and with it a line that starts with `=== ` — stays inside its
//! section; and the writer quotes a cell that begins with `=== `, so the two ends agree on every
//! model.
//!
//! `parse` and `FromStr` read this form, [`core::fmt::Display`] writes it, and
//! [`crate::TabularQualModel::read_parts`] and [`crate::TabularQualModel::write_parts`] carry the
//! same content as the `(file name, CSV text)` pairs of the file-system form.

use biodivine_lib_io_core::Span;

/// One section of the text form: the byte range of its content in the whole text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Section {
    /// The file name of the section, quotes included: `Species.csv`.
    pub file_name: String,
    /// The byte range of the content, without the marker line and without the line end that
    /// follows the marker.
    pub content: (usize, usize),
}

/// Splits the text form into its sections.
///
/// The error is `(span, message)` of the first structural problem; the caller turns it into a
/// diagnostic. Content before the first marker is an error: the form starts with a section.
pub(crate) fn split(text: &str) -> Result<Vec<Section>, (Span, String)> {
    let bytes = text.as_bytes();
    let mut sections: Vec<Section> = Vec::new();
    let mut current: Option<(String, usize)> = None; // (file name, content start)
    let mut line_start = 0usize;
    let mut in_quotes = false;
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'\n' || bytes[i] == b'\r' {
            let end = line_end_len(bytes, i);
            let line = &text[line_start..i];
            if !in_quotes {
                if let Some(file_name) = marker_of(line) {
                    if let Some((file_name, content_start)) = current.take() {
                        sections.push(Section {
                            file_name,
                            content: (content_start, line_start),
                        });
                    }
                    current = Some((file_name.to_owned(), i + end));
                    line_start = i + end;
                    i = line_start;
                    continue;
                } else if current.is_none() && !line.trim().is_empty() {
                    return Err((
                        Span::new(line_start, i),
                        "the text form of a model holds sections; the first line must be a \
                         section marker such as `=== Species.csv`"
                            .to_owned(),
                    ));
                }
            }
            line_start = i + end;
            i = line_start;
            continue;
        }
        if bytes[i] == b'"' {
            // Quote tracking mirrors the CSV reader closely enough for the section scan: inside
            // a quoted cell the quote characters come in pairs (a doubled quote is two), and a
            // line break inside quotes does not end a logical line.
            in_quotes = !in_quotes;
        }
        i += 1;
    }
    // The last line, without its line end.
    if line_start < bytes.len() {
        let line = &text[line_start..];
        if !in_quotes {
            if let Some(file_name) = marker_of(line) {
                if let Some((file_name, content_start)) = current.take() {
                    sections.push(Section {
                        file_name,
                        content: (content_start, line_start),
                    });
                }
                current = Some((file_name.to_owned(), bytes.len()));
            } else if current.is_none() && !line.trim().is_empty() {
                return Err((
                    Span::new(line_start, bytes.len()),
                    "the text form of a model holds sections; the first line must be a section \
                     marker such as `=== Species.csv`"
                        .to_owned(),
                ));
            }
        }
    }
    if let Some((file_name, content_start)) = current {
        sections.push(Section {
            file_name,
            content: (content_start, text.len()),
        });
    }
    if sections.is_empty() {
        return Err((
            Span::new(0, text.len()),
            "the text form of a model holds sections; the text is empty".to_owned(),
        ));
    }
    Ok(sections)
}

/// The length of the line end at `i` (0, 1 or 2 bytes).
fn line_end_len(bytes: &[u8], i: usize) -> usize {
    if bytes.get(i) == Some(&b'\r') && bytes.get(i + 1) == Some(&b'\n') {
        2
    } else if bytes.get(i).is_some() {
        1
    } else {
        0
    }
}

/// Whether `line` is a section marker, and the file name it names.
///
/// A marker is a line that starts with `=== ` and ends with `.csv`, with at least one character
/// of file name before the extension. A line that merely starts with `=== ` — for example a line
/// inside a quoted cell, which the writer never produces unquoted — is not a marker.
fn marker_of(line: &str) -> Option<&str> {
    let rest = line.strip_prefix("=== ")?;
    if rest.len() > ".csv".len()
        && rest.ends_with(".csv")
        && !rest.contains('\n')
        && !rest.contains('\r')
    {
        Some(rest)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sections_are_found_in_order() {
        let text = "=== Species.csv\nSpecies_ID,Name\nA,RELA\n\n=== Transitions.csv\nTarget,Rule\nA,TRUE\n";
        let sections = split(text).expect("valid");
        assert_eq!(sections.len(), 2);
        assert_eq!(sections[0].file_name, "Species.csv");
        // The content of a section holds everything up to the next marker, the blank line
        // between the two included; the CSV reader skips blank lines.
        assert_eq!(
            &text[sections[0].content.0..sections[0].content.1],
            "Species_ID,Name\nA,RELA\n\n"
        );
        assert_eq!(sections[1].file_name, "Transitions.csv");
        assert_eq!(
            &text[sections[1].content.0..sections[1].content.1],
            "Target,Rule\nA,TRUE\n"
        );
    }

    #[test]
    fn text_before_the_first_marker_is_an_error() {
        let err = split("Species_ID,Name\n").expect_err("no marker");
        assert!(err.1.contains("section"));
    }

    #[test]
    fn an_empty_text_is_an_error() {
        assert!(split("").is_err());
        assert!(split("\n\n").is_err());
    }

    #[test]
    fn a_marker_without_a_file_name_is_an_error() {
        assert!(split("=== \na,b\n").is_err());
        assert!(split("=== Species\na,b\n").is_err());
    }

    #[test]
    fn carriage_returns_are_line_ends() {
        let text = "=== Species.csv\r\nSpecies_ID\r\nA\r\n";
        let sections = split(text).expect("valid");
        assert_eq!(sections.len(), 1);
        assert_eq!(
            &text[sections[0].content.0..sections[0].content.1],
            "Species_ID\r\nA\r\n"
        );
    }
}
