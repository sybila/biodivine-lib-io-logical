//! The Model sheet: the metadata of the model as a whole, as key–value rows.
//!
//! The specification (§2.2.1, Table 1) defines the fields; the reference implementation reads the
//! sheet as rows whose first cell is a field name and second cell is the value, with no header
//! row (`spreadsheet_reader.py::read_csv_to_model`). This crate does the same, so the first row
//! of the reference's own CSV examples — which a generic CSV reader would consume as a header —
//! is data here, as in the reference.

use biodivine_lib_io_core::Span;

use crate::sheets::common::{SheetCtx, SourcePart, cell_span, read_sheet, repeated};

/// One row of the Model sheet: a field name and its value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelField {
    pub(crate) key: String,
    pub(crate) value: String,
    /// The cells of the row beyond the value, kept as written.
    pub(crate) extra: Vec<String>,
}

impl ModelField {
    /// The field name, as written.
    pub fn key(&self) -> &str {
        &self.key
    }

    /// The value, as written.
    pub fn value(&self) -> &str {
        &self.value
    }
}

/// The known field names of the Model sheet (specification §2.2.1, Table 1).
fn is_known_key(key: &str) -> bool {
    matches!(
        key,
        "Model_source"
            | "Model_ID"
            | "Name"
            | "Publication"
            | "Origin_publication"
            | "Origin_model"
            | "Taxon"
            | "Biological_process"
            | "Created"
            | "Modified"
            | "Version"
            | "Comments"
    ) || repeated(key, "Creator").is_some()
        || repeated(key, "Contributor").is_some()
        || repeated(key, "Notes").is_some()
}

/// The Model sheet: the metadata of the model.
///
/// ```
/// use biodivine_lib_io_tabular_qual::TabularQualModel;
///
/// let model = TabularQualModel::parse(
///     "=== Model.csv\nModel_ID,ToyExample\nName,Example\n\n\
///      === Species.csv\nSpecies_ID\nA\n\n\
///      === Transitions.csv\nTarget,Rule\nA,TRUE\n",
/// )
/// .expect("valid")
/// .into_value();
/// let sheet = model.model_sheet().expect("the Model sheet");
/// assert_eq!(sheet.model_id(), Some("ToyExample"));
/// assert_eq!(sheet.name(), Some("Example"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ModelSheet {
    pub(crate) fields: Vec<ModelField>,
}

impl ModelSheet {
    /// An empty sheet.
    pub fn new() -> Self {
        Self::default()
    }

    /// The rows, in the order of the file.
    pub fn fields(&self) -> &[ModelField] {
        &self.fields
    }

    /// The value of a field: the last row that holds it, as the reference implementation does
    /// (it collects the sheet into a map). Repeated fields such as `Creator1`, `Creator2` are
    /// distinct keys.
    pub fn field(&self, key: &str) -> Option<&str> {
        self.fields
            .iter()
            .rev()
            .find(|field| field.key == key)
            .map(|field| field.value.as_str())
    }

    /// The `Model_ID` field.
    pub fn model_id(&self) -> Option<&str> {
        self.field("Model_ID")
    }

    /// The `Name` field.
    pub fn name(&self) -> Option<&str> {
        self.field("Name")
    }

    /// The `Model_source` field.
    pub fn source(&self) -> Option<&str> {
        self.field("Model_source")
    }

    /// The `Publication` field.
    pub fn publication(&self) -> Option<&str> {
        self.field("Publication")
    }

    /// The `Origin_publication` field.
    pub fn origin_publication(&self) -> Option<&str> {
        self.field("Origin_publication")
    }

    /// The `Origin_model` field.
    pub fn origin_model(&self) -> Option<&str> {
        self.field("Origin_model")
    }

    /// The `Taxon` field.
    pub fn taxon(&self) -> Option<&str> {
        self.field("Taxon")
    }

    /// The `Biological_process` field.
    pub fn biological_process(&self) -> Option<&str> {
        self.field("Biological_process")
    }

