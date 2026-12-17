//! A sheet the format does not define: kept exactly as it was read and written back unchanged.
//!
//! The specification allows additional sheets (§2.1: "Additional sheets and columns may be
//! included if needed"), and the template itself ships the README and Appendix sheets (§2.2.5),
//! which are informational only. This crate never drops one: its rows are kept as written, and
//! a sheet the model did not know is reported with the warning `unknown-sheet` when it is not
//! one of the two the specification names.

use crate::sheets::common::{SourcePart, SheetCtx, read_sheet};

/// A sheet of the model that is not one of the four the format defines.
///
/// ```
/// use biodivine_lib_io_tabular_qual::TabularQualModel;
///
/// let model = TabularQualModel::parse(
///     "=== Species.csv\nSpecies_ID\nA\n\n\
///      === Transitions.csv\nTarget,Rule\nA,TRUE\n\n\
///      === README.csv\nThis template holds four sheets.\n",
/// )
/// .expect("valid")
/// .into_value();
/// let readme = model.find_sheet("README").and_then(biodivine_lib_io_tabular_qual::Sheet::as_ignored).expect("the README sheet");
/// let rows = readme.rows();
/// assert_eq!(rows.len(), 1);
/// assert_eq!(rows[0], vec!["This template holds four sheets.".to_owned()]);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IgnoredSheet {
    pub(crate) name: String,
    pub(crate) rows: Vec<Vec<String>>,
}

impl IgnoredSheet {
    /// The name of the sheet, without the `.csv` of its file.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The rows, exactly as they were read: every cell as written, no header semantics.
    pub fn rows(&self) -> &[Vec<String>] {
        &self.rows
    }

    /// The CSV text of the sheet.
    pub(crate) fn write_sheet(&self) -> String {
        crate::csvutil::write_records(&self.rows)
    }
}

/// Parses an ignored sheet: every record is a row, kept as written. The diagnostics report a
/// sheet whose CSV text the reader refuses; its rows that read are kept.
pub(crate) fn parse_sheet(
    name: &str,
    part: &SourcePart<'_>,
) -> (
    IgnoredSheet,
    Vec<biodivine_lib_io_core::Diagnostic>,
) {
    let mut ctx = SheetCtx::new(part);
    let text = read_sheet(&mut ctx);
    let rows = text.map(|text| text.records).unwrap_or_default();
    (
        IgnoredSheet {
            name: name.to_owned(),
            rows,
        },
        ctx.errors,
    )
}