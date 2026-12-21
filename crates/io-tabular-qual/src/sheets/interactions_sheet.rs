//! The Interactions sheet: the optional sheet that annotates pairwise relations between species.

use std::str::FromStr;

use biodivine_lib_io_core::Span;

use crate::sheets::common::{SheetCtx, SourcePart, cell_span, read_sheet, repeated};
use crate::sheets::species_sheet::{Annotation, pair_annotations, unquote};
use crate::vocabulary::Sign;

/// One row of the Interactions sheet: one pairwise relation.
///
/// The sheet is optional and "purely for annotating pair-wise relations between nodes"
/// (specification §2.2.3); the model keeps it and writes it back.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Interaction {
    pub(crate) target: String,
    pub(crate) source: String,
    pub(crate) sign: Option<String>,
    pub(crate) relations: Vec<(u32, String)>,
    pub(crate) identifiers: Vec<(u32, String)>,
    pub(crate) notes: Vec<String>,
    pub(crate) comments: Option<String>,
    /// One cell per unknown column of the sheet, in the order of the columns.
    pub(crate) unknown: Vec<String>,
    /// The cells of the row beyond the header, kept as written.
    pub(crate) extra: Vec<String>,
}

impl Interaction {
    /// A relation from `source` to `target`; both should be species of the Species sheet.
    pub fn new(source: impl Into<String>, target: impl Into<String>) -> Self {
        Self {
            target: target.into(),
            source: source.into(),
            sign: None,
            relations: Vec::new(),
            identifiers: Vec::new(),
            notes: Vec::new(),
            comments: None,
            unknown: Vec::new(),
            extra: Vec::new(),
        }
    }

    /// The `Target` cell, as written.
    pub fn target(&self) -> &str {
        &self.target
    }

    /// The `Source` cell, as written.
    pub fn source(&self) -> &str {
        &self.source
    }

    /// The `Sign` cell, as written; the controlled vocabulary is [`Sign`].
    pub fn sign(&self) -> Option<&str> {
        self.sign.as_deref()
    }

    /// The `Relation` columns, as written.
    pub fn relations(&self) -> &[(u32, String)] {
        &self.relations
    }

    /// The `Identifier` columns, as written.
    pub fn identifiers(&self) -> &[(u32, String)] {
        &self.identifiers
    }

    /// The `Notes` columns, as written, in the order of the columns.
    pub fn notes(&self) -> &[String] {
        &self.notes
    }

    /// The `Comments` cell, as written.
    pub fn comments(&self) -> Option<&str> {
        self.comments.as_deref()
    }

    /// The cells of the unknown columns of the sheet, one per column, in the order of the
    /// columns; a cell the row does not hold is empty. Unknown content is part of the model and
    /// is written back unchanged.
    pub fn unknown_cells(&self) -> &[String] {
        &self.unknown
    }

    /// The annotation pairs of the interaction; an identifier without a relation takes the
    /// default qualifier `isDescribedBy` (specification §2.2.3).
    pub fn annotations(&self) -> Vec<Annotation<'_>> {
        pair_annotations(&self.relations, &self.identifiers, "isDescribedBy")
    }

    /// Sets the `Sign` cell; the value should be one of [`Sign::ALL`].
    pub fn set_sign(&mut self, sign: impl Into<String>) {
        self.sign = Some(sign.into());
    }

    /// Sets the `Target` cell.
    pub fn set_target(&mut self, target: impl Into<String>) {
        self.target = target.into();
    }

    /// Sets the `Source` cell.
    pub fn set_source(&mut self, source: impl Into<String>) {
        self.source = source.into();
    }

    /// Sets the `Comments` cell.
    pub fn set_comments(&mut self, comments: impl Into<String>) {
        self.comments = Some(comments.into());
    }

    /// Adds one annotation pair at the end: the qualifier `relation` for the compact identifier
    /// `identifier`. The pair takes the next free suffix of the `Relation`/`Identifier` columns;
    /// the sheet grows the columns when it needs them.
    pub fn add_annotation(&mut self, relation: impl Into<String>, identifier: impl Into<String>) {
        let suffix = crate::sheets::species_sheet::next_annotation_suffix(
            &self.relations,
            &self.identifiers,
        );
        self.relations.push((suffix, relation.into()));
        self.identifiers.push((suffix, identifier.into()));
    }

    /// Adds one note at the end; the sheet grows the `Notes` columns when it needs them.
    pub fn add_note(&mut self, note: impl Into<String>) {
        self.notes.push(note.into());
    }
}

/// One column of the Interactions sheet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Column {
    Target,
    Source,
    Sign,
    Relation(u32),
    Identifier(u32),
    Notes(u32),
    Comments,
    Unknown(String),
}

