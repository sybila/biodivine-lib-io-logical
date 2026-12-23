use crate::cells::{Cells, INTERACTIONS, MODEL, SPECIES, Schema, TRANSITIONS};
use crate::csv::{Cell, CsvReader, Place, source_positions, strip_extension};
use crate::dialect::dialect;
use crate::error::ModelError;
use crate::interaction::{Interaction, Sign};
use crate::model::TabularQualModel;
use crate::other_sheet::{OtherSheet, SheetKind};
use crate::rule::{RuleProblem, parse_rule, references};
use crate::species::{Species, SpeciesType, parse_bool};
use crate::transition::{Transition, read_reference};
use biodivine_lib_io_core::{
    Diagnostic, Expression, ParseError, Parsed, Severity, Span, TextInput,
};
use std::collections::{BTreeMap, BTreeSet};

/// The relations of the format: the qualifiers of BioModels.net for biology and for models.
const RELATIONS: [&str; 21] = [
    "is",
    "hasVersion",
    "isVersionOf",
    "isDescribedBy",
    "hasPart",
    "isPartOf",
    "hasProperty",
    "isPropertyOf",
    "encodes",
    "isEncodedBy",
    "isHomologTo",
    "occursIn",
    "hasTaxon",
    "hasSource",
    "hasSink",
    "hasMediator",
    "hasMultiplier",
    "hasPhysicalEntity",
    "isDerivedFrom",
    "isInstanceOf",
    "hasInstance",
];

/// One sheet, before its content is read.
pub(crate) struct Sheet<'a> {
    pub(crate) name: String,
    /// The text that the places of the cells refer to, if they do.
    pub(crate) input: Option<&'a TextInput>,
    /// The place for problems of the sheet as a whole.
    pub(crate) start: Place,
    pub(crate) rows: Vec<Vec<Cell>>,
}

/// Reads one text with all sheets. See [`TabularQualModel::parse`].
pub(crate) fn parse(input: &str) -> Result<Parsed<TabularQualModel>, ParseError> {
    let input = TextInput::new(input);
    let mut parser = Parser::default();
    let mut reader = CsvReader::new(&input);
    let mut sheets: Vec<Sheet<'_>> = Vec::new();
    loop {
        let start = reader.position();
        if let Some(file_name) = reader.read_marker() {
            sheets.push(Sheet {
                name: strip_extension(file_name).unwrap_or(file_name).to_owned(),
                input: Some(&input),
                start: Place::Text(Span::new(start, reader.position()).trim(input.text())),
                rows: Vec::new(),
            });
            continue;
        }
        let Some(row) = reader.read_row() else {
            break;
        };
        match sheets.last_mut() {
            Some(sheet) => sheet.rows.push(row),
            None if is_blank(&row) => {}
            None => {
                let span = Span::new(start, reader.position()).trim(input.text());
                let message = "expected a line that begins a sheet, such as `=== Species.csv`";
                let severity = Severity::Error;
                let problem = Diagnostic::at(&input, "missing-sheet-name", severity, span, message);
                return Err(ParseError::single(problem));
            }
        }
    }
    parser.report_unclosed(&input, &reader);
    parser.build(sheets)
}

/// Reads the texts of CSV files. See [`TabularQualModel::read_parts`].
pub(crate) fn read_parts(
    parts: impl IntoIterator<Item = (impl AsRef<str>, impl AsRef<str>)>,
) -> Result<Parsed<TabularQualModel>, ParseError> {
    let mut parser = Parser::default();
    let parts: Vec<(String, TextInput)> = parts
        .into_iter()
        .map(|(name, text)| (name.as_ref().to_owned(), TextInput::new(text.as_ref())))
        .collect();
    let mut sheets = Vec::new();
    for (file_name, input) in &parts {
        parser.sheet_name.clone_from(file_name);
        parser.input = Some(input);
        let start = Place::Text(Span::new(0, 0));
        let Some(name) = strip_extension(file_name) else {
            let message = "expected a file with the extension `.csv`";
            parser.error("invalid-sheet-name", start, message);
            continue;
        };
        let mut reader = CsvReader::new(input);
        let rows = std::iter::from_fn(|| reader.read_row()).collect();
        parser.report_unclosed(input, &reader);
        sheets.push(Sheet {
            name: name.to_owned(),
            input: Some(input),
            start,
            rows,
        });
    }
    parser.build(sheets)
}

