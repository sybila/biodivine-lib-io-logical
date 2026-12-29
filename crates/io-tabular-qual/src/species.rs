use crate::annotation::impl_row;
use crate::cells::Cells;
use std::fmt::{self, Display};

/// The role of a [`Species`] in the model, in the column `Type`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SpeciesType {
    /// The species is only controlled from the outside of the model.
    Input,
    /// The species is neither an input nor an output.
    Internal,
    /// The species is observed from the outside of the model.
    Output,
}

impl SpeciesType {
    /// The letter case is ignored, as in other tools.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        match text.to_ascii_lowercase().as_str() {
            "input" => Some(SpeciesType::Input),
            "internal" => Some(SpeciesType::Internal),
            "output" => Some(SpeciesType::Output),
            _ => None,
        }
    }
}

impl Display for SpeciesType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            SpeciesType::Input => "Input",
            SpeciesType::Internal => "Internal",
            SpeciesType::Output => "Output",
        })
    }
}

/// Reads a value of the column `Constant`.
pub(crate) fn parse_bool(text: &str) -> Option<bool> {
    match text.to_ascii_lowercase().as_str() {
        "true" | "t" | "yes" | "y" | "1" => Some(true),
        "false" | "f" | "no" | "n" | "0" => Some(false),
        _ => None,
    }
}

/// One row of the sheet *Species*: a variable of the model.
///
/// A species has an id, a name, or both. All methods that set a text remove the whitespace around
/// it, and an empty text removes the cell.
///
/// ```
/// use biodivine_lib_io_tabular_qual::{Species, SpeciesType};
///
/// let mut species = Species::new("NFKB1");
/// species.set_name("NF-kB protein p50 subunit");
/// species.set_species_type(Some(SpeciesType::Internal));
/// species.set_max_level(Some(2));
/// assert_eq!(species.id(), Some("NFKB1"));
/// assert_eq!(species.max_level(), Some(2));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Species {
    pub(crate) cells: Cells,
}

impl Species {
    /// Creates a species with the given id.
    ///
    /// The format says that an id should be a letter or `_`, followed by letters, digits and `_`
    /// (ASCII only). This is not checked, because existing files have other ids too. A file with
    /// such an id has the warning `invalid-identifier`.
    pub fn new(id: &str) -> Self {
        let mut cells = Cells::default();
        cells.set("Species_ID", id);
        Self { cells }
    }

    /// The text in the column `Species_ID`.
    pub fn id(&self) -> Option<&str> {
        self.cells.get("Species_ID")
    }

    /// Sets the text in the column `Species_ID`.
    pub fn set_id(&mut self, id: &str) {
        self.cells.set("Species_ID", id);
    }

    /// The text in the column `Name`.
    pub fn name(&self) -> Option<&str> {
        self.cells.get("Name")
    }

    /// Sets the text in the column `Name`.
    pub fn set_name(&mut self, name: &str) {
        self.cells.set("Name", name);
    }

    /// The text in the column `Compartment`.
    pub fn compartment(&self) -> Option<&str> {
        self.cells.get("Compartment")
    }

    /// Sets the text in the column `Compartment`.
    pub fn set_compartment(&mut self, compartment: &str) {
        self.cells.set("Compartment", compartment);
    }

    /// The value in the column `Type`. It is `None` when the cell is empty, or when it has an
    /// unknown value.
    pub fn species_type(&self) -> Option<SpeciesType> {
        SpeciesType::parse(self.cells.get("Type")?)
    }

    /// Sets the value in the column `Type`.
    pub fn set_species_type(&mut self, species_type: Option<SpeciesType>) {
        let text = species_type.map(|value| value.to_string());
        self.cells.set("Type", &text.unwrap_or_default());
    }

    /// The value in the column `Constant`. It is `None` when the cell is empty, or when it has an
    /// unknown value.
    pub fn constant(&self) -> Option<bool> {
        parse_bool(self.cells.get("Constant")?)
    }

    /// Sets the value in the column `Constant`.
    pub fn set_constant(&mut self, constant: Option<bool>) {
        let text = match constant {
            Some(true) => "True",
            Some(false) => "False",
            None => "",
        };
        self.cells.set("Constant", text);
    }

    /// The level in the column `InitialLevel`.
    pub fn initial_level(&self) -> Option<u32> {
        self.cells.level("InitialLevel")
    }

    /// Sets the level in the column `InitialLevel`.
    pub fn set_initial_level(&mut self, level: Option<u32>) {
        let text = level.map(|level| level.to_string());
        self.cells.set("InitialLevel", &text.unwrap_or_default());
    }

    /// The level in the column `MaxLevel`.
    pub fn max_level(&self) -> Option<u32> {
        self.cells.level("MaxLevel")
    }

    /// Sets the level in the column `MaxLevel`.
    pub fn set_max_level(&mut self, level: Option<u32>) {
        let text = level.map(|level| level.to_string());
        self.cells.set("MaxLevel", &text.unwrap_or_default());
    }

    fn text_of(&self, column: &str) -> String {
        self.cells.get(column).unwrap_or_default().to_owned()
    }
}

impl_row!(Species, SPECIES, "is");
