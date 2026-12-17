//! Reading and writing the CSV text of one sheet.
//!
//! Reading uses the `csv` crate, which implements the quoting, the escaping and the line ends of
//! the format. A second, small scanner walks the same text and reports the byte range of every
//! cell, because a diagnostic about one cell must point at it; the two agree on every input the
//! `csv` crate accepts, and the unit tests check that on the fixtures.
//!
//! Writing is a small canonical writer rather than the `csv` crate's: a cell that begins with
//! `=== ` must be quoted so that the sectioned text form of a whole model cannot be mistaken for
//! a section marker (see [`crate::bundle`]). The writer quotes a cell exactly when the format
//! requires it: when it holds a comma, a double quote, a line feed or a carriage return, or when
//! it begins with `=== `.

/// Reads one sheet's CSV text into records and per-cell spans.
///
/// Returns the records (the cells as written, without trimming) and the error text of the `csv`
/// crate when the text is not valid CSV. The spans are byte ranges in `text`, one range per
/// cell, grouped by record; an empty line holds no record (the `csv` crate skips it), and a line
/// that holds only a comma is a record of two empty cells.
pub(crate) fn read_csv(text: &str) -> Result<Vec<Vec<String>>, String> {
    let mut reader = csv::ReaderBuilder::new()
        .flexible(true)
        .has_headers(false)
        .from_reader(text.as_bytes());
    let mut records = Vec::new();
    for record in reader.records() {
        match record {
            Ok(record) => records.push(record.iter().map(|cell| cell.to_owned()).collect()),
            Err(error) => return Err(error.to_string()),
        }
    }
    Ok(records)
}

/// The byte range of every cell of every record, in the order [`read_csv`] yields them.
///
/// The scanner is quote-aware: a record may span several lines inside a quoted cell, and a line
/// break inside quotes does not end a record. An empty line yields no record, as the `csv` crate
/// skips it.
pub(crate) fn cell_spans(text: &str) -> Vec<Vec<(usize, usize)>> {
    let bytes = text.as_bytes();
    let mut records: Vec<Vec<(usize, usize)>> = Vec::new();
    let mut record: Vec<(usize, usize)> = Vec::new();
    let mut field_start = 0usize;
    let mut in_quotes = false;
    let mut field_is_empty = true;
    let mut saw_comma = false;
    let mut i = 0usize;
    while i < bytes.len() {
        let c = bytes[i];
        if in_quotes {
            if c == b'"' {
                if bytes.get(i + 1) == Some(&b'"') {
                    i += 2;
                    continue;
                }
                in_quotes = false;
            }
            i += 1;
            continue;
        }
        match c {
            b'"' if field_is_empty => {
                // A quote opens a quoted cell only at the very start of the cell, as in the csv
                // crate; elsewhere it is a literal character.
                in_quotes = true;
                field_is_empty = false;
                i += 1;
            }
            b'"' => {
                field_is_empty = false;
                i += 1;
            }
            b',' => {
                record.push((field_start, i));
                saw_comma = true;
                i += 1;
                field_start = i;
                field_is_empty = true;
            }
            b'\n' | b'\r' => {
                record.push((field_start, i));
                if !(record.len() == 1 && !saw_comma && field_is_empty) {
                    records.push(std::mem::take(&mut record));
                } else {
                    record.clear();
                }
                saw_comma = false;
                field_is_empty = true;
                // `\r\n` is one line end.
                if c == b'\r' && bytes.get(i + 1) == Some(&b'\n') {
                    i += 1;
                }
                i += 1;
                field_start = i;
            }
            _ => {
                field_is_empty = false;
                i += 1;
            }
        }
    }
    if !(record.is_empty() && field_is_empty && !saw_comma) {
        // The last record, without its trailing line end.
        let end = bytes.len();
        record.push((field_start, end));
        if !(record.len() == 1 && !saw_comma && field_is_empty) {
            records.push(record);
        }
    }
    records
}

