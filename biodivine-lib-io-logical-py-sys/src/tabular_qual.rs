//! The TabularQual format: [`PyTabularQualModel`] and the rows of its sheets.

use crate::conversion::{PyConversion, PyConversionOptions, convert_from, convert_to};
use crate::convert::{expression, repr, text_pairs, texts, wrap_all};
use crate::diagnostics::{PyParsed, parsed};
use crate::errors::{at_index, model_error, parse_error};
use crate::logical::PyLogicalModel;
use crate::macros::{class, enumeration};
use biodivine_lib_io_logical::tabular_qual::{from_logical, to_logical};
use biodivine_lib_io_tabular_qual::{
    Interaction, ModelError, ModelInfo, OtherSheet, Parsed, ReadError, Sign, Species, SpeciesType,
    TabularQualModel, Transition, WorkbookOptions, WriteError, dialect,
};
use pyo3::exceptions::PyIndexError;
use pyo3::prelude::*;
use std::path::PathBuf;

/// An invalid position is an `IndexError`, as for the lists of the other formats.
fn edit_error(error: ModelError) -> PyErr {
    match error {
        ModelError::InvalidIndex { .. } => PyIndexError::new_err(error.to_string()),
        other => model_error(other),
    }
}

fn write_error(error: WriteError) -> PyErr {
    match error {
        WriteError::Io(error) => error.into(),
        other => model_error(other),
    }
}

fn read(result: Result<Parsed<TabularQualModel>, ReadError>) -> PyResult<PyParsed> {
    match result {
        Ok(model) => parsed::<_, PyTabularQualModel>(Ok(model)),
        Err(ReadError::Io(error)) => Err(error.into()),
        Err(ReadError::Parse(error)) => Err(parse_error(error)),
        Err(other) => Err(model_error(other)),
    }
}

fn workbook_options(max_unpacked_bytes: Option<usize>) -> WorkbookOptions {
    let options = WorkbookOptions::default();
    match max_unpacked_bytes {
        Some(bytes) => options.with_max_unpacked_bytes(bytes),
        None => options,
    }
}

