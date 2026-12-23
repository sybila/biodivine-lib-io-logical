use crate::cells::to_table;
use crate::csv::{strip_extension, write_marker, write_rows};
use crate::error::{ModelError, ReadError, WriteError};
use crate::index::SpeciesIndex;
use crate::info::ModelInfo;
use crate::interaction::Interaction;
use crate::other_sheet::{OtherSheet, SheetKind};
use crate::rule::references;
use crate::species::Species;
use crate::transition::{Transition, UpdateFunction};
use biodivine_lib_io_core::{ParseError, Parsed};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Display};
use std::path::Path;
use std::str::FromStr;

/// The content of a TabularQual model: the species, the transitions, the interactions, and
/// information about the model.
///
/// A model is stored in several CSV files or in an Excel workbook, so there are several ways to
/// read and write it:
///
/// | form | read | write |
/// | --- | --- | --- |
/// | a directory with CSV files | [`read_path`] | [`write_path`] |
/// | the names and texts of CSV files | [`read_parts`] | [`write_parts`] |
/// | one text with all sheets | [`parse`], [`FromStr`] | [`Display`] |
/// | an Excel workbook (feature `xlsx`) | `read_workbook_path`, `read_workbook_bytes` | `write_workbook_path`, `write_workbook_bytes` |
///
/// All of them always give the same model. See the [documentation of the crate](crate) for a
/// description of the one text with all sheets.
///
/// The rules, the targets and the sources always refer to species of the model. The methods that
/// change a model return an error when this would not hold anymore.
///
/// # Example
///
/// This example creates a model and writes it.
///
/// ```
/// use biodivine_lib_io_core::parse_expression;
/// use biodivine_lib_io_tabular_qual::{Species, TabularQualModel, Transition, dialect};
///
/// let mut model = TabularQualModel::new();
/// model.add_species(Species::new("A")).expect("valid");
/// model.add_species(Species::new("B")).expect("valid");
///
/// let rule = parse_expression(dialect(), "!B").expect("valid").into_value();
/// let transition = Transition::new("A", rule).expect("valid");
/// model.add_transition(transition).expect("both species are in the model");
///
/// let parts = model.write_parts();
/// assert_eq!(parts[0].0, "Species.csv");
/// assert_eq!(parts[1].0, "Transitions.csv");
/// assert!(parts[1].1.ends_with(",,A,,!B,,,,\n"));
/// ```
///
/// [`parse`]: TabularQualModel::parse
/// [`read_parts`]: TabularQualModel::read_parts
/// [`write_parts`]: TabularQualModel::write_parts
/// [`read_path`]: TabularQualModel::read_path
/// [`write_path`]: TabularQualModel::write_path
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct TabularQualModel {
    pub(crate) info: ModelInfo,
    pub(crate) species: Vec<Species>,
    pub(crate) transitions: Vec<Transition>,
    pub(crate) interactions: Vec<Interaction>,
    pub(crate) other_sheets: Vec<OtherSheet>,
    pub(crate) index: SpeciesIndex,
}

impl TabularQualModel {
    /// Creates an empty model.
    pub fn new() -> Self {
        Self::default()
    }

    /// Reads a model from one text with all sheets.
    ///
    /// The result contains the warnings; use [`FromStr`] when they are not needed.
    ///
    /// # Errors
    ///
    /// Returns a [`ParseError`] with the problems of all sheets.
    pub fn parse(input: &str) -> Result<Parsed<Self>, ParseError> {
        crate::parser::parse(input)
    }

