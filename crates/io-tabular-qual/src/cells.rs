use std::collections::{BTreeMap, BTreeSet};

/// The columns that the format defines for a sheet, in the order in which they are written.
///
/// A name with `#` at the end is a numbered column, such as `Notes1`, `Notes2` and so on.
pub(crate) struct Schema(&'static [&'static str]);

pub(crate) static MODEL: Schema = Schema(&[
    "Model_ID",
    "Model_source",
    "Name",
    "Publication",
    "Origin_publication",
    "Origin_model",
    "Taxon",
    "Biological_process",
    "Created",
    "Modified",
    "Creator#",
    "Contributor#",
    "Version",
    "Notes#",
    "Comments",
]);

pub(crate) static SPECIES: Schema = Schema(&[
    "Species_ID",
    "Name",
    "Relation#",
    "Identifier#",
    "Compartment",
    "Type",
    "Constant",
    "InitialLevel",
    "MaxLevel",
    "Notes#",
    "Comments",
]);

pub(crate) static TRANSITIONS: Schema = Schema(&[
    "Transitions_ID",
    "Name",
    "Target",
    "Level",
    "Rule",
    "Relation#",
    "Identifier#",
    "Notes#",
    "Comments",
]);

pub(crate) static INTERACTIONS: Schema = Schema(&[
    "Target",
    "Source",
    "Sign",
    "Relation#",
    "Identifier#",
    "Notes#",
    "Comments",
]);

/// The place of a column in its sheet: the position of the group in the schema, the number of the
/// column, and the position in the schema. The columns `Relation#` and `Identifier#` are a group,
/// so that `Identifier1` is before `Relation2`.
type Rank = (usize, u32, usize);

impl Schema {
    /// The position in the schema and the number of a column.
    fn find(&self, name: &str) -> Option<(usize, u32)> {
        let number = |column: &str| match column.strip_suffix('#') {
            Some(prefix) => number_of(name, prefix),
            None => (name == column).then_some(0),
        };
        let mut columns = self.0.iter().enumerate();
        columns.find_map(|(index, column)| Some((index, number(column)?)))
    }

    pub(crate) fn contains(&self, name: &str) -> bool {
        self.find(name).is_some()
    }

    /// The name under which the cells of a column are stored. A column without a number, such as
    /// `Notes`, is the same as the first one.
    pub(crate) fn canonical_name(&self, name: &str) -> String {
        // The specification uses both names of this column.
        if name == "Transition_ID" && self.contains("Transitions_ID") {
            return "Transitions_ID".to_owned();
        }
        match self.find(name) {
            Some((index, number)) => self.0[index].replace('#', &number.to_string()),
            None => name.to_owned(),
        }
    }

    fn rank(&self, name: &str) -> Rank {
        match self.find(name) {
            Some((index, number)) if self.0[index] == "Identifier#" => (index - 1, number, index),
            Some((index, number)) => (index, number, index),
            None => (usize::MAX, 0, 0),
        }
    }

    /// The given columns without duplicates, in the order in which they are written. Columns that
    /// are not a part of the format are at the end.
    pub(crate) fn sort<'a>(&self, names: impl Iterator<Item = &'a str>) -> Vec<&'a str> {
        let names: BTreeSet<&str> = names.collect();
        let ranked: BTreeSet<(Rank, &str)> = names
            .into_iter()
            .map(|name| (self.rank(name), name))
            .collect();
        ranked.into_iter().map(|(_, name)| name).collect()
    }

    /// The columns that are written even if they are empty.
    pub(crate) fn default_columns(&self) -> Vec<String> {
        let names = self.0.iter();
        names.map(|name| name.replace('#', "1")).collect()
    }
}

/// The number of a numbered column.
fn number_of(name: &str, prefix: &str) -> Option<u32> {
    let number = name.strip_prefix(prefix)?;
    match number {
        "" => Some(1),
        _ if number.bytes().all(|byte| byte.is_ascii_digit()) => {
            number.parse().ok().filter(|number| *number > 0)
        }
        _ => None,
    }
}

/// The cells of one row that are not empty, by the name of their column. The texts have no
/// whitespace around them.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub(crate) struct Cells(BTreeMap<String, String>);

impl Cells {
    pub(crate) fn get(&self, column: &str) -> Option<&str> {
        self.0.get(column).map(String::as_str)
    }

    /// Sets the text of a cell, or removes the cell when the text is empty. The column must be a
    /// canonical name.
    pub(crate) fn set(&mut self, column: &str, text: &str) {
        match text.trim() {
            "" => self.0.remove(column),
            text => self.0.insert(column.to_owned(), text.to_owned()),
        };
    }

    pub(crate) fn level(&self, column: &str) -> Option<u32> {
        self.get(column)?.parse().ok()
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.0
            .iter()
            .map(|(name, text)| (name.as_str(), text.as_str()))
    }

    /// The cells of a numbered column, by their numbers.
    pub(crate) fn numbered(&self, prefix: &str) -> Vec<(u32, &str)> {
        let numbers = self
            .iter()
            .map(|(name, text)| (number_of(name, prefix), text));
        let mut cells: Vec<_> = numbers
            .filter_map(|(number, text)| Some((number?, text)))
            .collect();
        cells.sort_unstable();
        cells
    }

    /// Sets the cells of the first number for which none of the columns has a text.
    pub(crate) fn add_numbered(&mut self, columns: &[(&str, &str)]) {
        let is_free = |number: &u32| {
            let mut names = columns
                .iter()
                .map(|(prefix, _)| format!("{prefix}{number}"));
            names.all(|name| !self.0.contains_key(&name))
        };
        if let Some(number) = (1..=u32::MAX).find(is_free) {
            for (prefix, text) in columns {
                self.set(&format!("{prefix}{number}"), text);
            }
        }
    }
}

/// A row of a sheet with a header.
pub(crate) trait SheetRow {
    const SCHEMA: &'static Schema;

    fn cells(&self) -> &Cells;

    /// The text of a cell as it is written to a file.
    fn cell_text(&self, column: &str) -> String;
}

/// The rows of a sheet as they are written, with the header.
pub(crate) fn to_table<T: SheetRow>(rows: &[T]) -> Vec<Vec<String>> {
    let defaults = T::SCHEMA.default_columns();
    let used = rows.iter().flat_map(|row| row.cells().iter());
    let used = used.map(|(name, _)| name);
    let columns = T::SCHEMA.sort(defaults.iter().map(String::as_str).chain(used));
    let header = columns.iter().map(|&name| name.to_owned()).collect();
    let to_texts = |row: &T| columns.iter().map(|name| row.cell_text(name)).collect();
    std::iter::once(header)
        .chain(rows.iter().map(to_texts))
        .collect()
}
