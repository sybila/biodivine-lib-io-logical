use crate::csv::{Cell, Place};
use crate::error::{ReadError, WriteError};
use crate::model::TabularQualModel;
use crate::parser::{Parser, Sheet};
use biodivine_lib_io_core::{ParseError, Parsed, Position};
use calamine::{Data, DataRef, Reader, Xlsx, XlsxError};
use std::collections::BTreeMap;
use std::io::Cursor;
use std::path::Path;

/// The largest number of worksheets in a workbook.
const MAX_WORKSHEETS: usize = 256;

/// Limits for reading Excel workbooks.
///
/// A workbook is a compressed archive, so a small file can contain a very large amount of data. A
/// workbook above the limit is rejected.
///
/// ```
/// use biodivine_lib_io_tabular_qual::{TabularQualModel, WorkbookOptions};
///
/// let workbook = TabularQualModel::new().write_workbook_bytes().expect("valid");
/// let options = WorkbookOptions::default().with_max_unpacked_bytes(100);
/// let error = TabularQualModel::read_workbook_bytes(&workbook, &options).unwrap_err();
/// assert_eq!(error.first().code(), "workbook-too-large");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct WorkbookOptions {
    max_unpacked_bytes: usize,
}

impl Default for WorkbookOptions {
    /// The limit is 256 MiB.
    fn default() -> Self {
        Self {
            max_unpacked_bytes: 256 * 1024 * 1024,
        }
    }
}

impl WorkbookOptions {
    /// Sets the limit for the size of the unpacked archive, and also for the size of the cells of
    /// all worksheets.
    pub fn with_max_unpacked_bytes(mut self, bytes: usize) -> Self {
        self.max_unpacked_bytes = bytes;
        self
    }

    /// The limit in bytes.
    pub fn max_unpacked_bytes(&self) -> usize {
        self.max_unpacked_bytes
    }
}

impl TabularQualModel {
    /// Reads a model from the bytes of an Excel workbook (`.xlsx`).
    ///
    /// Every worksheet is one sheet, and it has the same name as the file in
    /// [`TabularQualModel::read_parts`], without `.csv`. The line and the column of a problem are
    /// the row and the column of the cell. A cell with a formula has the value that Excel stored
    /// in the file.
    ///
    /// # Errors
    ///
    /// Returns a [`ParseError`] with the problems of all worksheets.
    ///
    /// # Example
    ///
    /// ```
    /// use biodivine_lib_io_tabular_qual::{Species, TabularQualModel, WorkbookOptions};
    ///
    /// let mut model = TabularQualModel::new();
    /// model.add_species(Species::new("A")).expect("valid");
    /// let workbook = model.write_workbook_bytes().expect("valid");
    ///
    /// let options = WorkbookOptions::default();
    /// let again = TabularQualModel::read_workbook_bytes(&workbook, &options).expect("valid");
    /// assert_eq!(again.value(), &model);
    /// ```
    pub fn read_workbook_bytes(
        bytes: &[u8],
        options: &WorkbookOptions,
    ) -> Result<Parsed<Self>, ParseError> {
        read(bytes, options)
    }

    /// Reads a model from an Excel workbook (`.xlsx`). See
    /// [`TabularQualModel::read_workbook_bytes`].
    ///
    /// # Errors
    ///
    /// - [`ReadError::Io`] when the file cannot be read;
    /// - [`ReadError::Parse`] when the file does not contain a valid model.
    pub fn read_workbook_path(
        path: impl AsRef<Path>,
        options: &WorkbookOptions,
    ) -> Result<Parsed<Self>, ReadError> {
        Ok(read(&std::fs::read(path)?, options)?)
    }

    /// Writes the model as an Excel workbook (`.xlsx`). All cells contain texts, without any
    /// formatting.
    ///
    /// # Errors
    ///
    /// Returns [`WriteError::InvalidWorkbook`] when a workbook cannot contain the model.
    pub fn write_workbook_bytes(&self) -> Result<Vec<u8>, WriteError> {
        write(self)
    }