/// The content of a sheet with a header.
struct Table {
    /// The names of the columns. The name is empty when the column is ignored.
    columns: Vec<String>,
    rows: Vec<Vec<Cell>>,
}

impl Table {
    /// The cell of a row in a column, if it is not empty.
    fn find<'a>(&self, row: &'a [Cell], column: &str) -> Option<&'a Cell> {
        let index = self.columns.iter().position(|name| name == column)?;
        row.get(index).filter(|cell| !cell.text.trim().is_empty())
    }
}

#[derive(Default)]
pub(crate) struct Parser<'a> {
    diagnostics: Vec<Diagnostic>,
    /// The sheet that is being read.
    sheet_name: String,
    input: Option<&'a TextInput>,
}

impl<'a> Parser<'a> {
    fn report(&mut self, code: &str, severity: Severity, place: Place, message: &str) {
        let message = match self.sheet_name.as_str() {
            "" => message.to_owned(),
            name => format!("in the sheet `{name}`: {message}"),
        };
        self.diagnostics.push(match (place, self.input) {
            (Place::Text(span), Some(input)) => {
                Diagnostic::at(input, code, severity, span, message)
            }
            (Place::Text(span), None) => {
                let start = biodivine_lib_io_core::Position::new(1, 1);
                Diagnostic::new(code, severity, span, start, message)
            }
            (Place::Worksheet(position), _) => {
                Diagnostic::new(code, severity, Span::new(0, 0), position, message)
            }
        });
    }

    pub(crate) fn error(&mut self, code: &str, place: Place, message: impl AsRef<str>) {
        self.report(code, Severity::Error, place, message.as_ref());
    }

    fn warning(&mut self, code: &str, place: Place, message: impl AsRef<str>) {
        self.report(code, Severity::Warning, place, message.as_ref());
    }

    fn report_unclosed(&mut self, input: &'a TextInput, reader: &CsvReader<'_>) {
        self.input = Some(input);
        for span in &reader.unclosed {
            let message = "expected a closing `\"` at the end of the cell";
            self.error("invalid-csv", Place::Text(*span), message);
        }
    }

    /// Reads the content of all sheets and creates the model.
    pub(crate) fn build(
        mut self,
        sheets: Vec<Sheet<'a>>,
    ) -> Result<Parsed<TabularQualModel>, ParseError> {
        let whole_input = sheets.first().map(|sheet| (sheet.input, sheet.start));
        let mut known: BTreeMap<SheetKind, Sheet<'a>> = BTreeMap::new();
        let mut others: Vec<Sheet<'a>> = Vec::new();
        let mut names = BTreeSet::new();
        for mut sheet in sheets {
            sheet.rows.retain(|row| !is_blank(row));
            let kind = SheetKind::find(&sheet.name);
            let name = kind.map_or_else(|| sheet.name.clone(), |kind| kind.name().to_owned());
            if !names.insert(name.to_lowercase()) {
                let message = format!("there is more than one sheet `{name}`");
                self.enter(&sheet);
                self.error("duplicate-sheet", sheet.start, message);
                continue;
            }
            match kind {
                Some(kind) => {
                    known.insert(kind, sheet);
                }
                None => others.push(sheet),
            }
        }

        let mut model = TabularQualModel::default();
        if let Some(sheet) = known.remove(&SheetKind::Model) {
            self.read_info(sheet, &mut model);
        }
        let has_species = match known.remove(&SheetKind::Species) {
            Some(sheet) => self.read_species(sheet, &mut model),
            None => false,
        };
        if let Some(sheet) = known.remove(&SheetKind::Transitions) {
            self.read_transitions(sheet, &mut model, has_species);
        }
        if let Some(sheet) = known.remove(&SheetKind::Interactions) {
            self.read_interactions(sheet, &mut model, has_species);
        }
        for sheet in others {
            self.read_other_sheet(sheet, &mut model);
        }

        for required in [SheetKind::Species, SheetKind::Transitions] {
            if !names.contains(&required.name().to_lowercase()) {
                let (input, start) = whole_input.unwrap_or((None, Place::Text(Span::new(0, 0))));
                self.input = input;
                self.sheet_name.clear();
                let name = required.name();
                self.error("missing-sheet", start, format!("expected a sheet `{name}`"));
            }
        }
        Parsed::from_diagnostics(model, self.diagnostics)
    }

