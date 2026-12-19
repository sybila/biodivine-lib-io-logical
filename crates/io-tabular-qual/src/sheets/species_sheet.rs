//! The Species sheet: one row per species, with its attributes and annotations.

use std::str::FromStr;

use biodivine_lib_io_core::Span;

use crate::error::ModelError;
use crate::level::Level;
use crate::sheets::common::{SheetCtx, SourcePart, cell_span, is_sid, read_sheet, repeated};
use crate::vocabulary::{SpeciesType, is_constant_value};

/// One row of the Species sheet: one species.
///
/// A species is defined by its id, its name, or both (specification §2.2.2: "Either Species_ID
/// or Name is required"). The fields hold the cells as written; the typed views of the
/// vocabulary columns ([`SpeciesType`] and the constant flag) are parsed from them.
///
/// ```
/// use biodivine_lib_io_tabular_qual::{Level, Species};
///
/// let mut species = Species::new();
/// species.set_id("NFKB1");
/// species.set_name("NFκB protein p50 subunit");
/// species.set_max_level(Some(Level::new(1)));
/// assert_eq!(species.id(), Some("NFKB1"));
/// assert_eq!(species.max_level(), Some(Level::new(1)));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Species {
    pub(crate) id: Option<String>,
    pub(crate) name: Option<String>,
    pub(crate) compartment: Option<String>,
    pub(crate) species_type: Option<String>,
    pub(crate) constant: Option<String>,
    pub(crate) initial_level: Option<Level>,
    pub(crate) max_level: Option<Level>,
    pub(crate) relations: Vec<(u32, String)>,
    pub(crate) identifiers: Vec<(u32, String)>,
    pub(crate) notes: Vec<String>,
    pub(crate) comments: Option<String>,
    /// One cell per unknown column of the sheet, in the order of the columns.
    pub(crate) unknown: Vec<String>,
    /// The cells of the row beyond the header, kept as written.
    pub(crate) extra: Vec<String>,
}

impl Species {
    /// An empty species; it needs an id or a name before it defines anything.
    pub fn new() -> Self {
        Self::default()
    }

    /// The `Species_ID` cell, as written.
    pub fn id(&self) -> Option<&str> {
        self.id.as_deref()
    }

    /// The `Name` cell, as written.
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// The `Compartment` cell, as written.
    pub fn compartment(&self) -> Option<&str> {
        self.compartment.as_deref()
    }

    /// The `Type` cell, as written.
    ///
    /// The controlled vocabulary is [`SpeciesType`]; a value outside it is kept as written and
    /// reported at parse time, so this returns `None` only when the cell is empty.
    pub fn species_type(&self) -> Option<&str> {
        self.species_type.as_deref()
    }

    /// The `Constant` cell, as written (`True` or `False`, in any capitalisation).
    pub fn constant(&self) -> Option<&str> {
        self.constant.as_deref()
    }

    /// The `InitialLevel` cell.
    pub fn initial_level(&self) -> Option<Level> {
        self.initial_level
    }

    /// The `MaxLevel` cell.
    pub fn max_level(&self) -> Option<Level> {
        self.max_level
    }

    /// The `Relation` columns, as written: the numeric suffix of each column and its value.
    pub fn relations(&self) -> &[(u32, String)] {
        &self.relations
    }

    /// The `Identifier` columns, as written: the numeric suffix of each column and its value.
    /// A cell may hold several comma-separated compact identifiers.
    pub fn identifiers(&self) -> &[(u32, String)] {
        &self.identifiers
    }

    /// The `Notes` columns, as written, in the order of the columns.
    pub fn notes(&self) -> &[String] {
        &self.notes
    }

    /// The `Comments` cell, as written. Comments are not exported to SBML (specification §2.2.2)
    /// but they are part of the model and are written back.
    pub fn comments(&self) -> Option<&str> {
        self.comments.as_deref()
    }

    /// The cells of the unknown columns of the sheet, one per column, in the order of the
    /// columns; a cell the row does not hold is empty. Unknown content is part of the model and
    /// is written back unchanged.
    pub fn unknown_cells(&self) -> &[String] {
        &self.unknown
    }