    /// Writes the model to an Excel workbook (`.xlsx`). See
    /// [`TabularQualModel::write_workbook_bytes`].
    ///
    /// # Errors
    ///
    /// - [`WriteError::InvalidWorkbook`] when a workbook cannot contain the model;
    /// - [`WriteError::Io`] when the file cannot be written.
    pub fn write_workbook_path(&self, path: impl AsRef<Path>) -> Result<(), WriteError> {
        Ok(std::fs::write(path, write(self)?)?)
    }
}

/// Counts the size of what was read.
struct Budget(usize);

impl Budget {
    /// Returns an error when the size is above the rest of the budget.
    fn take(&mut self, bytes: usize) -> Result<(), WorkbookProblem> {
        self.0 = self.0.checked_sub(bytes).ok_or(WorkbookProblem::TooLarge)?;
        Ok(())
    }
}

enum WorkbookProblem {
    TooLarge,
    Invalid(String),
}

impl From<XlsxError> for WorkbookProblem {
    fn from(error: XlsxError) -> Self {
        WorkbookProblem::Invalid(error.to_string())
    }
}

fn read(bytes: &[u8], options: &WorkbookOptions) -> Result<Parsed<TabularQualModel>, ParseError> {
    let mut parser = Parser::default();
    let start = Place::Worksheet(Position::new(1, 1));
    match read_worksheets(bytes, options) {
        Ok(worksheets) => {
            let to_sheet = |(name, rows)| Sheet {
                name,
                input: None,
                start,
                rows,
            };
            return parser.build(worksheets.into_iter().map(to_sheet).collect());
        }
        Err(WorkbookProblem::TooLarge) => {
            let message = format!(
                "the workbook has more than {MAX_WORKSHEETS} worksheets, or more than {} bytes of \
                 data",
                options.max_unpacked_bytes
            );
            parser.error("workbook-too-large", start, message);
        }
        Err(WorkbookProblem::Invalid(reason)) => {
            let message = format!("expected an Excel workbook (`.xlsx`): {reason}");
            parser.error("invalid-workbook", start, message);
        }
    }
    parser.build(Vec::new())
}

type Worksheet = (String, Vec<Vec<Cell>>);

fn read_worksheets(
    bytes: &[u8],
    options: &WorkbookOptions,
) -> Result<Vec<Worksheet>, WorkbookProblem> {
    // The library reads some files of the archive as a whole, so their size is checked before.
    // It does not read more of a file than the declared size.
    let unpacked = unpacked_size(bytes)
        .ok_or_else(|| WorkbookProblem::Invalid("the archive is damaged".to_owned()))?;
    if unpacked > u64::try_from(options.max_unpacked_bytes).unwrap_or(u64::MAX) {
        return Err(WorkbookProblem::TooLarge);
    }
    let mut workbook = Xlsx::new(Cursor::new(bytes))?;
    let names = workbook.sheet_names();
    if names.len() > MAX_WORKSHEETS {
        return Err(WorkbookProblem::TooLarge);
    }
    let mut budget = Budget(options.max_unpacked_bytes);
    let mut worksheets = Vec::new();
    for name in names {
        let rows = read_rows(&mut workbook, &name, &mut budget)?;
        worksheets.push((name, rows));
    }
    Ok(worksheets)
}