    fn enter(&mut self, sheet: &Sheet<'a>) {
        self.sheet_name.clone_from(&sheet.name);
        self.input = sheet.input;
    }

    fn read_info(&mut self, sheet: Sheet<'a>, model: &mut TabularQualModel) {
        self.enter(&sheet);
        for row in &sheet.rows {
            let mut texts = row.iter().map(|cell| cell.text.trim());
            let name = MODEL.canonical_name(texts.next().unwrap_or_default());
            let text = texts.next().unwrap_or_default();
            let ignored = if name.is_empty() { 0 } else { 2 };
            self.report_ignored(row.iter().skip(ignored));
            if name.is_empty() || text.is_empty() {
                continue;
            }
            if !MODEL.contains(&name) {
                let message = format!("the field `{name}` is not a part of the format");
                self.warning("unknown-field", row[0].place, message);
            }
            if model.info.cells.get(&name).is_some() {
                let message = format!("only the last text of the field `{name}` is used");
                self.warning("duplicate-field", row[0].place, message);
            }
            model.info.cells.set(&name, text);
        }
    }

    /// Returns `false` when it is not clear which species the model has.
    fn read_species(&mut self, sheet: Sheet<'a>, model: &mut TabularQualModel) -> bool {
        let Some(table) = self.read_table(sheet, &SPECIES, &[&["Species_ID", "Name"]]) else {
            return false;
        };
        for row in &table.rows {
            let mut cells = self.read_cells(&table, row);
            self.check_identifier(&table, row, "Species_ID");
            self.check_identifier(&table, row, "Compartment");
            self.check_value(
                &table,
                row,
                "Type",
                "`Input`, `Internal` or `Output`",
                |text| SpeciesType::parse(text).is_some(),
            );
            self.check_value(&table, row, "Constant", "`True` or `False`", |text| {
                parse_bool(text).is_some()
            });
            self.read_level(&table, row, "InitialLevel", &mut cells);
            self.read_level(&table, row, "MaxLevel", &mut cells);
            let species = Species { cells };
            if let (Some(initial), Some(max)) = (species.initial_level(), species.max_level())
                && initial > max
            {
                let place = table.find(row, "InitialLevel").map(|cell| cell.place);
                let message = format!("the initial level {initial} is above the maximum {max}");
                self.warning(
                    "initial-level-above-maximum",
                    place.unwrap_or(row[0].place),
                    message,
                );
            }
            let place = table.find(row, "Species_ID").map(|cell| cell.place);
            if let Some(name) = species.name()
                && model.index.has_name(name)
            {
                let place = table
                    .find(row, "Name")
                    .map_or(row[0].place, |cell| cell.place);
                let message = format!("there is more than one species with the name `{name}`");
                self.warning("duplicate-name", place, message);
            }
            if let Err(error) = model.push_species(species) {
                let code = match error {
                    ModelError::DuplicateIdentifier { .. } => "duplicate-identifier",
                    _ => "missing-identifier",
                };
                self.error(code, place.unwrap_or(row[0].place), error.to_string());
            }
        }
        true
    }

    fn read_transitions(
        &mut self,
        sheet: Sheet<'a>,
        model: &mut TabularQualModel,
        has_species: bool,
    ) {
        let required: &[&[&str]] = &[&["Target"], &["Rule"]];
        let Some(table) = self.read_table(sheet, &TRANSITIONS, required) else {
            return;
        };
        let mut targets_by_id: BTreeMap<String, Option<usize>> = BTreeMap::new();
        for row in &table.rows {
            let mut cells = self.read_cells(&table, row);
            self.check_identifier(&table, row, "Transitions_ID");
            self.read_level(&table, row, "Level", &mut cells);
            let known = has_species.then_some(&*model);
            let has_target = self.read_reference(&table, row, "Target", &mut cells, known);
            let rule = self.read_rule(&table, row, known);
            cells.set("Rule", "");
            let (true, Some(rule)) = (has_target, rule) else {
                continue;
            };
            let transition = Transition { cells, rule };
            if let (Some(id), Some(cell)) = (transition.id(), table.find(row, "Transitions_ID")) {
                let target = model.index.find(transition.target());
                if *targets_by_id.entry(id.to_owned()).or_insert(target) != target {
                    let message = format!("transitions with different targets have the id `{id}`");
                    self.warning("shared-identifier", cell.place, message);
                }
            }
            model.transitions.push(transition);
        }
    }