    /// Reads a model from the names and texts of CSV files.
    ///
    /// The name of a file is `<Sheet>.csv` or `<prefix>_<Sheet>.csv`, for example
    /// `Toy_Species.csv`. The letter case is ignored. Files with other names are read as
    /// [`TabularQualModel::other_sheets`]. The position of a problem refers to one of the files,
    /// and the message contains the name of the sheet.
    ///
    /// # Errors
    ///
    /// Returns a [`ParseError`] with the problems of all files.
    ///
    /// # Example
    ///
    /// ```
    /// use biodivine_lib_io_tabular_qual::TabularQualModel;
    ///
    /// let parts = [
    ///     ("Toy_Species.csv", "Species_ID,Name\nA,Protein A\n"),
    ///     ("Toy_Transitions.csv", "Target,Rule\nA,\"!\"\"Protein A\"\"\"\n"),
    /// ];
    /// let model = TabularQualModel::read_parts(parts).expect("valid").into_value();
    /// assert_eq!(model.species().len(), 1);
    /// ```
    pub fn read_parts(
        parts: impl IntoIterator<Item = (impl AsRef<str>, impl AsRef<str>)>,
    ) -> Result<Parsed<Self>, ParseError> {
        crate::parser::read_parts(parts)
    }

    /// Reads all files with the extension `.csv` in a directory. See
    /// [`TabularQualModel::read_parts`] for the names of the files.
    ///
    /// # Errors
    ///
    /// - [`ReadError::Io`] when the directory or one of the files cannot be read;
    /// - [`ReadError::Parse`] when the files do not contain a valid model.
    pub fn read_path(directory: impl AsRef<Path>) -> Result<Parsed<Self>, ReadError> {
        let mut parts = Vec::new();
        for entry in std::fs::read_dir(directory)? {
            let path = entry?.path();
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            if strip_extension(&name).is_some() && path.is_file() {
                let text = std::fs::read_to_string(&path).map_err(|error| {
                    std::io::Error::new(error.kind(), format!("{}: {error}", path.display()))
                })?;
                parts.push((name.into_owned(), text));
            }
        }
        // The order in a directory depends on the file system.
        parts.sort_unstable();
        Ok(Self::read_parts(parts)?)
    }

    /// The names and texts of the CSV files for this model. The sheets *Model* and *Interactions*
    /// are only included when they are not empty.
    pub fn write_parts(&self) -> Vec<(String, String)> {
        let to_part =
            |(name, rows): (&str, Vec<Vec<String>>)| (format!("{name}.csv"), write_rows(&rows));
        self.tables().into_iter().map(to_part).collect()
    }

    /// Writes the CSV files into a directory, which is created when it does not exist. The files
    /// have the names from [`TabularQualModel::write_parts`]. Files with other names stay in the
    /// directory, so it should not contain a different model.
    ///
    /// # Errors
    ///
    /// Returns [`WriteError::Io`] when the directory or one of the files cannot be written.
    pub fn write_path(&self, directory: impl AsRef<Path>) -> Result<(), WriteError> {
        let directory = directory.as_ref();
        std::fs::create_dir_all(directory)?;
        for (file_name, text) in self.write_parts() {
            std::fs::write(directory.join(file_name), text)?;
        }
        Ok(())
    }

    /// The names of the sheets and the texts of their cells, as they are written.
    pub(crate) fn tables(&self) -> Vec<(&str, Vec<Vec<String>>)> {
        let mut tables = Vec::new();
        let fields = self.info.fields();
        let info: Vec<Vec<String>> = fields
            .map(|(name, text)| vec![name.to_owned(), text.to_owned()])
            .collect();
        if !info.is_empty() {
            tables.push((SheetKind::Model.name(), info));
        }
        tables.push((SheetKind::Species.name(), to_table(&self.species)));
        tables.push((SheetKind::Transitions.name(), to_table(&self.transitions)));
        if !self.interactions.is_empty() {
            tables.push((SheetKind::Interactions.name(), to_table(&self.interactions)));
        }
        let others = self.other_sheets.iter();
        tables.extend(others.map(|sheet| (sheet.name(), sheet.rows().to_vec())));
        tables
    }

    /// The information about the model.
    pub fn info(&self) -> &ModelInfo {
        &self.info
    }