fn read_rows(
    workbook: &mut Xlsx<Cursor<&[u8]>>,
    name: &str,
    budget: &mut Budget,
) -> Result<Vec<Vec<Cell>>, WorkbookProblem> {
    let mut cells = workbook.worksheet_cells_reader(name)?;
    // The rows can have any order in the file, and most of them can be empty.
    let mut rows: BTreeMap<usize, Vec<Cell>> = BTreeMap::new();
    while let Some(cell) = cells.next_cell()? {
        let text = cell_text(cell.get_value());
        if text.is_empty() {
            continue;
        }
        let to_index = |index: u32| usize::try_from(index).map_err(|_| WorkbookProblem::TooLarge);
        let (row_index, column) = cell.get_position();
        let (row_index, column) = (to_index(row_index)?, to_index(column)?);
        budget.take(text.len())?;
        let row = rows.entry(row_index).or_default();
        // A row also has all empty cells before its last cell.
        let added = (column + 1).saturating_sub(row.len());
        budget.take(added.saturating_mul(size_of::<Cell>()))?;
        for index in row.len()..=column {
            row.push(Cell {
                text: String::new(),
                place: Place::Worksheet(Position::new(row_index + 1, index + 1)),
            });
        }
        row[column].text = text;
    }
    Ok(rows.into_values().collect())
}

/// The text of a cell, as it would be in a CSV file.
fn cell_text(value: &DataRef<'_>) -> String {
    match Data::from(value.clone()) {
        Data::Bool(true) => "TRUE".to_owned(),
        Data::Bool(false) => "FALSE".to_owned(),
        // Excel has a negative zero, which would not be a level.
        Data::Float(0.0) => "0".to_owned(),
        value => value.to_string(),
    }
}

/// The sum of the sizes of all files in a ZIP archive after unpacking, as the archive declares
/// them. Returns `None` when the archive is damaged.
fn unpacked_size(bytes: &[u8]) -> Option<u64> {
    const END: &[u8] = b"PK\x05\x06";
    const ENTRY: &[u8] = b"PK\x01\x02";
    let number = |start: usize, length: usize| -> Option<usize> {
        let digits = bytes.get(start..start.checked_add(length)?)?;
        digits.iter().rev().try_fold(0usize, |value, digit| {
            value.checked_mul(256)?.checked_add(usize::from(*digit))
        })
    };
    // The comment at the end of the archive can contain the same bytes as the mark of the end record.
    let mut ends = (0..bytes.len())
        .rev()
        .filter(|&at| bytes[at..].starts_with(END));
    let last = ends.next()?;
    let has_whole_comment =
        |at: &usize| number(at + 20, 2).is_some_and(|length| at + 22 + length == bytes.len());
    let end = std::iter::once(last)
        .chain(ends)
        .find(has_whole_comment)
        .unwrap_or(last);
    let count = number(end + 10, 2)?;
    let mut entry = number(end + 16, 4)?;
    let mut sum = 0u64;
    for _ in 0..count {
        if !bytes.get(entry..)?.starts_with(ENTRY) {
            return None;
        }
        // An archive with files above 4 GiB has the largest possible number here.
        sum += u64::try_from(number(entry + 24, 4)?).ok()?;
        let variable = number(entry + 28, 2)? + number(entry + 30, 2)? + number(entry + 32, 2)?;
        entry += 46 + variable;
    }
    Some(sum)
}

fn write(model: &TabularQualModel) -> Result<Vec<u8>, WriteError> {
    let tables = model.tables();
    if tables.len() > MAX_WORKSHEETS {
        let reason = format!("there are more than {MAX_WORKSHEETS} worksheets");
        return Err(WriteError::InvalidWorkbook { reason });
    }
    let write_tables = || {
        let mut workbook = rust_xlsxwriter::Workbook::new();
        for (name, rows) in tables {
            let worksheet = workbook.add_worksheet();
            worksheet.set_name(name)?;
            for (row, cells) in (0u32..).zip(&rows) {
                for (column, text) in cells.iter().enumerate() {
                    // The last column of Excel is far below this number.
                    let column = u16::try_from(column).unwrap_or(u16::MAX);
                    if !text.is_empty() {
                        worksheet.write_string(row, column, text)?;
                    }
                }
            }
        }
        workbook.save_to_buffer()
    };
    write_tables().map_err(
        |error: rust_xlsxwriter::XlsxError| WriteError::InvalidWorkbook {
            reason: error.to_string(),
        },
    )
}