impl Column {
    fn classify(name: &str) -> Column {
        match name {
            "Target" => Column::Target,
            "Source" => Column::Source,
            "Sign" => Column::Sign,
            "Comments" => Column::Comments,
            _ => {
                if let Some(suffix) = repeated(name, "Relation") {
                    Column::Relation(suffix)
                } else if let Some(suffix) = repeated(name, "Identifier") {
                    Column::Identifier(suffix)
                } else if let Some(suffix) = repeated(name, "Notes") {
                    Column::Notes(suffix)
                } else {
                    Column::Unknown(name.to_owned())
                }
            }
        }
    }

    fn is_known(&self) -> bool {
        !matches!(self, Column::Unknown(_))
    }

    fn header(&self) -> String {
        match self {
            Column::Target => "Target".to_owned(),
            Column::Source => "Source".to_owned(),
            Column::Sign => "Sign".to_owned(),
            Column::Comments => "Comments".to_owned(),
            Column::Relation(n) => format!("Relation{n}"),
            Column::Identifier(n) => format!("Identifier{n}"),
            Column::Notes(n) => format!("Notes{n}"),
            Column::Unknown(name) => name.clone(),
        }
    }
}

/// The Interactions sheet: the annotated relations, in the order of the file.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct InteractionsSheet {
    pub(crate) columns: Vec<Column>,
    pub(crate) entries: Vec<Interaction>,
}

impl InteractionsSheet {
    /// An empty sheet with the canonical columns of the specification.
    pub fn new() -> Self {
        Self {
            columns: vec![
                Column::Target,
                Column::Source,
                Column::Sign,
                Column::Relation(1),
                Column::Identifier(1),
                Column::Notes(1),
                Column::Comments,
            ],
            entries: Vec::new(),
        }
    }

    /// The relations, in the order of the file.
    pub fn entries(&self) -> &[Interaction] {
        &self.entries
    }

    /// The number of relations.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the sheet holds no relation.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Adds a relation.
    pub fn add(&mut self, interaction: Interaction) {
        // Grow the repeated columns so that every relation, identifier and note of the entry has
        // a cell; the writer writes no cell beyond the last column of its kind.
        crate::sheets::common::ensure_repeated_columns(
            &mut self.columns,
            [
                interaction.relations.len(),
                interaction.identifiers.len(),
                interaction.notes.len(),
            ],
            |kind, suffix| match kind {
                0 => Column::Relation(suffix),
                1 => Column::Identifier(suffix),
                _ => Column::Notes(suffix),
            },
            |column| match column {
                Column::Relation(suffix) => Some((0, *suffix)),
                Column::Identifier(suffix) => Some((1, *suffix)),
                Column::Notes(suffix) => Some((2, *suffix)),
                _ => None,
            },
        );
        self.entries.push(interaction);
    }

    /// Removes and returns the relation at `index`.
    pub fn remove(&mut self, index: usize) -> Result<Interaction, crate::error::ModelError> {
        if index >= self.entries.len() {
            return Err(crate::error::ModelError::IndexOutOfRange { index });
        }
        Ok(self.entries.remove(index))
    }

    /// The CSV text of the sheet, header row included.
    pub(crate) fn write_sheet(&self) -> String {
        let mut records: Vec<Vec<String>> = vec![self.columns.iter().map(Column::header).collect()];
        for entry in &self.entries {
            records.push(self.cells_of(entry));
        }
        crate::csvutil::write_records(&records)
    }

    fn cells_of(&self, entry: &Interaction) -> Vec<String> {
        let mut cells = Vec::with_capacity(self.columns.len());
        let mut relation = 0;
        let mut identifier = 0;
        let mut note = 0;
        let mut unknown = 0;
        for column in &self.columns {
            let cell = match column {
                Column::Target => crate::sheets::transitions_sheet::write_reference(&entry.target),
                Column::Source => crate::sheets::transitions_sheet::write_reference(&entry.source),
                Column::Sign => entry.sign.clone().unwrap_or_default(),
                Column::Comments => entry.comments.clone().unwrap_or_default(),
                Column::Relation(_) => {
                    let value = entry
                        .relations
                        .get(relation)
                        .map(|(_, value)| value.clone())
                        .unwrap_or_default();
                    relation += 1;
                    value
                }
                Column::Identifier(_) => {
                    let value = entry
                        .identifiers
                        .get(identifier)
                        .map(|(_, value)| value.clone())
                        .unwrap_or_default();
                    identifier += 1;
                    value
                }
                Column::Notes(_) => {
                    let value = entry.notes.get(note).cloned().unwrap_or_default();
                    note += 1;
                    value
                }
                Column::Unknown(_) => {
                    let value = entry.unknown.get(unknown).cloned().unwrap_or_default();
                    unknown += 1;
                    value
                }
            };
            cells.push(cell);
        }
        cells.extend(entry.extra.iter().cloned());
        cells
    }
}

/// Parses the Interactions sheet.
pub(crate) fn parse_sheet(
    part: &SourcePart<'_>,
    resolve: &dyn Fn(&str) -> bool,
) -> (
    InteractionsSheet,
    Vec<biodivine_lib_io_core::Diagnostic>,
    Vec<biodivine_lib_io_core::Diagnostic>,
) {
    let mut ctx = SheetCtx::new(part);
    let sheet = parse_interactions(&mut ctx, resolve);
    (sheet, ctx.errors, ctx.warnings)
}

