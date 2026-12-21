//! The limits of reading: how much input a reading accepts before it refuses.

/// The limits a reading applies to its input, so that a file never costs memory or work out of
/// proportion to what the format holds.
///
/// Every limit has a generous default — no model of the reference corpus and no example of the
/// reference implementation comes near one — and [`with_*`](Self) methods raise them. A reading
/// that crosses a limit reports it as a diagnostic
/// (`too-many-rows`, `part-too-large`, `too-many-sheets`, `worksheet-too-large`) and fails; the
/// rule-nesting limit of the grammar is separate and always applies.
///
/// # Example
///
/// ```
/// use biodivine_lib_io_tabular_qual::{ReadOptions, TabularQualModel};
///
/// let options = ReadOptions::new().with_max_rows_per_sheet(10);
/// let error = TabularQualModel::read_parts_with(
///     [(
///         "Transitions.csv".to_string(),
///         "Target,Rule\nA,1\nB,1\nC,1\nD,1\nE,1\nF,1\nG,1\nH,1\nI,1\nJ,1\nK,1\n".to_string(),
///     )],
///     &options,
/// )
/// .unwrap_err();
/// assert!(error
///     .diagnostics()
///     .iter()
///     .any(|diagnostic| diagnostic.code() == "too-many-rows"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct ReadOptions {
    max_rows_per_sheet: usize,
    max_part_bytes: usize,
    max_sheets: usize,
    max_worksheet_cells: usize,
}

/// The default limit on the rows of one sheet.
pub const DEFAULT_MAX_ROWS_PER_SHEET: usize = 1_000_000;
/// The default limit on the bytes of one CSV part.
pub const DEFAULT_MAX_PART_BYTES: usize = 64 * 1024 * 1024;
/// The default limit on the number of sheets (CSV parts or worksheets).
pub const DEFAULT_MAX_SHEETS: usize = 256;
/// The default limit on the cells of one worksheet of a workbook.
pub const DEFAULT_MAX_WORKSHEET_CELLS: usize = 50_000_000;

impl Default for ReadOptions {
    fn default() -> Self {
        Self::new()
    }
}

impl ReadOptions {
    /// The default limits.
    pub fn new() -> Self {
        Self {
            max_rows_per_sheet: DEFAULT_MAX_ROWS_PER_SHEET,
            max_part_bytes: DEFAULT_MAX_PART_BYTES,
            max_sheets: DEFAULT_MAX_SHEETS,
            max_worksheet_cells: DEFAULT_MAX_WORKSHEET_CELLS,
        }
    }

    /// The largest number of rows one sheet may hold.
    pub fn with_max_rows_per_sheet(mut self, limit: usize) -> Self {
        self.max_rows_per_sheet = limit;
        self
    }

    /// The largest number of bytes one CSV part may hold.
    pub fn with_max_part_bytes(mut self, limit: usize) -> Self {
        self.max_part_bytes = limit;
        self
    }

    /// The largest number of sheets (CSV parts or worksheets) a reading accepts.
    pub fn with_max_sheets(mut self, limit: usize) -> Self {
        self.max_sheets = limit;
        self
    }

    /// The largest number of cells one worksheet of a workbook may hold.
    pub fn with_max_worksheet_cells(mut self, limit: usize) -> Self {
        self.max_worksheet_cells = limit;
        self
    }

    /// The largest number of rows one sheet may hold.
    pub fn max_rows_per_sheet(&self) -> usize {
        self.max_rows_per_sheet
    }

    /// The largest number of bytes one CSV part may hold.
    pub fn max_part_bytes(&self) -> usize {
        self.max_part_bytes
    }

    /// The largest number of sheets a reading accepts.
    pub fn max_sheets(&self) -> usize {
        self.max_sheets
    }

    /// The largest number of cells one worksheet may hold.
    pub fn max_worksheet_cells(&self) -> usize {
        self.max_worksheet_cells
    }
}