    /// The information about the model, to change it.
    pub fn info_mut(&mut self) -> &mut ModelInfo {
        &mut self.info
    }

    /// The species, in the order of the file.
    pub fn species(&self) -> &[Species] {
        &self.species
    }

    /// The transitions, in the order of the file.
    pub fn transitions(&self) -> &[Transition] {
        &self.transitions
    }

    /// The interactions, in the order of the file.
    pub fn interactions(&self) -> &[Interaction] {
        &self.interactions
    }

    /// The sheets that are not a part of the format.
    pub fn other_sheets(&self) -> &[OtherSheet] {
        &self.other_sheets
    }

    /// The species that a name in a rule, a target or a source means.
    ///
    /// This is the species with this id, or else the first species with this name. When several
    /// species have the name `A`, then `A_1` means the second one, `A_2` the third one, and so on.
    ///
    /// ```
    /// use biodivine_lib_io_tabular_qual::{Species, TabularQualModel};
    ///
    /// let mut model = TabularQualModel::new();
    /// let mut species = Species::new("s1");
    /// species.set_name("Protein A");
    /// model.add_species(species).expect("valid");
    /// assert_eq!(model.find_species("s1"), model.find_species("Protein A"));
    /// assert_eq!(model.find_species("s2"), None);
    /// ```
    pub fn find_species(&self, reference: &str) -> Option<&Species> {
        Some(&self.species[self.index.find(reference)?])
    }