    /// The `Created` field.
    pub fn created(&self) -> Option<&str> {
        self.field("Created")
    }

    /// The `Modified` field.
    pub fn modified(&self) -> Option<&str> {
        self.field("Modified")
    }

    /// The `Version` field.
    pub fn version(&self) -> Option<&str> {
        self.field("Version")
    }

    /// The `Comments` field.
    pub fn comments(&self) -> Option<&str> {
        self.field("Comments")
    }

    /// The values of the `Creator` fields (`Creator`, `Creator1`, `Creator2`, …), in the order
    /// of the rows; each holds `[family name, given name, "organization", email]`.
    pub fn creators(&self) -> impl Iterator<Item = &str> {
        self.fields
            .iter()
            .filter(|field| repeated(&field.key, "Creator").is_some())
            .map(|field| field.value.as_str())
    }

    /// The values of the `Contributor` fields, in the order of the rows.
    pub fn contributors(&self) -> impl Iterator<Item = &str> {
        self.fields
            .iter()
            .filter(|field| repeated(&field.key, "Contributor").is_some())
            .map(|field| field.value.as_str())
    }

    /// The values of the `Notes` fields, in the order of the rows.
    pub fn notes(&self) -> impl Iterator<Item = &str> {
        self.fields
            .iter()
            .filter(|field| repeated(&field.key, "Notes").is_some())
            .map(|field| field.value.as_str())
    }

    /// Sets a field: the last row with this key wins when the sheet is read.
    pub fn set(&mut self, key: impl Into<String>, value: impl Into<String>) {
        let key = key.into();
        let value = value.into();
        if let Some(field) = self.fields.iter_mut().find(|field| field.key == key) {
            field.value = value;
        } else {
            self.fields.push(ModelField {
                key,
                value,
                extra: Vec::new(),
            });
        }
    }

    /// The CSV text of the sheet: one `key,value` row per field, no header (the sheet has none).
    pub(crate) fn write_sheet(&self) -> String {
        let records: Vec<Vec<String>> = self
            .fields
            .iter()
            .map(|field| {
                let mut cells = vec![field.key.clone(), field.value.clone()];
                cells.extend(field.extra.iter().cloned());
                cells
            })
            .collect();
        crate::csvutil::write_records(&records)
    }
}

/// Parses the Model sheet.
pub(crate) fn parse_sheet(
    part: &SourcePart<'_>,
) -> (
    ModelSheet,
    Vec<biodivine_lib_io_core::Diagnostic>,
    Vec<biodivine_lib_io_core::Diagnostic>,
) {
    let mut ctx = SheetCtx::new(part);
    let sheet = parse_model(&mut ctx);
    (sheet, ctx.errors, ctx.warnings)
}

fn parse_model(ctx: &mut SheetCtx<'_, '_>) -> ModelSheet {
    let Some(text) = read_sheet(ctx) else {
        return ModelSheet::default();
    };
    let text_len = ctx.part.text.len();
    let span_of = |record: usize| -> Span {
        cell_span(&text, record, 0)
            .map(|(start, end)| Span::new(start, end))
            .unwrap_or_else(|| Span::new(0, text_len))
    };
    let mut sheet = ModelSheet::default();
    for (record, row) in text.records.iter().enumerate() {
        if row.is_empty() {
            continue;
        }
        let key = row[0].trim().to_owned();
        let value = row.get(1).map(|cell| cell.trim()).unwrap_or("");
        if !key.is_empty() && !is_known_key(&key) {
            ctx.warn(
                "unknown-field",
                span_of(record),
                format!(
                    "the field `{key}` is not one of the fields of the Model sheet; it is kept \
                     as ignored content and written back",
                ),
            );
        }
        let mut field = ModelField {
            key,
            value: value.to_owned(),
            extra: Vec::new(),
        };
        if row.len() > 2 {
            field.extra.extend(row[2..].iter().cloned());
        }
        sheet.fields.push(field);
    }
    sheet
}