    /// The annotation pairs of the species.
    ///
    /// `RelationN` and `IdentifierN` pair by their suffix (specification §2.2.2: the qualifier
    /// "for identifier[1, 2, …], respectively"); an identifier without a relation takes the
    /// default qualifier `is`. An identifier cell may hold several comma-separated compact
    /// identifiers, which become one annotation each. A relation without an identifier has no
    /// pair and stays reachable through [`Species::relations`].
    pub fn annotations(&self) -> Vec<Annotation<'_>> {
        pair_annotations(&self.relations, &self.identifiers, "is")
    }

    /// Sets the `Species_ID` cell.
    pub fn set_id(&mut self, id: impl Into<String>) {
        self.id = Some(id.into());
    }

    /// Sets the `Name` cell.
    pub fn set_name(&mut self, name: impl Into<String>) {
        self.name = Some(name.into());
    }

    /// Sets the `Compartment` cell.
    pub fn set_compartment(&mut self, compartment: impl Into<String>) {
        self.compartment = Some(compartment.into());
    }

    /// Sets the `Type` cell; the value should be one of [`SpeciesType::ALL`].
    pub fn set_species_type(&mut self, species_type: impl Into<String>) {
        self.species_type = Some(species_type.into());
    }

    /// Sets the `Constant` cell; the value should be `True` or `False`.
    pub fn set_constant(&mut self, constant: impl Into<String>) {
        self.constant = Some(constant.into());
    }

    /// Sets the `InitialLevel` cell.
    pub fn set_initial_level(&mut self, level: Option<Level>) {
        self.initial_level = level;
    }

    /// Sets the `MaxLevel` cell.
    pub fn set_max_level(&mut self, level: Option<Level>) {
        self.max_level = level;
    }

    /// Sets the `Comments` cell.
    pub fn set_comments(&mut self, comments: impl Into<String>) {
        self.comments = Some(comments.into());
    }

    /// Adds one annotation pair at the end: the qualifier `relation` for the compact identifier
    /// `identifier`. The pair takes the next free suffix of the `Relation`/`Identifier` columns;
    /// the sheet grows the columns when it needs them (see [`SpeciesSheet::add`]).
    pub fn add_annotation(&mut self, relation: impl Into<String>, identifier: impl Into<String>) {
        let suffix = next_annotation_suffix(&self.relations, &self.identifiers);
        self.relations.push((suffix, relation.into()));
        self.identifiers.push((suffix, identifier.into()));
    }

    /// Adds one note at the end; the sheet grows the `Notes` columns when it needs them.
    pub fn add_note(&mut self, note: impl Into<String>) {
        self.notes.push(note.into());
    }
}

/// The suffix the next annotation pair of an entry takes: one past the highest suffix the two
/// lists already hold, or `1` when both are empty.
pub(crate) fn next_annotation_suffix(
    relations: &[(u32, String)],
    identifiers: &[(u32, String)],
) -> u32 {
    relations
        .iter()
        .map(|(suffix, _)| *suffix)
        .chain(identifiers.iter().map(|(suffix, _)| *suffix))
        .max()
        .map_or(1, |suffix| suffix + 1)
}

/// One annotation pair of a species, transition or interaction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Annotation<'a> {
    relation: &'a str,
    identifier: &'a str,
}

impl Annotation<'_> {
    /// The qualifier (`bqbiol` or `bqmodel`), as written or the default of the sheet.
    pub fn relation(&self) -> &str {
        self.relation
    }

    /// The compact identifier, as written.
    pub fn identifier(&self) -> &str {
        self.identifier
    }
}

/// Pairs the `Relation` columns with the `Identifier` columns by suffix.
pub(crate) fn pair_annotations<'a>(
    relations: &'a [(u32, String)],
    identifiers: &'a [(u32, String)],
    default_relation: &'a str,
) -> Vec<Annotation<'a>> {
    let mut out = Vec::new();
    for (suffix, identifier_cell) in identifiers {
        let relation = relations
            .iter()
            .find(|(other, _)| other == suffix)
            .map(|(_, value)| value.as_str())
            .unwrap_or(default_relation);
        for identifier in identifier_cell.split(',') {
            let identifier = identifier.trim();
            if !identifier.is_empty() {
                out.push(Annotation {
                    relation,
                    identifier,
                });
            }
        }
    }
    out
}

/// One column of the Species sheet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Column {
    Id,
    Name,
    Compartment,
    Type,
    Constant,
    InitialLevel,
    MaxLevel,
    Relation(u32),
    Identifier(u32),
    Notes(u32),
    Comments,
    Unknown(String),
}

