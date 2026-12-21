//! The XLSX workbook form of the format (the `xlsx` feature): reading with `calamine`, writing
//! with `rust_xlsxwriter`.
//!
//! A workbook holds one worksheet per sheet, in workbook order. The worksheet is converted to the
//! CSV text of its sheet — every cell to its canonical text (below), the text quoted as the CSV
//! format requires — and the result goes through the same machinery as a CSV file, so a workbook
//! and its CSV version give equal models and the diagnostics of a bad rule or a bad level are
//! exactly the ones the CSV form produces.
//!
//! # The canonical text of a cell
//!
//! A spreadsheet cell is not text; the workbook form fixes how each kind of cell becomes the text
//! of its sheet, and the writer produces the same texts, so the two directions agree:
//!
//! - a string cell is its string, unchanged (interior and trailing spaces included — the sheet
//!   parser trims cells, as it does for CSV);
//! - a number that is whole is its integer digits (`1`, not `1.0`); any other number is the
//!   shortest decimal that reads back as the same value;
//! - a boolean cell is `True` or `False`, the spelling of the controlled vocabulary of the
//!   specification;
//! - a date, time or duration cell is its ISO-8601 text when the workbook stores one, and the
//!   raw serial number of the value otherwise (this format holds no dates; the fallback keeps
//!   such a cell readable rather than dropping it);
//! - an error cell (`#DIV/0!` and the others) is its error text;
//! - an empty cell is empty text.
//!
//! Two normalisations are inherent to the workbook form and are the only ones it makes: a row
//! ends at its last non-empty cell (trailing empty cells are not stored by spreadsheet
//! applications and cannot be told apart from absent cells), and an empty row holds no record,
//! as an empty line does in the CSV form. Everything else — the order of the sheets, the order of
//! the rows, unknown sheets, columns and rows, quoting, multi-line cells — survives the round
//! trip.

use std::io::Write;

use biodivine_lib_io_core::{Diagnostic, ParseError, Parsed, Severity};
use calamine::{Data, Reader, Xlsx};

use crate::csvutil::{read_csv, write_record};
use crate::model::{Part, TabularQualModel, build};

/// Reads a model from the XLSX bytes of a workbook, within the limits of `options`.
pub(crate) fn read_workbook(
    bytes: &[u8],
    options: &crate::options::ReadOptions,
) -> Result<Parsed<TabularQualModel>, ParseError> {
    let mut workbook = match Xlsx::new(std::io::Cursor::new(bytes)) {
        Ok(workbook) => workbook,
        Err(error) => {
            return Err(ParseError::single(Diagnostic::new(
                "invalid-workbook",
                Severity::Error,
                biodivine_lib_io_core::Span::new(0, 0),
                biodivine_lib_io_core::Position::new(1, 1),
                format!("the input is not an XLSX workbook: {error}"),
            )));
        }
    };
    let mut parts = Vec::new();
    let mut diagnostics = Vec::new();
    let sheet_names = workbook.sheet_names();
    if sheet_names.len() > options.max_sheets() {
        diagnostics.push(Diagnostic::new(
            "too-many-sheets",
            Severity::Error,
            biodivine_lib_io_core::Span::new(0, 0),
            biodivine_lib_io_core::Position::new(1, 1),
            format!(
                "the workbook holds {} worksheets; the limit is {} (raise it with \
                 `ReadOptions::with_max_sheets`)",
                sheet_names.len(),
                options.max_sheets()
            ),
        ));
    }
    for name in sheet_names {
        match workbook.worksheet_range(&name) {
            Ok(range) => {
                if range.height() * range.width() > options.max_worksheet_cells() {
                    diagnostics.push(Diagnostic::new(
                        "worksheet-too-large",
                        Severity::Error,
                        biodivine_lib_io_core::Span::new(0, 0),
                        biodivine_lib_io_core::Position::new(1, 1),
                        format!(
                            "the worksheet `{name}` holds {} cells; the limit is {} (raise it \
                             with `ReadOptions::with_max_worksheet_cells`)",
                            range.height() * range.width(),
                            options.max_worksheet_cells()
                        ),
                    ));
                    continue;
                }
                let text = sheet_to_csv(&range);
                parts.push(Part {
                    file_name: name,
                    text: biodivine_lib_io_core::TextInput::new(&text),
                    base: 0,
                });
            }
            Err(error) => diagnostics.push(Diagnostic::new(
                "invalid-worksheet",
                Severity::Error,
                biodivine_lib_io_core::Span::new(0, 0),
                biodivine_lib_io_core::Position::new(1, 1),
                format!("the worksheet `{name}` cannot be read: {error}"),
            )),
        }
    }
    if !diagnostics.is_empty() {
        return Err(ParseError::new(diagnostics).expect("diagnostics are not empty"));
    }
    // The positions point into the CSV text of each worksheet on its own, like `read_parts`.
    build(parts, None, options)
}

/// The CSV text of one worksheet: one record per row, the cells of the canonical encoding,
/// quoted as the CSV format requires.
fn sheet_to_csv(range: &calamine::Range<Data>) -> String {
    let width = range.width();
    let mut out = String::new();
    for row in range.rows() {
        let mut cells: Vec<String> = Vec::with_capacity(width);
        for column in 0..width {
            let text = row.get(column).map(cell_text).unwrap_or_default();
            cells.push(text);
        }
        // A row ends at its last non-empty cell; a row without one holds no record.
        let Some(end) = cells.iter().rposition(|cell| !cell.is_empty()) else {
            continue;
        };
        let record: Vec<&str> = cells[..=end].iter().map(String::as_str).collect();
        out.push_str(&write_record(&record));
        out.push('\n');
    }
    out
}