    fn read_interactions(
        &mut self,
        sheet: Sheet<'a>,
        model: &mut TabularQualModel,
        has_species: bool,
    ) {
        let required: &[&[&str]] = &[&["Target"], &["Source"]];
        let Some(table) = self.read_table(sheet, &INTERACTIONS, required) else {
            return;
        };
        for row in &table.rows {
            let mut cells = self.read_cells(&table, row);
            let signs = "`positive`, `negative`, `dual` or `unknown`";
            self.check_value(&table, row, "Sign", signs, |text| {
                Sign::parse(text).is_some()
            });
            let known = has_species.then_some(&*model);
            let has_target = self.read_reference(&table, row, "Target", &mut cells, known);
            let has_source = self.read_reference(&table, row, "Source", &mut cells, known);
            if has_target && has_source {
                model.interactions.push(Interaction { cells });
            }
        }
    }

    fn read_other_sheet(&mut self, sheet: Sheet<'a>, model: &mut TabularQualModel) {
        self.enter(&sheet);
        let to_texts = |row: Vec<Cell>| row.into_iter().map(|cell| cell.text).collect();
        let rows = sheet.rows.into_iter().map(to_texts).collect();
        match OtherSheet::new(&sheet.name, rows) {
            Ok(other) => {
                // The official template has these two sheets.
                if !matches!(sheet.name.as_str(), "README" | "Appendix") {
                    let message = "the sheet is not a part of the format; its name is not `Model`, \
                                   `Species`, `Transitions` or `Interactions`, and does not end \
                                   with one of them after a `_`";
                    self.warning("unknown-sheet", sheet.start, message);
                }
                model.insert_other_sheet(other);
            }
            Err(_) => {
                let message = "expected a name that can be a part of a file name";
                self.error("invalid-sheet-name", sheet.start, message);
            }
        }
    }

    /// Reads the header. At least one column of each group in `required` must exist.
    fn read_table(
        &mut self,
        mut sheet: Sheet<'a>,
        schema: &Schema,
        required: &[&[&str]],
    ) -> Option<Table> {
        self.enter(&sheet);
        let header = match sheet.rows.is_empty() {
            true => Vec::new(),
            false => sheet.rows.remove(0),
        };
        let mut seen = BTreeSet::new();
        let mut columns = Vec::with_capacity(header.len());
        for cell in &header {
            let name = schema.canonical_name(cell.text.trim());
            if !name.is_empty() && !seen.insert(name.clone()) {
                let message = format!("there is more than one column `{name}`");
                self.error("duplicate-column", cell.place, message);
            } else if !name.is_empty() && !schema.contains(&name) {
                let message = format!("the column `{name}` is not a part of the format");
                self.warning("unknown-column", cell.place, message);
            }
            columns.push(name);
        }
        let mut is_complete = true;
        for names in required {
            if !names.iter().any(|&name| seen.contains(name)) {
                let place = header.first().map_or(sheet.start, |cell| cell.place);
                let message = format!("expected a column `{}`", names.join("` or `"));
                self.error("missing-column", place, message);
                is_complete = false;
            }
        }
        is_complete.then_some(Table {
            columns,
            rows: sheet.rows,
        })
    }

    /// Reads the texts of a row, and checks everything that is the same for all sheets.
    fn read_cells(&mut self, table: &Table, row: &[Cell]) -> Cells {
        let mut cells = Cells::default();
        for (cell, column) in row.iter().zip(&table.columns) {
            if column.is_empty() {
                self.report_ignored(std::iter::once(cell));
                continue;
            }
            let text = cell.text.trim();
            let is_relation = column
                .strip_prefix("Relation")
                .is_some_and(|number| number.bytes().all(|byte| byte.is_ascii_digit()));
            let mut relations = RELATIONS.iter();
            if is_relation
                && !text.is_empty()
                && !relations.any(|relation| relation.eq_ignore_ascii_case(text))
            {
                let message = format!("`{text}` is not a relation of the format");
                self.warning("unknown-value", cell.place, message);
            }
            cells.set(column, text);
        }
        self.report_ignored(row.iter().skip(table.columns.len()));
        cells
    }