impl Column {
    fn classify(name: &str) -> Column {
        match name {
            "Species_ID" => Column::Id,
            "Name" => Column::Name,
            "Compartment" => Column::Compartment,
            "Type" => Column::Type,
            "Constant" => Column::Constant,
            "InitialLevel" => Column::InitialLevel,
            "MaxLevel" => Column::MaxLevel,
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

    /// The header text of the column, as the specification spells it.
    fn header(&self) -> String {
        match self {
            Column::Id => "Species_ID".to_owned(),
            Column::Name => "Name".to_owned(),
            Column::Compartment => "Compartment".to_owned(),
            Column::Type => "Type".to_owned(),
            Column::Constant => "Constant".to_owned(),
            Column::InitialLevel => "InitialLevel".to_owned(),
            Column::MaxLevel => "MaxLevel".to_owned(),
            Column::Comments => "Comments".to_owned(),
            Column::Relation(n) => format!("Relation{n}"),
            Column::Identifier(n) => format!("Identifier{n}"),
            Column::Notes(n) => format!("Notes{n}"),
            Column::Unknown(name) => name.clone(),
        }
    }
}

/// The Species sheet: the species of the model, in the order of the file.
///
/// ```
/// use biodivine_lib_io_tabular_qual::{Level, TabularQualModel};
///
/// let model = TabularQualModel::parse(
///     "=== Species.csv\nSpecies_ID,Name,MaxLevel\nA,Re_LA,2\n\n=== Transitions.csv\nTarget,Rule\nA,TRUE\n",
/// )
/// .expect("valid")
/// .into_value();
/// let sheet = model.species_sheet().expect("the Species sheet");
/// assert_eq!(sheet.len(), 1);
/// assert_eq!(sheet.entries()[0].name(), Some("Re_LA"));
/// assert_eq!(sheet.entries()[0].max_level(), Some(Level::new(2)));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SpeciesSheet {
    pub(crate) columns: Vec<Column>,
    pub(crate) entries: Vec<Species>,
}

impl SpeciesSheet {
    /// An empty sheet with the canonical columns of the specification.
    pub fn new() -> Self {
        Self {
            columns: vec![
                Column::Id,
                Column::Name,
                Column::Relation(1),
                Column::Identifier(1),
                Column::Compartment,
                Column::Type,
                Column::Constant,
                Column::InitialLevel,
                Column::MaxLevel,
                Column::Notes(1),
                Column::Comments,
            ],
            entries: Vec::new(),
        }
    }

    /// The species, in the order of the file.
    pub fn entries(&self) -> &[Species] {
        &self.entries
    }

    /// The species at position `index`, mutably.
    ///
    /// This is the way to edit one species of an existing model: the species keeps its place in
    /// the sheet, and the `set_*` methods of [`Species`] change it in place.
    pub fn entry_mut(&mut self, index: usize) -> Option<&mut Species> {
        self.entries.get_mut(index)
    }

    /// The number of species.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the sheet holds no species.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The species with this `Species_ID`.
    pub fn find(&self, id: &str) -> Option<&Species> {
        self.entries
            .iter()
            .find(|entry| entry.id.as_deref() == Some(id))
    }

    /// The first species with this `Name`; names need not be unique (specification §3).
    pub fn find_by_name(&self, name: &str) -> Option<&Species> {
        self.entries
            .iter()
            .find(|entry| entry.name.as_deref() == Some(name))
    }

    /// The species a reference in a rule, a target or an interaction names: by id first, then by
    /// name (the resolution of the reference implementation).
    pub fn resolve(&self, reference: &str) -> Option<&Species> {
        let (quoted, name) = unquote(reference);
        if quoted {
            self.find_by_name(name)
        } else {
            self.find(name).or_else(|| self.find_by_name(name))
        }
    }