fn parse_interactions(
    ctx: &mut SheetCtx<'_, '_>,
    resolve: &dyn Fn(&str) -> bool,
) -> InteractionsSheet {
    let Some(text) = read_sheet(ctx) else {
        return InteractionsSheet::default();
    };
    let text_len = ctx.part.text.len();
    let span_of = |record: usize, column: usize| -> Span {
        cell_span(&text, record, column)
            .map(|(start, end)| Span::new(start, end))
            .unwrap_or_else(|| Span::new(0, text_len))
    };
    let Some((header, rows)) = text.records.split_first() else {
        return InteractionsSheet::default();
    };

    let mut columns: Vec<Column> = Vec::with_capacity(header.len());
    for (index, name) in header.iter().enumerate() {
        let name = name.trim();
        let column = Column::classify(name);
        if column.is_known() && columns.contains(&column) {
            ctx.error(
                "duplicate-column",
                span_of(0, index),
                format!("the column `{name}` appears twice in the Interactions sheet"),
            );
        } else if matches!(column, Column::Unknown(_)) {
            ctx.warn(
                "unknown-column",
                span_of(0, index),
                format!(
                    "the column `{name}` is not one of the Interactions sheet; it is kept as \
                     ignored content and written back",
                ),
            );
        }
        columns.push(column);
    }

    let mut sheet = InteractionsSheet {
        columns,
        entries: Vec::with_capacity(rows.len()),
    };
    for (row_index, row) in rows.iter().enumerate() {
        let record = row_index + 1;
        let mut entry = Interaction::default();
        for (column_index, column) in sheet.columns.iter().enumerate() {
            let cell = row.get(column_index).map(|cell| cell.trim()).unwrap_or("");
            match column {
                Column::Target | Column::Source => {
                    let is_target = matches!(column, Column::Target);
                    if !cell.is_empty() {
                        let (quoted, name) = unquote(cell);
                        if resolve(name) {
                            // The quotes of a name are notation; the model holds the name.
                            if is_target {
                                entry.target = name.to_owned();
                            } else {
                                entry.source = name.to_owned();
                            }
                        } else {
                            ctx.error(
                                "unknown-species",
                                span_of(record, column_index),
                                format!(
                                    "`{cell}` is not the {} of a species of the Species sheet",
                                    if quoted { "name" } else { "id nor the name" },
                                ),
                            );
                            if is_target {
                                entry.target = name.to_owned();
                            } else {
                                entry.source = name.to_owned();
                            }
                        }
                    } else {
                        ctx.error(
                            "missing-target",
                            span_of(record, column_index),
                            format!(
                                "the `{}` column is required (specification §2.2.3); this row \
                                 has none",
                                if is_target { "Target" } else { "Source" },
                            ),
                        );
                    }
                }
                Column::Sign => {
                    if !cell.is_empty() {
                        if Sign::from_str(cell).is_err() {
                            ctx.warn(
                                "unknown-vocabulary-value",
                                span_of(record, column_index),
                                format!(
                                    "`{cell}` is not one of the signs positive, negative, dual, \
                                     unknown; it is kept as written",
                                ),
                            );
                        }
                        entry.sign = Some(cell.to_owned());
                    }
                }
                Column::Relation(_) => {
                    if let Column::Relation(suffix) = column
                        && !cell.is_empty()
                    {
                        if !crate::vocabulary::is_relation(cell) {
                            ctx.warn(
                                "unknown-vocabulary-value",
                                span_of(record, column_index),
                                format!(
                                    "`{cell}` is not a qualifier of the specification; it is \
                                     kept as written",
                                ),
                            );
                        }
                        entry.relations.push((*suffix, cell.to_owned()));
                    }
                }
                Column::Identifier(_) => {
                    if let Column::Identifier(suffix) = column
                        && !cell.is_empty()
                    {
                        entry.identifiers.push((*suffix, cell.to_owned()));
                    }
                }
                Column::Notes(_) => {
                    if !cell.is_empty() {
                        entry.notes.push(cell.to_owned());
                    }
                }
                Column::Comments => {
                    if !cell.is_empty() {
                        entry.comments = Some(cell.to_owned());
                    }
                }
                Column::Unknown(_) => entry.unknown.push(cell.to_owned()),
            }
        }
        if row.len() > sheet.columns.len() {
            ctx.warn(
                "ragged-row",
                span_of(record, sheet.columns.len()),
                format!(
                    "the row holds {} cells beyond the {} columns of the header; they are kept \
                     as ignored content",
                    row.len() - sheet.columns.len(),
                    sheet.columns.len(),
                ),
            );
            entry
                .extra
                .extend(row[sheet.columns.len()..].iter().cloned());
        }
        sheet.entries.push(entry);
    }
    sheet
}
