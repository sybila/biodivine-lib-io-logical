use crate::error::ModelError;

/// The sheets that the format defines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum SheetKind {
    Model,
    Species,
    Transitions,
    Interactions,
}

impl SheetKind {
    pub(crate) const ALL: [SheetKind; 4] = [
        SheetKind::Model,
        SheetKind::Species,
        SheetKind::Transitions,
        SheetKind::Interactions,
    ];

    pub(crate) fn name(self) -> &'static str {
        match self {
            SheetKind::Model => "Model",
            SheetKind::Species => "Species",
            SheetKind::Transitions => "Transitions",
            SheetKind::Interactions => "Interactions",
        }
    }

    /// Recognizes `Species`, `Toy_Species`, `toy_species` and so on.
    pub(crate) fn find(sheet_name: &str) -> Option<Self> {
        let sheet_name = sheet_name.to_ascii_lowercase();
        SheetKind::ALL.into_iter().find(|kind| {
            let prefix = sheet_name.strip_suffix(&kind.name().to_ascii_lowercase());
            prefix.is_some_and(|prefix| prefix.is_empty() || prefix.ends_with('_'))
        })
    }
}

/// A sheet that is not a part of the format, such as the sheet `README` of the official template.
///
/// Such sheets have no meaning for the model, but they are kept and written again. Empty rows and
/// empty cells at the end of a row are not kept.
///
/// ```
/// use biodivine_lib_io_tabular_qual::OtherSheet;
///
/// let rows = vec![vec!["A note".to_owned(), String::new()], vec![]];
/// let sheet = OtherSheet::new("README", rows).expect("a valid name");
/// assert_eq!(sheet.rows(), [["A note"]]);
/// assert!(OtherSheet::new("Species", Vec::new()).is_err());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct OtherSheet {
    name: String,
    rows: Vec<Vec<String>>,
}

impl OtherSheet {
    /// Creates a sheet from the texts of its cells.
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::InvalidSheetName`] when the name cannot be a part of a file name, or
    /// when a sheet with this name has a meaning in the format.
    pub fn new(name: &str, rows: Vec<Vec<String>>) -> Result<Self, ModelError> {
        let is_valid = !name.is_empty()
            && name.trim() == name
            && !name.contains(['/', '\\'])
            && !name.contains(char::is_control)
            && SheetKind::find(name).is_none();
        if !is_valid {
            return Err(ModelError::InvalidSheetName {
                name: name.to_owned(),
            });
        }
        let mut rows = rows;
        for row in &mut rows {
            let last = row.iter().rposition(|cell| !cell.trim().is_empty());
            row.truncate(last.map_or(0, |last| last + 1));
        }
        rows.retain(|row| !row.is_empty());
        Ok(Self {
            name: name.to_owned(),
            rows,
        })
    }

    /// The name of the sheet.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The texts of the cells, row by row. The rows can have different lengths.
    pub fn rows(&self) -> &[Vec<String>] {
        &self.rows
    }
}