    /// The update functions, in the order of the first transition for each target.
    pub fn update_functions(&self) -> impl Iterator<Item = UpdateFunction<'_>> {
        let mut functions: Vec<UpdateFunction<'_>> = Vec::new();
        let mut positions = BTreeMap::new();
        for transition in &self.transitions {
            let Some(target) = self.index.find(transition.target()) else {
                continue;
            };
            let position = *positions.entry(target).or_insert(functions.len());
            if position == functions.len() {
                functions.push(UpdateFunction {
                    target: &self.species[target],
                    terms: Vec::new(),
                });
            }
            functions[position].terms.push(transition);
        }
        functions.into_iter().map(|mut function| {
            let key = |term: &&Transition| std::cmp::Reverse(term.level());
            function.terms.sort_by_key(key);
            function
        })
    }

    /// The species without an update function. Their level never changes, unless a tool treats
    /// them as inputs. The column [`Species::constant`] is not used here.
    pub fn constants(&self) -> impl Iterator<Item = &Species> {
        let targets = self.transitions.iter().map(Transition::target);
        let targets: BTreeSet<usize> = targets.filter_map(|name| self.index.find(name)).collect();
        let species = self.species.iter().enumerate();
        species.filter_map(move |(index, species)| (!targets.contains(&index)).then_some(species))
    }

    /// Adds a species to the end of the list.
    ///
    /// # Errors
    ///
    /// - [`ModelError::MissingIdentifier`] when the species has neither an id nor a name;
    /// - [`ModelError::DuplicateIdentifier`] when there is a species with the same id;
    /// - [`ModelError::SpeciesInUse`] when a name that the model uses would mean the new species. For
    ///   example, the name of another species is the id of the new one.
    pub fn add_species(&mut self, species: Species) -> Result<(), ModelError> {
        let names = [species.id(), species.name()].into_iter().flatten();
        if names.filter_map(|name| self.index.find(name)).count() == 0 {
            return self.push_species(species);
        }
        self.species.push(species);
        self.rebuild_index(Some).inspect_err(|_| {
            self.species.pop();
        })
    }

    /// Adds a species without a check that all names still have the same meaning.
    pub(crate) fn push_species(&mut self, species: Species) -> Result<(), ModelError> {
        self.index.add(&species, self.species.len())?;
        self.species.push(species);
        Ok(())
    }

    /// Replaces the species at a position of [`TabularQualModel::species`], and returns the old
    /// one.
    ///
    /// This is the way to change a species: clone it, change the copy, and set it.
    ///
    /// # Errors
    ///
    /// The same as for [`TabularQualModel::add_species`], and also:
    ///
    /// - [`ModelError::InvalidIndex`] when there is no such position;
    /// - [`ModelError::SpeciesInUse`] when the new species has a different id or name, and the
    ///   model still uses the old one.
    pub fn set_species(&mut self, index: usize, species: Species) -> Result<Species, ModelError> {
        check_index(index, &self.species)?;
        let old = std::mem::replace(&mut self.species[index], species);
        let new = &self.species[index];
        if (new.id(), new.name()) == (old.id(), old.name()) {
            return Ok(old);
        }
        match self.rebuild_index(Some) {
            Ok(()) => Ok(old),
            Err(error) => {
                self.species[index] = old;
                Err(error)
            }
        }
    }

    /// Removes the species at a position of [`TabularQualModel::species`].
    ///
    /// # Errors
    ///
    /// - [`ModelError::InvalidIndex`] when there is no such position;
    /// - [`ModelError::SpeciesInUse`] when the model still refers to the species.
    pub fn remove_species(&mut self, index: usize) -> Result<Species, ModelError> {
        check_index(index, &self.species)?;
        let old = self.species.remove(index);
        let new_position = |position: usize| match position.cmp(&index) {
            Ordering::Less => Some(position),
            Ordering::Equal => None,
            Ordering::Greater => Some(position - 1),
        };
        match self.rebuild_index(new_position) {
            Ok(()) => Ok(old),
            Err(error) => {
                self.species.insert(index, old);
                Err(error)
            }
        }
    }

    /// Builds the index for a changed list of species. Returns an error, and keeps the old index,
    /// when a name in the model would not mean the same species as before. The argument gives the
    /// new position of a species for its old position.
    fn rebuild_index(
        &mut self,
        new_position: impl Fn(usize) -> Option<usize>,
    ) -> Result<(), ModelError> {
        let index = SpeciesIndex::build(&self.species)?;
        let mut used: Vec<(&str, _)> = Vec::new();
        for transition in &self.transitions {
            references(&transition.rule, &mut used);
        }
        let targets = self.transitions.iter().map(Transition::target);
        let ends = self.interactions.iter();
        let ends = ends.flat_map(|interaction| [interaction.source(), interaction.target()]);
        let mut names = used
            .into_iter()
            .map(|(name, _)| name)
            .chain(targets)
            .chain(ends);
        let is_changed = |name: &&str| {
            let expected = self.index.find(name).and_then(&new_position);
            expected.is_none() || index.find(name) != expected
        };
        if let Some(name) = names.find(is_changed) {
            let name = name.to_owned();
            return Err(ModelError::SpeciesInUse { name });
        }
        self.index = index;
        Ok(())
    }

    /// Adds a transition to the end of the list.
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::UnknownSpecies`] when the target or a name in the rule is not a species
    /// of the model.
    pub fn add_transition(&mut self, transition: Transition) -> Result<(), ModelError> {
        self.check_reference(transition.target())?;
        let mut used = Vec::new();
        references(&transition.rule, &mut used);
        for (name, _) in used {
            self.check_reference(name)?;
        }
        self.transitions.push(transition);
        Ok(())
    }

    /// Replaces the transition at a position of [`TabularQualModel::transitions`], and returns the
    /// old one.
    ///
    /// # Errors
    ///
    /// The same as for [`TabularQualModel::add_transition`], and [`ModelError::InvalidIndex`] when
    /// there is no such position.
    pub fn set_transition(
        &mut self,
        index: usize,
        transition: Transition,
    ) -> Result<Transition, ModelError> {
        check_index(index, &self.transitions)?;
        self.add_transition(transition)?;
        // This moves the new transition, which is the last one, to the place of the old one.
        Ok(self.transitions.swap_remove(index))
    }

    /// Removes the transition at a position of [`TabularQualModel::transitions`]. Returns `None`
    /// when there is no such position.
    pub fn remove_transition(&mut self, index: usize) -> Option<Transition> {
        check_index(index, &self.transitions).ok()?;
        Some(self.transitions.remove(index))
    }

    pub(crate) fn check_reference(&self, name: &str) -> Result<(), ModelError> {
        match self.index.find(name) {
            Some(_) => Ok(()),
            None => Err(ModelError::UnknownSpecies {
                name: name.to_owned(),
            }),
        }
    }

    /// Adds an interaction to the end of the list.
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::UnknownSpecies`] when the source or the target is not a species of the
    /// model.
    pub fn add_interaction(&mut self, interaction: Interaction) -> Result<(), ModelError> {
        self.check_reference(interaction.source())?;
        self.check_reference(interaction.target())?;
        self.interactions.push(interaction);
        Ok(())
    }

    /// Replaces the interaction at a position of [`TabularQualModel::interactions`], and returns
    /// the old one.
    ///
    /// # Errors
    ///
    /// The same as for [`TabularQualModel::add_interaction`], and [`ModelError::InvalidIndex`]
    /// when there is no such position.
    pub fn set_interaction(
        &mut self,
        index: usize,
        interaction: Interaction,
    ) -> Result<Interaction, ModelError> {
        check_index(index, &self.interactions)?;
        self.add_interaction(interaction)?;
        // This moves the new interaction, which is the last one, to the place of the old one.
        Ok(self.interactions.swap_remove(index))
    }

    /// Removes the interaction at a position of [`TabularQualModel::interactions`]. Returns `None`
    /// when there is no such position.
    pub fn remove_interaction(&mut self, index: usize) -> Option<Interaction> {
        check_index(index, &self.interactions).ok()?;
        Some(self.interactions.remove(index))
    }

    /// Adds a sheet that is not a part of the format.
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::DuplicateSheet`] when there is a sheet with the same name. The letter
    /// case is ignored, as in Excel and in some file systems.
    pub fn add_other_sheet(&mut self, sheet: OtherSheet) -> Result<(), ModelError> {
        let name = sheet.name().to_lowercase();
        let mut names = self
            .other_sheets
            .iter()
            .map(|sheet| sheet.name().to_lowercase());
        if names.any(|other| other == name) {
            return Err(ModelError::DuplicateSheet {
                name: sheet.name().to_owned(),
            });
        }
        self.insert_other_sheet(sheet);
        Ok(())
    }

    /// The files of a model have no order, so the sheets are sorted by their names.
    pub(crate) fn insert_other_sheet(&mut self, sheet: OtherSheet) {
        let is_before = |other: &OtherSheet| other.name() < sheet.name();
        let index = self.other_sheets.partition_point(is_before);
        self.other_sheets.insert(index, sheet);
    }

    /// Removes the sheet at a position of [`TabularQualModel::other_sheets`]. Returns `None` when
    /// there is no such position.
    pub fn remove_other_sheet(&mut self, index: usize) -> Option<OtherSheet> {
        check_index(index, &self.other_sheets).ok()?;
        Some(self.other_sheets.remove(index))
    }
}

fn check_index<T>(index: usize, rows: &[T]) -> Result<(), ModelError> {
    let count = rows.len();
    if index < count {
        Ok(())
    } else {
        Err(ModelError::InvalidIndex { index, count })
    }
}

impl Display for TabularQualModel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (index, (file_name, text)) in self.write_parts().into_iter().enumerate() {
            if index > 0 {
                writeln!(f)?;
            }
            write!(f, "{}{text}", write_marker(&file_name))?;
        }
        Ok(())
    }
}

impl FromStr for TabularQualModel {
    type Err = ParseError;

    /// Reads a model and ignores the warnings. See [`TabularQualModel::parse`].
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Ok(Self::parse(s)?.into_value())
    }
}