/// The canonical text of one cell (the module documentation lists the encoding).
fn cell_text(value: &Data) -> String {
    match value {
        Data::Empty => String::new(),
        Data::String(text) => text.clone(),
        Data::Int(number) => number.to_string(),
        Data::Float(number) => {
            if *number == 0.0 {
                // `-0.0` prints as `-0`, which is not a level; zero is zero here. Any other
                // number is its shortest decimal form: whole numbers come out as integer digits
                // (`1`, not `1.0`), and Rust's decimal form never uses an exponent, so this is
                // exact for every magnitude a spreadsheet stores.
                "0".to_owned()
            } else {
                number.to_string()
            }
        }
        Data::Bool(flag) => {
            if *flag {
                "True".to_owned()
            } else {
                "False".to_owned()
            }
        }
        // The ISO variants keep their text; the raw variants keep the value as the workbook
        // stores it (the serial number of the date), which is readable rather than lost.
        Data::DateTime(_) | Data::DateTimeIso(_) | Data::DurationIso(_) => value.to_string(),
        Data::Error(error) => error.to_string(),
    }
}

/// Writes the model as an XLSX workbook.
pub(crate) fn write_workbook(
    model: &TabularQualModel,
    writer: impl Write + Send,
) -> Result<(), crate::error::WriteError> {
    let mut workbook = rust_xlsxwriter::Workbook::new();
    for sheet in model.sheets() {
        let name = sheet.name();
        if !valid_sheet_name(name) {
            return Err(crate::error::WriteError::InvalidSheetName {
                name: name.to_owned(),
            });
        }
        let worksheet = workbook.add_worksheet();
        worksheet
            .set_name(name)
            .map_err(|error| crate::error::WriteError::Workbook {
                message: error.to_string(),
            })?;
        let text = sheet.write_sheet();
        let records = read_csv(&text).map_err(|error| {
            // The model wrote this text itself; a refusal here is a bug of the writer above.
            crate::error::WriteError::Workbook {
                message: format!("the CSV text of the sheet `{name}` is not valid CSV: {error}"),
            }
        })?;
        for (row_index, record) in records.iter().enumerate() {
            let row =
                u32::try_from(row_index).map_err(|_| crate::error::WriteError::SheetTooWide {
                    name: name.to_owned(),
                })?;
            for (column_index, cell) in record.iter().enumerate() {
                let column = u16::try_from(column_index).map_err(|_| {
                    crate::error::WriteError::SheetTooWide {
                        name: name.to_owned(),
                    }
                })?;
                worksheet.write_string(row, column, cell).map_err(|error| {
                    crate::error::WriteError::Workbook {
                        message: error.to_string(),
                    }
                })?;
            }
        }
    }
    workbook
        .save_to_writer(writer)
        .map_err(|error| crate::error::WriteError::Workbook {
            message: error.to_string(),
        })?;
    Ok(())
}

/// Whether `name` is a sheet name an XLSX workbook can hold: at most 31 characters, none of
/// `: \ / ? * [ ]` and no NUL, and no leading or trailing apostrophe.
fn valid_sheet_name(name: &str) -> bool {
    !name.is_empty()
        && name.chars().count() <= 31
        && !name.contains([':', '\\', '/', '?', '*', '[', ']', '\0'])
        && !name.starts_with('\'')
        && !name.ends_with('\'')
}
#[cfg(test)]
mod tests {
    use super::*;

    /// The canonical text of a cell (the module documentation lists the encoding).
    #[test]
    fn the_canonical_text_of_every_kind_of_cell() {
        assert_eq!(cell_text(&Data::Empty), "");
        assert_eq!(cell_text(&Data::String(" a ".into())), " a ");
        assert_eq!(cell_text(&Data::Int(-3)), "-3");
        // A whole number is its integer digits; the level columns hold integers.
        assert_eq!(cell_text(&Data::Float(1.0)), "1");
        assert_eq!(cell_text(&Data::Float(-0.0)), "0");
        assert_eq!(cell_text(&Data::Float(0.5)), "0.5");
        assert_eq!(cell_text(&Data::Float(1e20)), "100000000000000000000");
        // A boolean is the spelling of the controlled vocabulary of the specification.
        assert_eq!(cell_text(&Data::Bool(true)), "True");
        assert_eq!(cell_text(&Data::Bool(false)), "False");
        // An error cell keeps its error text.
        assert_eq!(
            cell_text(&Data::Error(calamine::CellErrorType::Div0)),
            "#DIV/0!"
        );
    }

    /// A sheet name the workbook format cannot hold is refused; one it can hold is accepted.
    #[test]
    fn which_sheet_names_a_workbook_can_hold() {
        assert!(valid_sheet_name("Species"));
        assert!(valid_sheet_name("A sheet with spaces"));
        assert!(!valid_sheet_name(""));
        assert!(!valid_sheet_name(&"A".repeat(32)));
        assert!(!valid_sheet_name("a/b"));
        assert!(!valid_sheet_name("'quoted'"));
        assert!(!valid_sheet_name("quote'"));
    }
}
