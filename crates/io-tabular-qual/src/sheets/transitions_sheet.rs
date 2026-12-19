//! The Transitions sheet: one row per rule, the core regulatory information of the model.

use biodivine_lib_io_core::{Expression, Span};

use crate::level::Level;
use crate::rule::print_expression;
use crate::sheets::common::{
    SheetCtx, SourcePart, cell_span, is_sid, parse_checked_rule, read_sheet, repeated,
};
use crate::sheets::species_sheet::{Annotation, pair_annotations, unquote};

/// One row of the Transitions sheet: one rule.
///
/// A row holds the target it updates, the level it updates it to, and the rule that decides when
/// (specification §2.2.4: only `Target` and `Rule` are required). Several rows with the same
/// target define one update function; see [`TransitionsSheet::update_functions`].
///
/// ```
/// use biodivine_lib_io_tabular_qual::TabularQualModel;
///
/// let model = TabularQualModel::parse(
///     "=== Species.csv\nSpecies_ID\nA\nB\nC\n\n=== Transitions.csv\nTarget,Level,Rule\nC,1,A & B\n",
/// )
/// .expect("valid")
/// .into_value();
/// let transition = &model.transitions_sheet().expect("sheet").entries()[0];
/// assert_eq!(transition.target(), "C");
/// assert_eq!(transition.level().map(|l| l.value()), Some(1));
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct Transition {
    pub(crate) id: Option<String>,
    pub(crate) name: Option<String>,
    pub(crate) target: String,
    pub(crate) level: Option<Level>,
    pub(crate) rule: Expression,
    pub(crate) relations: Vec<(u32, String)>,
    pub(crate) identifiers: Vec<(u32, String)>,
    pub(crate) notes: Vec<String>,
    pub(crate) comments: Option<String>,
    /// One cell per unknown column of the sheet, in the order of the columns.
    pub(crate) unknown: Vec<String>,
    /// The cells of the row beyond the header, kept as written.
    pub(crate) extra: Vec<String>,
}

impl Transition {
    /// A rule for `target`, with the level left to the format's default.
    ///
    /// The rule is taken as it stands; the model checks it against its species when the
    /// transition is added ([`crate::TabularQualModel::add_transition`]).
    pub fn new(target: impl Into<String>, rule: Expression) -> Self {
        Self {
            id: None,
            name: None,
            target: target.into(),
            level: None,
            rule,
            relations: Vec::new(),
            identifiers: Vec::new(),
            notes: Vec::new(),
            comments: None,
            unknown: Vec::new(),
            extra: Vec::new(),
        }
    }

    /// The `Transitions_ID` cell, as written.
    pub fn id(&self) -> Option<&str> {
        self.id.as_deref()
    }

    /// The `Name` cell, as written.
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// The `Target` cell, as written: an id, or a name that is not SId-shaped in double quotes.
    pub fn target(&self) -> &str {
        &self.target
    }

    /// The `Level` cell; `None` when the cell is empty, which the format reads as Boolean
    /// (the grammar document: "When the Level column is empty (or absent), the model is treated
    /// as Boolean").
    pub fn level(&self) -> Option<Level> {
        self.level
    }

    /// The rule, as the tree the format's grammar gives it.
    pub fn rule(&self) -> &Expression {
        &self.rule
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

    /// The annotation pairs of the transition; an identifier without a relation takes the
    /// default qualifier `isDescribedBy` (specification §2.2.4).
    pub fn annotations(&self) -> Vec<Annotation<'_>> {
        pair_annotations(&self.relations, &self.identifiers, "isDescribedBy")
    }

    /// Sets the `Transitions_ID` cell.
    pub fn set_id(&mut self, id: impl Into<String>) {
        self.id = Some(id.into());
    }

    /// Sets the `Name` cell.
    pub fn set_name(&mut self, name: impl Into<String>) {
        self.name = Some(name.into());
    }

    /// Sets the `Target` cell; the target should be the id or the name of a species.
    pub fn set_target(&mut self, target: impl Into<String>) {
        self.target = target.into();
    }

    /// Sets the `Level` cell.
    pub fn set_level(&mut self, level: Option<Level>) {
        self.level = level;
    }