/// Defines the class of a row in the same way as `class`, and adds the properties and methods that
/// all rows have.
macro_rules! row_class {
    (
        $(#[$meta:meta])* mutable $name:literal, $class:ident($rust:ty);
        repr |$it:ident| $repr:expr;
        properties { $($properties:tt)* }
        $($methods:tt)*
    ) => {
        class! {
            $(#[$meta])* mutable $name, $class($rust);
            repr |$it| $repr;
            properties {
                $($properties)*
                /// The annotations, as pairs of a relation and an identifier.
                annotations: Vec<(String, String)> = |row| {
                    text_pairs(row.annotations().iter().map(|it| (it.relation(), it.identifier())))
                };
                notes: Vec<String> = |row| texts(row.notes());
                /// The text in the column `Comments`, or `None`.
                comments: Option<&str>;
                /// The cells in columns that are not a part of the format, as pairs of the name of
                /// the column and the text.
                other_cells: Vec<(String, String)> = |row| text_pairs(row.other_cells());
            }
            $($methods)*

            /// Adds an annotation. When the relation is empty, it has the default relation.
            fn add_annotation(&mut self, relation: &str, identifier: &str) {
                self.inner.add_annotation(relation, identifier);
            }

            fn add_note(&mut self, note: &str) {
                self.inner.add_note(note);
            }

            /// Sets the text in the column `Comments`. An empty text removes it.
            fn set_comments(&mut self, comments: &str) {
                self.inner.set_comments(comments);
            }

            /// Sets the text in a column that is not a part of the format. An empty text removes
            /// it.
            fn set_other_cell(&mut self, column: &str, text: &str) -> PyResult<()> {
                self.inner.set_other_cell(column, text).map_err(edit_error)
            }
        }
    };
}

enumeration! {
    /// The role of a species in the model.
    "TabularQualSpeciesType", PyTabularQualSpeciesType(SpeciesType) {
        /// The species has no regulators.
        Input,
        /// The species is neither an input nor an output.
        Internal,
        /// The species does not regulate other ones.
        Output,
    }
}

row_class! {
    /// A row of the sheet *Species*.
    mutable "TabularQualSpecies", PyTabularQualSpecies(Species);
    repr |it| repr("TabularQualSpecies", it.id().or(it.name()).unwrap_or_default());
    properties {
        id: Option<&str>;
        name: Option<&str>;
        compartment: Option<&str>;
        /// The value in the column `Type`, or `None` when it is missing or not valid.
        species_type: Option<PyTabularQualSpeciesType> = |it| it.species_type().map(Into::into);
        /// The value in the column `Constant`, or `None` when it is missing or not valid.
        constant: Option<bool>;
        initial_level: Option<u32>;
        max_level: Option<u32>;
    }

    #[new]
    fn new(id: &str) -> Self {
        Species::new(id).into()
    }

    fn set_id(&mut self, id: &str) {
        self.inner.set_id(id);
    }

    fn set_name(&mut self, name: &str) {
        self.inner.set_name(name);
    }

    fn set_compartment(&mut self, compartment: &str) {
        self.inner.set_compartment(compartment);
    }

    fn set_species_type(&mut self, species_type: Option<PyTabularQualSpeciesType>) {
        self.inner.set_species_type(species_type.map(Into::into));
    }

    fn set_constant(&mut self, constant: Option<bool>) {
        self.inner.set_constant(constant);
    }

    fn set_initial_level(&mut self, level: Option<u32>) {
        self.inner.set_initial_level(level);
    }

    fn set_max_level(&mut self, level: Option<u32>) {
        self.inner.set_max_level(level);
    }
}

row_class! {
    /// A row of the sheet *Transitions*: a rule that sets the level of a species.
    mutable "TabularQualTransition", PyTabularQualTransition(Transition);
    repr |it| {
        let rule = dialect().print_expression(it.rule());
        format!("TabularQualTransition({:?}, {rule:?})", it.target())
    };
    properties {
        /// The text in the column `Transitions_ID`, or `None`.
        id: Option<&str>;
        name: Option<&str>;
        /// The id or the name of the species that the transition updates.
        target: &str;
        /// The level that the target gets when the rule holds.
        level: u32;
        /// The rule as a text.
        rule: String = |it| dialect().print_expression(it.rule());
    }

    /// Creates a transition with level 1. The target is the id or the name of a species.
    #[new]
    fn new(target: &str, rule: &str) -> PyResult<Self> {
        let transition = Transition::new(target, expression(dialect(), rule)?);
        Ok(transition.map_err(edit_error)?.into())
    }

    fn set_id(&mut self, id: &str) {
        self.inner.set_id(id);
    }

    fn set_name(&mut self, name: &str) {
        self.inner.set_name(name);
    }

    fn set_level(&mut self, level: u32) {
        self.inner.set_level(level);
    }

    fn set_rule(&mut self, rule: &str) -> PyResult<()> {
        let rule = expression(dialect(), rule)?;
        self.inner.set_rule(rule).map_err(edit_error)
    }
}

enumeration! {
    /// The effect of an interaction.
    "TabularQualSign", PyTabularQualSign(Sign) {
        /// The source activates the target.
        Positive,
        /// The source inhibits the target.
        Negative,
        /// The source has both effects.
        Dual,
        /// The effect is not known.
        Unknown,
    }
}

row_class! {
    /// A row of the sheet *Interactions*: an influence of one species on another one.
    mutable "TabularQualInteraction", PyTabularQualInteraction(Interaction);
    repr |it| format!("TabularQualInteraction({:?}, {:?})", it.source(), it.target());
    properties {
        source: &str;
        target: &str;
        /// The value in the column `Sign`, or `None` when it is missing or not valid.
        sign: Option<PyTabularQualSign> = |it| it.sign().map(Into::into);
    }

    /// Creates an interaction. Both arguments are ids or names of species.
    #[new]
    fn new(source: &str, target: &str) -> Self {
        Interaction::new(source, target).into()
    }

    fn set_sign(&mut self, sign: Option<PyTabularQualSign>) {
        self.inner.set_sign(sign.map(Into::into));
    }
}

class! {
    /// The sheet *Model*: the name, the authors and other information about the model.
    mutable "TabularQualInfo", PyTabularQualInfo(ModelInfo);
    repr |it| format!("TabularQualInfo(fields={})", it.fields().count());
    properties {
        /// The names and texts of all fields that are not empty.
        fields: Vec<(String, String)> = |it| text_pairs(it.fields());
        /// The fields that the format does not define.
        other_fields: Vec<(String, String)> = |it| text_pairs(it.other_fields());
        id: Option<&str>;
        name: Option<&str>;
        /// The authors of the model.
        creators: Vec<String> = |it| texts(it.creators());
        /// The authors of the file.
        contributors: Vec<String> = |it| texts(it.contributors());
        notes: Vec<String> = |it| texts(it.notes());
    }

    #[new]
    fn new() -> Self {
        ModelInfo::new().into()
    }

    /// The text of a field, or `None`.
    fn field(&self, name: &str) -> Option<&str> {
        self.inner.field(name)
    }

    /// Sets the text of a field. An empty text removes the field.
    fn set_field(&mut self, name: &str, text: &str) -> PyResult<()> {
        self.inner.set_field(name, text).map_err(edit_error)
    }

    fn add_creator(&mut self, creator: &str) {
        self.inner.add_creator(creator);
    }

    fn add_contributor(&mut self, contributor: &str) {
        self.inner.add_contributor(contributor);
    }

    fn add_note(&mut self, note: &str) {
        self.inner.add_note(note);
    }
}

class! {
    /// A sheet that is not a part of the format.
    frozen "TabularQualSheet", PyTabularQualSheet(OtherSheet);
    repr |it| repr("TabularQualSheet", it.name());
    properties {
        name: &str;
        /// The texts of the cells, row by row. The rows can have different lengths.
        rows: Vec<Vec<String>> = |it| it.rows().to_vec();
    }

    /// Creates a sheet from the texts of its cells, row by row.
    #[new]
    fn new(name: &str, rows: Vec<Vec<String>>) -> PyResult<Self> {
        Ok(OtherSheet::new(name, rows).map_err(edit_error)?.into())
    }
}

class! {
    /// A model in the TabularQual format. `str(model)` gives one text with all sheets.
    mutable "TabularQualModel", PyTabularQualModel(TabularQualModel);
    repr |it| format!("TabularQualModel(species={})", it.species().len());
    properties {
        info: PyTabularQualInfo = |it| it.info().clone().into();
        species: Vec<PyTabularQualSpecies> = |it| wrap_all(it.species());
        transitions: Vec<PyTabularQualTransition> = |it| wrap_all(it.transitions());
        interactions: Vec<PyTabularQualInteraction> = |it| wrap_all(it.interactions());
        other_sheets: Vec<PyTabularQualSheet> = |it| wrap_all(it.other_sheets());
        /// The species without an update function.
        constants: Vec<PyTabularQualSpecies> = |it| wrap_all(it.constants());
    }

    /// Creates an empty model.
    #[new]
    fn new() -> Self {
        TabularQualModel::new().into()
    }

    /// Reads one text with all sheets.
    #[staticmethod]
    fn parse(py: Python<'_>, input: &str) -> PyResult<PyParsed> {
        parsed::<_, Self>(py.detach(|| TabularQualModel::parse(input)))
    }

    /// Reads CSV files. Each file is a pair of a name and a text.
    #[staticmethod]
    fn read_parts(py: Python<'_>, parts: Vec<(String, String)>) -> PyResult<PyParsed> {
        parsed::<_, Self>(py.detach(|| TabularQualModel::read_parts(parts)))
    }

    /// Reads all files with the extension `.csv` in a directory.
    #[staticmethod]
    fn read_path(py: Python<'_>, directory: PathBuf) -> PyResult<PyParsed> {
        read(py.detach(|| TabularQualModel::read_path(directory)))
    }

    /// Reads the content of an Excel workbook (`bytes`). The optional argument limits the size of
    /// the unpacked workbook.
    #[staticmethod]
    #[pyo3(signature = (content, *, max_unpacked_bytes = None))]
    fn read_workbook_bytes(
        py: Python<'_>,
        content: &[u8],
        max_unpacked_bytes: Option<usize>,
    ) -> PyResult<PyParsed> {
        let options = workbook_options(max_unpacked_bytes);
        parsed::<_, Self>(py.detach(|| TabularQualModel::read_workbook_bytes(content, &options)))
    }

    /// Reads an Excel workbook. The optional argument limits the size of the unpacked workbook.
    #[staticmethod]
    #[pyo3(signature = (path, *, max_unpacked_bytes = None))]
    fn read_workbook_path(
        py: Python<'_>,
        path: PathBuf,
        max_unpacked_bytes: Option<usize>,
    ) -> PyResult<PyParsed> {
        let options = workbook_options(max_unpacked_bytes);
        read(py.detach(|| TabularQualModel::read_workbook_path(path, &options)))
    }

    /// The names and texts of the CSV files.
    fn write_parts(&self, py: Python<'_>) -> Vec<(String, String)> {
        py.detach(|| self.inner.write_parts())
    }

    /// Writes the CSV files into a directory, which is created when it does not exist.
    fn write_path(&self, py: Python<'_>, directory: PathBuf) -> PyResult<()> {
        py.detach(|| self.inner.write_path(directory))
            .map_err(write_error)
    }

    /// The content of an Excel workbook with this model (`bytes`).
    fn write_workbook_bytes(&self, py: Python<'_>) -> PyResult<Vec<u8>> {
        py.detach(|| self.inner.write_workbook_bytes())
            .map_err(write_error)
    }

    /// Writes the model to an Excel workbook.
    fn write_workbook_path(&self, py: Python<'_>, path: PathBuf) -> PyResult<()> {
        py.detach(|| self.inner.write_workbook_path(path))
            .map_err(write_error)
    }

    fn set_info(&mut self, info: PyTabularQualInfo) {
        *self.inner.info_mut() = info.into();
    }

    /// The species with the given id or name, or `None`.
    fn find_species(&self, reference: &str) -> Option<PyTabularQualSpecies> {
        let species = self.inner.find_species(reference);
        species.cloned().map(Into::into)
    }

    /// The update functions, as pairs of a species and its transitions, from the highest level to
    /// the lowest one.
    #[getter]
    fn update_functions(&self) -> Vec<(PyTabularQualSpecies, Vec<PyTabularQualTransition>)> {
        let functions = self.inner.update_functions().map(|function| {
            let terms = wrap_all(function.terms().iter().copied());
            (function.target().clone().into(), terms)
        });
        functions.collect()
    }

    fn add_species(&mut self, species: PyTabularQualSpecies) -> PyResult<()> {
        self.inner.add_species(species.into()).map_err(edit_error)
    }

    /// Replaces the item of `species` at the given position, and returns the old one.
    fn set_species(
        &mut self,
        index: usize,
        species: PyTabularQualSpecies,
    ) -> PyResult<PyTabularQualSpecies> {
        let old = self.inner.set_species(index, species.into());
        old.map(Into::into).map_err(edit_error)
    }

    /// Removes and returns the item of `species` at the given position.
    fn remove_species(&mut self, index: usize) -> PyResult<PyTabularQualSpecies> {
        let old = self.inner.remove_species(index);
        old.map(Into::into).map_err(edit_error)
    }

    fn add_transition(&mut self, transition: PyTabularQualTransition) -> PyResult<()> {
        let result = self.inner.add_transition(transition.into());
        result.map_err(edit_error)
    }

    /// Replaces the item of `transitions` at the given position, and returns the old one.
    fn set_transition(
        &mut self,
        index: usize,
        transition: PyTabularQualTransition,
    ) -> PyResult<PyTabularQualTransition> {
        let old = self.inner.set_transition(index, transition.into());
        old.map(Into::into).map_err(edit_error)
    }

    /// Removes and returns the item of `transitions` at the given position.
    fn remove_transition(&mut self, index: usize) -> PyResult<PyTabularQualTransition> {
        at_index(self.inner.remove_transition(index), index)
    }

    fn add_interaction(&mut self, interaction: PyTabularQualInteraction) -> PyResult<()> {
        let result = self.inner.add_interaction(interaction.into());
        result.map_err(edit_error)
    }

    /// Replaces the item of `interactions` at the given position, and returns the old one.
    fn set_interaction(
        &mut self,
        index: usize,
        interaction: PyTabularQualInteraction,
    ) -> PyResult<PyTabularQualInteraction> {
        let old = self.inner.set_interaction(index, interaction.into());
        old.map(Into::into).map_err(edit_error)
    }

    /// Removes and returns the item of `interactions` at the given position.
    fn remove_interaction(&mut self, index: usize) -> PyResult<PyTabularQualInteraction> {
        at_index(self.inner.remove_interaction(index), index)
    }

    fn add_other_sheet(&mut self, sheet: PyTabularQualSheet) -> PyResult<()> {
        self.inner.add_other_sheet(sheet.into()).map_err(edit_error)
    }

    /// Removes and returns the item of `other_sheets` at the given position.
    fn remove_other_sheet(&mut self, index: usize) -> PyResult<PyTabularQualSheet> {
        at_index(self.inner.remove_other_sheet(index), index)
    }

    fn __str__(&self, py: Python<'_>) -> String {
        py.detach(|| self.inner.to_string())
    }
}

/// Converts a `TabularQualModel` to a `LogicalModel`.
#[pyfunction]
fn tabular_qual_to_logical(py: Python<'_>, model: &PyTabularQualModel) -> PyResult<PyConversion> {
    convert_from(py, || to_logical(&model.inner))
}

/// Converts a `LogicalModel` to a `TabularQualModel`.
#[pyfunction(signature = (model, options = None))]
fn tabular_qual_from_logical(
    py: Python<'_>,
    model: &PyLogicalModel,
    options: Option<&PyConversionOptions>,
) -> PyResult<PyConversion> {
    convert_to(py, model, options, from_logical, PyTabularQualModel::from)
}

/// Adds the content of this file to the Python module.
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<PyTabularQualModel>()?;
    module.add_class::<PyTabularQualInfo>()?;
    module.add_class::<PyTabularQualSpecies>()?;
    module.add_class::<PyTabularQualSpeciesType>()?;
    module.add_class::<PyTabularQualTransition>()?;
    module.add_class::<PyTabularQualInteraction>()?;
    module.add_class::<PyTabularQualSign>()?;
    module.add_class::<PyTabularQualSheet>()?;
    module.add_function(wrap_pyfunction!(tabular_qual_to_logical, module)?)?;
    module.add_function(wrap_pyfunction!(tabular_qual_from_logical, module)?)
}
