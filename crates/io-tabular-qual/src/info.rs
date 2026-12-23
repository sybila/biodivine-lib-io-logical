use crate::cells::{Cells, MODEL};
use crate::error::ModelError;

/// The content of the sheet *Model*: information about the model as a whole.
///
/// Every row of the sheet is a field with a name and a text. The format defines these fields:
///
/// | field | meaning |
/// | --- | --- |
/// | `Model_ID`, `Name` | the id and the name of the model |
/// | `Model_source` | links to the model |
/// | `Publication` | publications that describe the model |
/// | `Origin_publication`, `Origin_model` | the publications and models that it is based on |
/// | `Taxon`, `Biological_process` | what the model describes |
/// | `Created`, `Modified` | dates in the format of ISO 8601 |
/// | `Creator1`, `Creator2`, … | authors of the model |
/// | `Contributor1`, `Contributor2`, … | authors of the file |
/// | `Version` | the version of the model |
/// | `Notes1`, `Notes2`, … | notes |
/// | `Comments` | comments about the file |
///
/// A field that refers to other resources can contain several of them, with commas between them.
///
/// ```
/// use biodivine_lib_io_tabular_qual::ModelInfo;
///
/// let mut info = ModelInfo::new();
/// info.set_field("Model_ID", "Faure2006").expect("valid");
/// info.set_field("Taxon", "taxonomy:40674").expect("valid");
/// info.add_creator("Fauré, Adrien");
/// assert_eq!(info.id(), Some("Faure2006"));
/// let fields: Vec<_> = info.fields().map(|(name, _)| name).collect();
/// assert_eq!(fields, ["Model_ID", "Taxon", "Creator1"]);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct ModelInfo {
    pub(crate) cells: Cells,
}

impl ModelInfo {
    /// Creates the information without any fields.
    pub fn new() -> Self {
        Self::default()
    }

    /// The text of a field, if it is not empty.
    pub fn field(&self, name: &str) -> Option<&str> {
        self.cells.get(&MODEL.canonical_name(name.trim()))
    }

    /// Sets the text of a field. An empty text removes the field. The name can also be one that
    /// the format does not define.
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::InvalidColumnName`] when the name is empty.
    pub fn set_field(&mut self, name: &str, text: &str) -> Result<(), ModelError> {
        let name = MODEL.canonical_name(name.trim());
        if name.is_empty() {
            return Err(ModelError::InvalidColumnName { name });
        }
        self.cells.set(&name, text);
        Ok(())
    }

    /// The names and texts of all fields that are not empty. They have the order of the table
    /// above, and fields that the format does not define are at the end.
    pub fn fields(&self) -> impl Iterator<Item = (&str, &str)> {
        let names = MODEL.sort(self.cells.iter().map(|(name, _)| name));
        names
            .into_iter()
            .filter_map(|name| Some((name, self.cells.get(name)?)))
    }

    /// The fields that the format does not define.
    pub fn other_fields(&self) -> impl Iterator<Item = (&str, &str)> {
        self.fields().filter(|(name, _)| !MODEL.contains(name))
    }

    /// The field `Model_ID`.
    pub fn id(&self) -> Option<&str> {
        self.cells.get("Model_ID")
    }

    /// The field `Name`.
    pub fn name(&self) -> Option<&str> {
        self.cells.get("Name")
    }

    /// The authors of the model, each in the form `family name, given name, "organization", email`.
    pub fn creators(&self) -> impl Iterator<Item = &str> {
        let creators = self.cells.numbered("Creator").into_iter();
        creators.map(|(_, creator)| creator)
    }

    /// Adds an author of the model to the first free field.
    pub fn add_creator(&mut self, creator: &str) {
        self.cells.add_numbered(&[("Creator", creator)]);
    }

    /// The authors of the file, in the same form as [`ModelInfo::creators`].
    pub fn contributors(&self) -> impl Iterator<Item = &str> {
        let contributors = self.cells.numbered("Contributor").into_iter();
        contributors.map(|(_, contributor)| contributor)
    }

    /// Adds an author of the file to the first free field.
    pub fn add_contributor(&mut self, contributor: &str) {
        self.cells.add_numbered(&[("Contributor", contributor)]);
    }

    /// The notes about the model.
    pub fn notes(&self) -> impl Iterator<Item = &str> {
        self.cells
            .numbered("Notes")
            .into_iter()
            .map(|(_, note)| note)
    }

    /// Adds a note to the first free field.
    pub fn add_note(&mut self, note: &str) {
        self.cells.add_numbered(&[("Notes", note)]);
    }
}