    fn report_ignored<'c>(&mut self, cells: impl Iterator<Item = &'c Cell>) {
        for cell in cells {
            if !cell.text.trim().is_empty() {
                let message = "the text is ignored, because its column does not have a name";
                self.warning("unnamed-column", cell.place, message);
                // One warning for a row is enough.
                return;
            }
        }
    }

    fn check_identifier(&mut self, table: &Table, row: &[Cell], column: &str) {
        if let Some(cell) = table.find(row, column) {
            let text = cell.text.trim();
            if !dialect().identifier().matches(text) {
                let message = format!(
                    "`{text}` in the column `{column}` should only have letters, digits and `_`, \
                     and not start with a digit"
                );
                self.warning("invalid-identifier", cell.place, message);
            }
        }
    }

    fn check_value(
        &mut self,
        table: &Table,
        row: &[Cell],
        column: &str,
        expected: &str,
        is_valid: impl Fn(&str) -> bool,
    ) {
        if let Some(cell) = table.find(row, column) {
            let text = cell.text.trim();
            if !is_valid(text) {
                let message =
                    format!("expected {expected} in the column `{column}`, found `{text}`");
                self.warning("unknown-value", cell.place, message);
            }
        }
    }

    fn read_level(&mut self, table: &Table, row: &[Cell], column: &str, cells: &mut Cells) {
        if let Some(cell) = table.find(row, column) {
            let text = cell.text.trim();
            match text.parse::<u32>() {
                Ok(level) => cells.set(column, &level.to_string()),
                Err(_) => {
                    let message =
                        format!("expected a level in the column `{column}`, found `{text}`");
                    self.error("invalid-level", cell.place, message);
                }
            }
        }
    }

    /// Reads the id or the name of a species. Returns `false` when there is a problem. The name is
    /// not checked when `model` is `None`.
    fn read_reference(
        &mut self,
        table: &Table,
        row: &[Cell],
        column: &str,
        cells: &mut Cells,
        model: Option<&TabularQualModel>,
    ) -> bool {
        let cell = table.find(row, column);
        let name = cell.map_or("", |cell| read_reference(cell.text.trim()));
        let place = cell.map_or(row[0].place, |cell| cell.place);
        if name.is_empty() {
            let message = format!("expected the name of a species in the column `{column}`");
            self.error("missing-species", place, message);
            return false;
        }
        if let Some(model) = model
            && let Err(error) = model.check_reference(name)
        {
            self.error("unknown-species", place, error.to_string());
            return false;
        }
        cells.set(column, name);
        true
    }

    fn read_rule(
        &mut self,
        table: &Table,
        row: &[Cell],
        model: Option<&TabularQualModel>,
    ) -> Option<Expression> {
        let Some(cell) = table.find(row, "Rule") else {
            let message = "expected a rule in the column `Rule`";
            self.error("missing-rule", row[0].place, message);
            return None;
        };
        let (rule, problems) = match parse_rule(cell.text.trim()) {
            Ok(rule) => {
                let mut used = Vec::new();
                references(&rule, &mut used);
                let check = |(name, span)| {
                    let error = model?.check_reference(name).err()?;
                    Some(RuleProblem {
                        code: "unknown-species".to_owned(),
                        span,
                        message: error.to_string(),
                    })
                };
                let problems: Vec<_> = used.into_iter().filter_map(check).collect();
                (Some(rule), problems)
            }
            Err(problems) => (None, problems),
        };
        if problems.is_empty() {
            return rule;
        }
        self.report_rule_problems(cell, &problems);
        None
    }

    fn report_rule_problems(&mut self, cell: &Cell, problems: &[RuleProblem]) {
        let positions = match (cell.place, self.input) {
            (Place::Text(span), Some(input)) => source_positions(input, span),
            _ => Vec::new(),
        };
        let removed = cell.text.len() - cell.text.trim_start().len();
        for problem in problems {
            let find = |offset: usize| positions.get(removed + offset).copied();
            let place = match (find(problem.span.start()), find(problem.span.end())) {
                (Some(start), Some(end)) => Place::Text(Span::new(start, end)),
                _ => cell.place,
            };
            self.error(&problem.code, place, &problem.message);
        }
    }
}

fn is_blank(row: &[Cell]) -> bool {
    row.iter().all(|cell| cell.text.trim().is_empty())
}