    /// Adds a species; it fails when its id is already taken.
    pub fn add(&mut self, mut species: Species) -> Result<(), ModelError> {
        if let Some(id) = &species.id
            && self.find(id).is_some()
        {
            return Err(ModelError::DuplicateSpeciesId { id: id.clone() });
        }
        if species.id.is_none() && species.name.is_none() {
            return Err(ModelError::MissingSpeciesIdentifier);
        }
        // Align the unknown cells with the unknown columns of this sheet.
        let unknown_count = self
            .columns
            .iter()
            .filter(|column| matches!(column, Column::Unknown(_)))
            .count();
        let mut aligned = std::mem::take(&mut species.unknown);
        aligned.resize(unknown_count, String::new());
        species.unknown = aligned;
        // Grow the repeated columns so that every relation, identifier and note of the entry has
        // a cell; the writer writes no cell beyond the last column of its kind.
        crate::sheets::common::ensure_repeated_columns(
            &mut self.columns,
            [
                species.relations.len(),
                species.identifiers.len(),
                species.notes.len(),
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
        self.entries.push(species);
        Ok(())
    }

    /// Removes and returns the species at `index`.
    pub fn remove(&mut self, index: usize) -> Result<Species, ModelError> {
        if index >= self.entries.len() {
            return Err(ModelError::IndexOutOfRange { index });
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

    /// The cells of one entry, aligned with the columns of the sheet.
    fn cells_of(&self, entry: &Species) -> Vec<String> {
        let mut cells = Vec::with_capacity(self.columns.len());
        let mut relation = 0;
        let mut identifier = 0;
        let mut note = 0;
        let mut unknown = 0;
        for column in &self.columns {
            let cell = match column {
                Column::Id => entry.id.clone().unwrap_or_default(),
                Column::Name => entry.name.clone().unwrap_or_default(),
                Column::Compartment => entry.compartment.clone().unwrap_or_default(),
                Column::Type => entry.species_type.clone().unwrap_or_default(),
                Column::Constant => entry.constant.clone().unwrap_or_default(),
                Column::InitialLevel => entry
                    .initial_level
                    .map(|level| level.to_string())
                    .unwrap_or_default(),
                Column::MaxLevel => entry
                    .max_level
                    .map(|level| level.to_string())
                    .unwrap_or_default(),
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

/// Splits a reference into "was quoted" and "the name".
pub(crate) fn unquote(reference: &str) -> (bool, &str) {
    let bytes = reference.as_bytes();
    if bytes.len() >= 2 && bytes[0] == b'"' && bytes[bytes.len() - 1] == b'"' {
        (true, &reference[1..reference.len() - 1])
    } else {
        (false, reference)
    }
}

/// Parses the Species sheet from its CSV text.
///
/// Returns the sheet and the diagnostics; the sheet is empty when the text holds an error that
/// makes its rows meaningless.
pub(crate) fn parse_sheet(
    part: &SourcePart<'_>,
) -> (
    SpeciesSheet,
    Vec<biodivine_lib_io_core::Diagnostic>,
    Vec<biodivine_lib_io_core::Diagnostic>,
) {
    let mut ctx = SheetCtx::new(part);
    let sheet = parse_species(&mut ctx);
    (sheet, ctx.errors, ctx.warnings)
}

fn parse_species(ctx: &mut SheetCtx<'_, '_>) -> SpeciesSheet {
    let Some(text) = read_sheet(ctx) else {
        return SpeciesSheet::default();
    };
    let text_len = ctx.part.text.len();
    let span_of = |record: usize, column: usize| -> Span {
        cell_span(&text, record, column)
            .map(|(start, end)| Span::new(start, end))
            .unwrap_or_else(|| Span::new(0, text_len))
    };
    let Some((header, rows)) = text.records.split_first() else {
        ctx.error(
            "missing-column",
            Span::new(0, text_len),
            "the Species sheet is empty; it must hold a header row",
        );
        return SpeciesSheet::default();
    };

    // The layout: one column per header cell, in the order of the file.
    let mut columns: Vec<Column> = Vec::with_capacity(header.len());
    for (index, name) in header.iter().enumerate() {
        let name = name.trim();
        let column = Column::classify(name);
        if column.is_known() && columns.contains(&column) {
            ctx.error(
                "duplicate-column",
                span_of(0, index),
                format!("the column `{name}` appears twice in the Species sheet"),
            );
        } else if matches!(column, Column::Unknown(_)) {
            ctx.warn(
                "unknown-column",
                span_of(0, index),
                format!(
                    "the column `{name}` is not one of the Species sheet; it is kept as ignored \
                     content and written back",
                ),
            );
        }
        columns.push(column);
    }
    if !columns
        .iter()
        .any(|column| matches!(column, Column::Id | Column::Name))
    {
        ctx.error(
            "missing-column",
            Span::new(0, text_len),
            "the Species sheet needs a `Species_ID` or a `Name` column (specification §2.2.2)",
        );
    }

    let mut sheet = SpeciesSheet {
        columns,
        entries: Vec::with_capacity(rows.len()),
    };
    for (row_index, row) in rows.iter().enumerate() {
        let record = row_index + 1;
        let mut entry = Species::default();
        let mut unknown_index = 0;
        for (column_index, column) in sheet.columns.iter().enumerate() {
            let cell = row
                .get(column_index)
                .map(|cell| cell.trim())
                .unwrap_or("")
                .to_owned();
            match column {
                Column::Id => {
                    if !cell.is_empty() {
                        if !is_sid(&cell) {
                            ctx.warn(
                                "invalid-identifier",
                                span_of(record, column_index),
                                format!(
                                    "`{cell}` is not a valid SBML identifier (specification §3); \
                                     it is kept as written",
                                ),
                            );
                        }
                        entry.id = Some(cell);
                    }
                }
                Column::Name => {
                    if !cell.is_empty() {
                        entry.name = Some(cell);
                    }
                }
                Column::Compartment => {
                    if !cell.is_empty() {
                        if !is_sid(&cell) {
                            ctx.warn(
                                "invalid-identifier",
                                span_of(record, column_index),
                                format!(
                                    "`{cell}` is not a valid SBML identifier (specification §3); \
                                     it is kept as written",
                                ),
                            );
                        }
                        entry.compartment = Some(cell);
                    }
                }
                Column::Type => {
                    if !cell.is_empty() {
                        if SpeciesType::from_str(&cell).is_err() {
                            ctx.warn(
                                "unknown-vocabulary-value",
                                span_of(record, column_index),
                                format!(
                                    "`{cell}` is not one of the types Input, Internal, Output; \
                                     it is kept as written",
                                ),
                            );
                        }
                        entry.species_type = Some(cell);
                    }
                }
                Column::Constant => {
                    if !cell.is_empty() {
                        if !is_constant_value(&cell) {
                            ctx.warn(
                                "unknown-vocabulary-value",
                                span_of(record, column_index),
                                format!(
                                    "`{cell}` is not one of the values True, False; it is kept \
                                     as written",
                                ),
                            );
                        }
                        entry.constant = Some(cell);
                    }
                }
                Column::InitialLevel | Column::MaxLevel => {
                    if !cell.is_empty() {
                        match cell.parse::<u32>() {
                            Ok(level) => {
                                if matches!(column, Column::InitialLevel) {
                                    entry.initial_level = Some(Level::new(level));
                                } else {
                                    entry.max_level = Some(Level::new(level));
                                }
                            }
                            Err(_) => ctx.error(
                                "invalid-integer",
                                span_of(record, column_index),
                                format!(
                                    "`{cell}` is not a level; the column {} holds a \
                                     non-negative integer",
                                    if matches!(column, Column::InitialLevel) {
                                        "`InitialLevel`"
                                    } else {
                                        "`MaxLevel`"
                                    },
                                ),
                            ),
                        }
                    }
                }
                Column::Relation(_) => {
                    if let Column::Relation(suffix) = column
                        && !cell.is_empty()
                    {
                        if !crate::vocabulary::is_relation(&cell) {
                            ctx.warn(
                                "unknown-vocabulary-value",
                                span_of(record, column_index),
                                format!(
                                    "`{cell}` is not a qualifier of the specification; it is \
                                     kept as written",
                                ),
                            );
                        }
                        entry.relations.push((*suffix, cell));
                    }
                }
                Column::Identifier(_) => {
                    if let Column::Identifier(suffix) = column
                        && !cell.is_empty()
                    {
                        entry.identifiers.push((*suffix, cell));
                    }
                }
                Column::Notes(_) => {
                    if !cell.is_empty() {
                        entry.notes.push(cell);
                    }
                }
                Column::Comments => {
                    if !cell.is_empty() {
                        entry.comments = Some(cell);
                    }
                }
                Column::Unknown(_) => {
                    entry.unknown.push(cell);
                    unknown_index += 1;
                }
            }
        }
        let _ = unknown_index;
        if entry.id.is_none() && entry.name.is_none() {
            ctx.error(
                "missing-identifier",
                span_of(record, 0),
                "a species needs a `Species_ID` or a `Name` (specification §2.2.2)",
            );
        }
        if let (Some(initial), Some(max)) = (entry.initial_level, entry.max_level)
            && initial > max
        {
            ctx.warn(
                "initial-exceeds-max",
                span_of(record, 0),
                format!(
                    "the initial level {} exceeds the maximum level {} (specification §2.2.2)",
                    initial.value(),
                    max.value(),
                ),
            );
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

    // Duplicate ids.
    let mut seen: Vec<&str> = Vec::new();
    for (row_index, entry) in sheet.entries.iter().enumerate() {
        if let Some(id) = &entry.id {
            if seen.contains(&id.as_str()) {
                ctx.error(
                    "duplicate-species",
                    span_of(row_index + 1, 0),
                    format!("the species id `{id}` appears more than once in the Species sheet"),
                );
            } else {
                seen.push(id);
            }
        }
    }
    sheet
}