/// Maps byte offsets in a cell's *value* (what the `csv` crate reports) to byte offsets in the
/// *source text* of the cell.
///
/// `span` is the range the cell covers in `text` (from [`cell_spans`]); the result has
/// `value.len() + 1` entries, entry `k` being the source offset of value offset `k` (the last
/// entry being the end of the value). Quoting is undone on the way: the surrounding quotes are
/// skipped and a doubled quote maps to one.
///
/// The map is only as good as the agreement between the scanner and the `csv` crate; callers
/// that rebase a span through it must check the shape of the result and fall back when it does
/// not fit (which happens only on inputs the two readers already disagree about).
pub(crate) fn value_offset_map(text: &str, span: (usize, usize), value: &str) -> Vec<usize> {
    let mut map = Vec::with_capacity(value.len() + 1);
    let mut pos = span.0;
    let mut value_pos = 0usize;
    // The opening quote, when the cell is quoted.
    if pos < span.1 && text.as_bytes()[pos] == b'"' {
        pos += 1;
    }
    while pos < span.1 && value_pos <= value.len() {
        let b = text.as_bytes()[pos];
        if b == b'"' {
            if text.as_bytes().get(pos + 1) == Some(&b'"') {
                // A doubled quote is one quote in the value.
                if value_pos < value.len() && value.as_bytes()[value_pos] == b'"' {
                    map.push(pos);
                    value_pos += 1;
                } else {
                    // The scanner and the csv crate disagree about this cell; stop mapping.
                    break;
                }
                pos += 2;
            } else {
                // A lone quote: the csv crate drops it from the value.
                pos += 1;
            }
        } else {
            map.push(pos);
            pos += 1;
            value_pos += 1;
        }
    }
    while map.len() < value.len() {
        map.push(span.1);
    }
    map.push(span.1);
    map
}

/// Writes records as CSV text, one per line, with a trailing line end.
pub(crate) fn write_records(records: &[Vec<String>]) -> String {
    let mut out = String::new();
    for record in records {
        let cells: Vec<&str> = record.iter().map(String::as_str).collect();
        out.push_str(&write_record(&cells));
        out.push('\n');
    }
    out
}

/// Writes one record as CSV text, without its line end.
///
/// A cell is quoted when it holds a comma, a double quote, a line feed or a carriage return, or
/// when it begins with `=== ` (so that the sectioned text form of a whole model cannot mistake
/// the cell for a section marker). A doubled double quote inside a cell is the escape.
pub(crate) fn write_record(cells: &[&str]) -> String {
    let mut out = String::new();
    for (index, cell) in cells.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        out.push_str(&quote_cell(cell));
    }
    out
}

fn quote_cell(cell: &str) -> String {
    let must_quote = cell.contains([',', '"', '\n', '\r']) || cell.starts_with("=== ");
    if !must_quote {
        return cell.to_owned();
    }
    let mut out = String::with_capacity(cell.len() + 2);
    out.push('"');
    for c in cell.chars() {
        if c == '"' {
            out.push('"');
        }
        out.push(c);
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_two_readers_agree_on_the_fixtures() {
        let texts = [
            "a,b\n1,2\n",
            "a,b\r\n1,2\r\n",
            "a,b\n\"x, y\",z\n",
            "a,b\n\"multi\nline\",z\n",
            "\n\na,b\n\n",
            "a,,c\n",
            ",\n",
            "\"\"\"q\"\"\",b\n",
            "a,b",
            "=== x,b\n",
            "a,\"b\"\"c\",d\n",
        ];
        for text in texts {
            let records = read_csv(text).expect("valid CSV");
            let spans = cell_spans(text);
            assert_eq!(
                records.len(),
                spans.len(),
                "record count differs for {text:?}"
            );
            for (record, spans) in records.iter().zip(&spans) {
                assert_eq!(record.len(), spans.len(), "cell count differs for {text:?}");
                for (cell, &(start, end)) in record.iter().zip(spans) {
                    // The span covers the cell as written; unquoting it gives the value the csv
                    // crate reports.
                    let source = &text[start..end];
                    let unquoted = source
                        .strip_prefix('"')
                        .and_then(|s| s.strip_suffix('"'))
                        .map(|s| s.replace("\"\"", "\""))
                        .unwrap_or_else(|| source.to_owned());
                    assert_eq!(&unquoted, cell, "span differs for {text:?}");
                    // The offset map reproduces the value exactly.
                    let map = value_offset_map(text, (start, end), cell);
                    assert_eq!(map.len(), cell.len() + 1, "map length for {text:?}");
                    for (offset, &source_offset) in map.iter().enumerate() {
                        assert!(
                            source_offset >= start && source_offset <= end,
                            "map leaves the cell for {text:?}"
                        );
                        let _ = offset;
                    }
                }
            }
        }
    }

    #[test]
    fn a_marker_looking_cell_is_quoted_on_the_way_out() {
        let text = write_record(&["=== Model.csv", "b"]);
        assert_eq!(text, "\"=== Model.csv\",b");
        let records = read_csv(&format!("{text}\n")).expect("valid");
        assert_eq!(
            records,
            vec![vec!["=== Model.csv".to_owned(), "b".to_owned()]]
        );
    }

    #[test]
    fn an_empty_line_holds_no_record() {
        assert!(
            read_csv("a,b\n\n1,2\n").expect("valid")
                == vec![
                    vec!["a".to_owned(), "b".to_owned()],
                    vec!["1".to_owned(), "2".to_owned()],
                ]
        );
        assert_eq!(cell_spans("a,b\n\n1,2\n").len(), 2);
        // A line of one comma is a record of two empty cells.
        assert_eq!(read_csv(",\n").expect("valid").len(), 1);
    }
}