    /// Sets the rule.
    pub fn set_rule(&mut self, rule: Expression) {
        self.rule = rule;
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

/// The update function of one target: the rows of the Transitions sheet that name it.
///
/// The terms are ordered by **descending level**, which is what the specification intends (its
/// examples list the levels 3, 2, 1); the sheet itself keeps the order of the file. A row
/// without a `Level` counts as level 1, the default of the format.
#[derive(Debug, Clone, PartialEq)]
pub struct UpdateFunction<'a> {
    target: &'a str,
    terms: Vec<Term<'a>>,
}

impl UpdateFunction<'_> {
    /// The target, as the file writes it.
    pub fn target(&self) -> &str {
        self.target
    }

    /// The terms, by descending level; rows of equal level keep the order of the file.
    pub fn terms(&self) -> &[Term<'_>] {
        &self.terms
    }

    /// The level the target takes when no term holds: 0, as the grammar document of the format
    /// fixes it ("The default (when no rule matches) is level 0").
    pub fn default_level(&self) -> Level {
        Level::new(0)
    }
}

/// One term of an update function: one row of the Transitions sheet.
#[derive(Debug, Clone, PartialEq)]
pub struct Term<'a> {
    level: Level,
    rule: &'a Expression,
}

impl Term<'_> {
    /// The level the term selects.
    pub fn level(&self) -> Level {
        self.level
    }

    /// The condition under which the term selects its level.
    pub fn rule(&self) -> &Expression {
        self.rule
    }
}

/// One column of the Transitions sheet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Column {
    Id,
    Name,
    Target,
    Level,
    Rule,
    Relation(u32),
    Identifier(u32),
    Notes(u32),
    Comments,
    Unknown(String),
}

impl Column {
    fn classify(name: &str) -> Column {
        match name {
            "Transitions_ID" => Column::Id,
            "Name" => Column::Name,
            "Target" => Column::Target,
            "Level" => Column::Level,
            "Rule" => Column::Rule,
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
            Column::Id => "Transitions_ID".to_owned(),
            Column::Name => "Name".to_owned(),
            Column::Target => "Target".to_owned(),
            Column::Level => "Level".to_owned(),
            Column::Rule => "Rule".to_owned(),
            Column::Comments => "Comments".to_owned(),
            Column::Relation(n) => format!("Relation{n}"),
            Column::Identifier(n) => format!("Identifier{n}"),
            Column::Notes(n) => format!("Notes{n}"),
            Column::Unknown(name) => name.clone(),
        }
    }
}

/// The Transitions sheet: the rules of the model, in the order of the file.
///
/// ```
/// use biodivine_lib_io_tabular_qual::TabularQualModel;
///
/// let model = TabularQualModel::parse(
///     "=== Species.csv\nSpecies_ID,Name\nA,A\nB,B\nC,C\n\n=== Transitions.csv\nTarget,Level,Rule\nA,2,B\nA,1,B | C\n",
/// )
/// .expect("valid")
/// .into_value();
/// let sheet = model.transitions_sheet().expect("the Transitions sheet");
/// let functions: Vec<_> = sheet.update_functions().collect();
/// assert_eq!(functions.len(), 1);
/// // The terms come by descending level, whatever the order of the rows.
/// assert_eq!(functions[0].terms()[0].level().value(), 2);
/// assert_eq!(functions[0].terms()[1].level().value(), 1);
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct TransitionsSheet {
    pub(crate) columns: Vec<Column>,
    pub(crate) entries: Vec<Transition>,
}

impl Default for TransitionsSheet {
    fn default() -> Self {
        Self::new()
    }
}

impl TransitionsSheet {
    /// An empty sheet with the canonical columns of the specification.
    pub fn new() -> Self {
        Self {
            columns: vec![
                Column::Id,
                Column::Name,
                Column::Target,
                Column::Level,
                Column::Rule,
                Column::Relation(1),
                Column::Identifier(1),
                Column::Notes(1),
                Column::Comments,
            ],
            entries: Vec::new(),
        }
    }

    /// The rules, in the order of the file.
    pub fn entries(&self) -> &[Transition] {
        &self.entries
    }

    /// The rule at position `index`, mutably.
    ///
    /// This is the way to edit one rule of an existing model: the rule keeps its place in the
    /// sheet, and [`Transition::set_rule`] and its siblings change it in place.
    pub fn entry_mut(&mut self, index: usize) -> Option<&mut Transition> {
        self.entries.get_mut(index)
    }

