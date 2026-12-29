use crate::cells::Cells;

/// An annotation of a species, a transition or an interaction: a relation (*qualifier*) and an
/// identifier in an external database.
///
/// ```
/// use biodivine_lib_io_tabular_qual::Species;
///
/// let mut species = Species::new("A");
/// species.add_annotation("hasPart", "uniprot:Q04206");
/// let annotations = species.annotations();
/// assert_eq!(annotations[0].relation(), "hasPart");
/// assert_eq!(annotations[0].identifier(), "uniprot:Q04206");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Annotation<'a> {
    relation: &'a str,
    identifier: &'a str,
}

impl<'a> Annotation<'a> {
    /// The relation as it is written in the file, or the default of the sheet.
    pub fn relation(&self) -> &'a str {
        self.relation
    }

    /// The identifier, usually in the form `database:number`.
    pub fn identifier(&self) -> &'a str {
        self.identifier
    }
}

/// Joins the columns `Relation` and `Identifier` that have the same number.
pub(crate) fn annotations<'a>(cells: &'a Cells, default_relation: &'a str) -> Vec<Annotation<'a>> {
    let mut result = Vec::new();
    for (number, identifiers) in cells.numbered("Identifier") {
        let relation = cells.get(&format!("Relation{number}"));
        for identifier in identifiers.split(',').map(str::trim) {
            if !identifier.is_empty() {
                result.push(Annotation {
                    relation: relation.unwrap_or(default_relation),
                    identifier,
                });
            }
        }
    }
    result
}

/// Implements the methods that are the same for the rows of all sheets with a header.
macro_rules! impl_row {
    ($row:ident, $schema:ident, $default_relation:literal) => {
        impl crate::cells::SheetRow for $row {
            const SCHEMA: &'static crate::cells::Schema = &crate::cells::$schema;

            fn cells(&self) -> &crate::cells::Cells {
                &self.cells
            }

            fn cell_text(&self, column: &str) -> String {
                self.text_of(column)
            }
        }

        impl $row {
            /// The annotations, in the order of the columns `Relation1`, `Identifier1`,
            /// `Relation2` and so on. One cell can contain several identifiers with commas between
            /// them; each of them is one annotation.
            #[doc = concat!("The default relation is `", $default_relation, "`.")]
            pub fn annotations(&self) -> Vec<crate::Annotation<'_>> {
                crate::annotation::annotations(&self.cells, $default_relation)
            }

            /// Adds an annotation to the first free pair of columns. When the relation is empty,
            /// the annotation has the default relation.
            pub fn add_annotation(&mut self, relation: &str, identifier: &str) {
                self.cells
                    .add_numbered(&[("Relation", relation), ("Identifier", identifier)]);
            }

            /// The notes, in the order of the columns `Notes1`, `Notes2` and so on.
            pub fn notes(&self) -> impl Iterator<Item = &str> {
                self.cells
                    .numbered("Notes")
                    .into_iter()
                    .map(|(_, note)| note)
            }

            /// Adds a note to the first free column.
            pub fn add_note(&mut self, note: &str) {
                self.cells.add_numbered(&[("Notes", note)]);
            }

            /// The text in the column `Comments`.
            pub fn comments(&self) -> Option<&str> {
                self.cells.get("Comments")
            }

            /// Sets the text in the column `Comments`. An empty text removes it.
            pub fn set_comments(&mut self, comments: &str) {
                self.cells.set("Comments", comments);
            }

            /// The cells in columns that are not a part of the format, as pairs of the name of the
            /// column and the text, ordered by the name.
            pub fn other_cells(&self) -> impl Iterator<Item = (&str, &str)> {
                let schema = &crate::cells::$schema;
                self.cells.iter().filter(|(name, _)| !schema.contains(name))
            }

            /// Sets the text in a column that is not a part of the format. An empty text removes
            /// it.
            ///
            /// # Errors
            ///
            /// Returns [`ModelError::InvalidColumnName`] when the name is empty, or when it is a
            /// column of the format, which has its own method.
            ///
            /// [`ModelError::InvalidColumnName`]: crate::ModelError::InvalidColumnName
            pub fn set_other_cell(
                &mut self,
                column: &str,
                text: &str,
            ) -> Result<(), crate::ModelError> {
                let schema = &crate::cells::$schema;
                let name = schema.canonical_name(column.trim());
                if name.is_empty() || schema.contains(&name) {
                    return Err(crate::ModelError::InvalidColumnName { name });
                }
                self.cells.set(&name, text);
                Ok(())
            }
        }
    };
}
pub(crate) use impl_row;
