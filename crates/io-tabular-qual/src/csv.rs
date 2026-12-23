use biodivine_lib_io_core::{Position, Span, TextInput};

/// The start of a line that begins a sheet in the text form of a model.
const MARKER: &str = "=== ";

/// Where a cell is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place {
    /// A part of a text. If the cell has quotes, they are included.
    Text(Span),
    /// The row and the column in a worksheet.
    #[cfg_attr(not(feature = "xlsx"), allow(dead_code))]
    Worksheet(Position),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Cell {
    pub(crate) text: String,
    pub(crate) place: Place,
}

/// A reader of CSV files that knows the place of every cell.
///
/// The rows can have different lengths. A quote is only special at the start of a cell.
pub(crate) struct CsvReader<'a> {
    text: &'a str,
    position: usize,
    /// The cells where the closing quote is missing.
    pub(crate) unclosed: Vec<Span>,
}

impl<'a> CsvReader<'a> {
    pub(crate) fn new(input: &'a TextInput) -> Self {
        Self {
            text: input.text(),
            position: 0,
            unclosed: Vec::new(),
        }
    }

    pub(crate) fn position(&self) -> usize {
        self.position
    }

    /// Reads a line such as `=== Species.csv` and returns the name of the file. Returns `None`
    /// when there is a different line, or no line at all.
    pub(crate) fn read_marker(&mut self) -> Option<&'a str> {
        let rest = &self.text[self.position..];
        let line = &rest[..rest.find(['\n', '\r']).unwrap_or(rest.len())];
        let file_name = line.strip_prefix(MARKER)?.trim();
        strip_extension(file_name)?;
        self.position += line.len();
        self.skip_line_end();
        Some(file_name)
    }

    /// Reads the next row. An empty line is a row with one empty cell.
    pub(crate) fn read_row(&mut self) -> Option<Vec<Cell>> {
        if self.position == self.text.len() {
            return None;
        }
        let mut row = vec![self.read_cell()];
        while self.text[self.position..].starts_with(',') {
            self.position += 1;
            row.push(self.read_cell());
        }
        self.skip_line_end();
        Some(row)
    }

    fn read_cell(&mut self) -> Cell {
        let start = self.position;
        let mut text = String::new();
        let mut end = start;
        if self.text[end..].starts_with('"') {
            end += 1;
            loop {
                let rest = &self.text[end..];
                let Some(length) = rest.find('"') else {
                    self.unclosed.push(Span::new(start, start + 1));
                    text.push_str(rest);
                    end = self.text.len();
                    break;
                };
                text.push_str(&rest[..length]);
                end += length + 1;
                // Two quotes are one quote in the text, and one quote is the end.
                if !self.text[end..].starts_with('"') {
                    break;
                }
                text.push('"');
                end += 1;
            }
        }
        let rest = &self.text[end..];
        let length = rest.find([',', '\n', '\r']).unwrap_or(rest.len());
        text.push_str(&rest[..length]);
        self.position = end + length;
        Cell {
            text,
            place: Place::Text(Span::new(start, self.position)),
        }
    }

    fn skip_line_end(&mut self) {
        let rest = &self.text[self.position..];
        self.position += match rest {
            _ if rest.starts_with("\r\n") => 2,
            _ if rest.starts_with(['\r', '\n']) => 1,
            _ => 0,
        };
    }
}

/// For every byte of the text of a cell, and for its end, the position in `input` where it was
/// read. The span is the place of the cell.
pub(crate) fn source_positions(input: &TextInput, span: Span) -> Vec<usize> {
    let source = span.text(input.text()).unwrap_or_default().as_bytes();
    let mut positions = Vec::with_capacity(source.len() + 1);
    let mut in_quotes = source.first() == Some(&b'"');
    let mut index = usize::from(in_quotes);
    // The closing quote is not a part of the text.
    let mut end = index;
    while index < source.len() {
        let start = index;
        if in_quotes && source[index] == b'"' {
            // Two quotes are one quote in the text.
            index += 1;
            in_quotes = source.get(index) == Some(&b'"');
            if !in_quotes {
                continue;
            }
        }
        index += 1;
        positions.push(span.start() + start);
        end = index;
    }
    positions.push(span.start() + end);
    positions
}

/// Writes rows as CSV.
pub(crate) fn write_rows(rows: &[Vec<String>]) -> String {
    let mut text = String::new();
    for row in rows {
        for (index, cell) in row.iter().enumerate() {
            if index > 0 {
                text.push(',');
            }
            // A byte-order mark at the start of a file is not a part of the text.
            let needs_quotes = cell.contains([',', '"', '\n', '\r'])
                || cell.starts_with(MARKER)
                || cell.starts_with('\u{feff}');
            if needs_quotes {
                text.push('"');
                text.push_str(&cell.replace('"', "\"\""));
                text.push('"');
            } else {
                text.push_str(cell);
            }
        }
        text.push('\n');
    }
    text
}

/// Writes the line that begins a sheet in the text form of a model.
pub(crate) fn write_marker(file_name: &str) -> String {
    format!("{MARKER}{file_name}\n")
}

/// Removes `.csv` from a file name. Returns `None` when there is no such extension, or no name.
pub(crate) fn strip_extension(file_name: &str) -> Option<&str> {
    let (name, extension) = file_name.rsplit_once('.')?;
    (!name.is_empty() && extension.eq_ignore_ascii_case("csv")).then_some(name)
}