    /// The number of rules.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the sheet holds no rule.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The update function of every target, in the order the targets first appear; the terms of
    /// each come by descending level.
    ///
    /// Rows are grouped by the target as the file writes it: `A` and `"A"` are two targets when
    /// the file writes them differently.
    pub fn update_functions(&self) -> impl Iterator<Item = UpdateFunction<'_>> {
        let mut groups: Vec<(&str, Vec<Term<'_>>)> = Vec::new();
        for entry in &self.entries {
            let level = entry.level.unwrap_or_else(|| Level::new(1));
            let term = Term {
                level,
                rule: &entry.rule,
            };
            match groups
                .iter_mut()
                .find(|(target, _)| *target == entry.target)
            {
                Some((_, terms)) => terms.push(term),
                None => groups.push((entry.target.as_str(), vec![term])),
            }
        }
        groups.into_iter().map(|(target, mut terms)| {
            // Descending level, the file order within one level.
            terms.sort_by_key(|term| std::cmp::Reverse(term.level.value()));
            UpdateFunction { target, terms }
        })
    }

    /// Adds a rule; the model checks the rule against its species first.
    pub fn add(&mut self, transition: Transition) -> Result<(), crate::error::ModelError> {
        // Grow the repeated columns so that every relation, identifier and note of the entry has
        // a cell; the writer writes no cell beyond the last column of its kind.
        crate::sheets::common::ensure_repeated_columns(
            &mut self.columns,
            [
                transition.relations.len(),
                transition.identifiers.len(),
                transition.notes.len(),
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
        self.entries.push(transition);
        Ok(())
    }

    /// Removes and returns the rule at `index`.
    pub fn remove(&mut self, index: usize) -> Result<Transition, crate::error::ModelError> {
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

    fn cells_of(&self, entry: &Transition) -> Vec<String> {
        let mut cells = Vec::with_capacity(self.columns.len());
        let mut relation = 0;
        let mut identifier = 0;
        let mut note = 0;
        let mut unknown = 0;
        for column in &self.columns {
            let cell = match column {
                Column::Id => entry.id.clone().unwrap_or_default(),
                Column::Name => entry.name.clone().unwrap_or_default(),
                Column::Target => write_reference(&entry.target),
                Column::Level => entry
                    .level
                    .map(|level| level.to_string())
                    .unwrap_or_default(),
                Column::Rule => print_expression(&entry.rule),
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

/// Parses the Transitions sheet.
///
/// `resolve` answers whether a name is the id or the name of a species; every rule and every
/// target is checked with it.
pub(crate) fn parse_sheet(
    part: &SourcePart<'_>,
    resolve: &dyn Fn(&str) -> bool,
) -> (
    TransitionsSheet,
    Vec<biodivine_lib_io_core::Diagnostic>,
    Vec<biodivine_lib_io_core::Diagnostic>,
) {
    let mut ctx = SheetCtx::new(part);
    let sheet = parse_transitions(&mut ctx, resolve);
    (sheet, ctx.errors, ctx.warnings)
}

fn parse_transitions(
    ctx: &mut SheetCtx<'_, '_>,
    resolve: &dyn Fn(&str) -> bool,
) -> TransitionsSheet {
    let Some(text) = read_sheet(ctx) else {
        return TransitionsSheet {
            columns: Vec::new(),
            entries: Vec::new(),
        };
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
            "the Transitions sheet is empty; it must hold a header row",
        );
        return TransitionsSheet {
            columns: Vec::new(),
            entries: Vec::new(),
        };
    };

    let mut columns: Vec<Column> = Vec::with_capacity(header.len());
    for (index, name) in header.iter().enumerate() {
        let name = name.trim();
        let column = Column::classify(name);
        if column.is_known() && columns.contains(&column) {
            ctx.error(
                "duplicate-column",
                span_of(0, index),
                format!("the column `{name}` appears twice in the Transitions sheet"),
            );
        } else if matches!(column, Column::Unknown(_)) {
            ctx.warn(
                "unknown-column",
                span_of(0, index),
                format!(
                    "the column `{name}` is not one of the Transitions sheet; it is kept as \
                     ignored content and written back",
                ),
            );
        }
        columns.push(column);
    }
    for required in ["Target", "Rule"] {
        let present = columns.iter().any(|column| match column {
            Column::Target if required == "Target" => true,
            Column::Rule if required == "Rule" => true,
            _ => false,
        });
        if !present {
            ctx.error(
                "missing-column",
                Span::new(0, text_len),
                format!("the Transitions sheet needs a `{required}` column (specification §2.2.4)"),
            );
        }
    }

    let mut sheet = TransitionsSheet {
        columns,
        entries: Vec::with_capacity(rows.len()),
    };
    for (row_index, row) in rows.iter().enumerate() {
        let record = row_index + 1;
        let mut entry = Transition {
            id: None,
            name: None,
            target: String::new(),
            level: None,
            rule: Expression::literal("TRUE", Span::new(0, 0)),
            relations: Vec::new(),
            identifiers: Vec::new(),
            notes: Vec::new(),
            comments: None,
            unknown: Vec::new(),
            extra: Vec::new(),
        };
        for (column_index, column) in sheet.columns.iter().enumerate() {
            let cell = row.get(column_index).map(|cell| cell.trim()).unwrap_or("");
            match column {
                Column::Id => {
                    if !cell.is_empty() {
                        if !is_sid(cell) {
                            ctx.warn(
                                "invalid-identifier",
                                span_of(record, column_index),
                                format!(
                                    "`{cell}` is not a valid SBML identifier (specification §3); \
                                     it is kept as written",
                                ),
                            );
                        }
                        entry.id = Some(cell.to_owned());
                    }
                }
                Column::Name => {
                    if !cell.is_empty() {
                        entry.name = Some(cell.to_owned());
                    }
                }
                Column::Target => {
                    if !cell.is_empty() {
                        let (quoted, name) = unquote(cell);
                        if resolve(name) {
                            // The quotes of a name are notation; the model holds the name.
                            entry.target = name.to_owned();
                        } else {
                            ctx.error(
                                "unknown-species",
                                span_of(record, column_index),
                                if quoted {
                                    format!(
                                        "`{cell}` is not the name of a species of the Species \
                                         sheet",
                                    )
                                } else {
                                    format!(
                                        "`{cell}` is not the id nor the name of a species of the \
                                         Species sheet",
                                    )
                                },
                            );
                            entry.target = name.to_owned();
                        }
                    } else {
                        ctx.error(
                            "missing-target",
                            span_of(record, column_index),
                            "the `Target` column is required (specification §2.2.4); this row \
                             has none",
                        );
                    }
                }
                Column::Level => {
                    if !cell.is_empty() {
                        match cell.parse::<u32>() {
                            Ok(level) => entry.level = Some(Level::new(level)),
                            Err(_) => ctx.error(
                                "invalid-integer",
                                span_of(record, column_index),
                                format!(
                                    "`{cell}` is not a level; the `Level` column holds a \
                                     non-negative integer",
                                ),
                            ),
                        }
                    }
                }
                Column::Rule => {
                    if !cell.is_empty() {
                        let cell_span =
                            cell_span(&text, record, column_index).unwrap_or((0, text_len));
                        match parse_checked_rule(cell, resolve) {
                            Ok(rule) => entry.rule = rule,
                            Err(problems) => {
                                for problem in &problems {
                                    ctx.rule_problem(cell_span, cell, problem);
                                }
                            }
                        }
                    } else {
                        ctx.error(
                            "empty-rule",
                            span_of(record, column_index),
                            "the `Rule` column is required (specification §2.2.4); this row has \
                             an empty one",
                        );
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

    let mut seen: Vec<&str> = Vec::new();
    for (row_index, entry) in sheet.entries.iter().enumerate() {
        if let Some(id) = &entry.id {
            if seen.contains(&id.as_str()) {
                ctx.error(
                    "duplicate-identifier",
                    span_of(row_index + 1, 0),
                    format!(
                        "the transition id `{id}` appears more than once in the Transitions sheet"
                    ),
                );
            } else {
                seen.push(id);
            }
        }
    }
    sheet
}

/// Writes a reference (a target) as the file writes it: bare when the name is SId-shaped, in
/// double quotes otherwise (specification §3: names that do not conform to SId requirements
/// "must be enclosed in double quotes when used").
pub(crate) fn write_reference(reference: &str) -> String {
    let (_, name) = unquote(reference);
    if is_sid(name) {
        name.to_owned()
    } else {
        format!("\"{name}\"")
    }
}
