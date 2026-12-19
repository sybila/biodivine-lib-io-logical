//! The model: the sheets of a TabularQual model, the two text forms, and the accessors.

use std::fmt;
use std::path::Path;
use std::str::FromStr;

use biodivine_lib_io_core::{Diagnostic, ParseError, Parsed, Severity, Span, TextInput};

use crate::bundle;
use crate::error::{ModelError, ReadError};
use crate::sheets::{
    common, ignored_sheet, interactions_sheet, model_sheet, species_sheet, transitions_sheet,
};

/// A TabularQual model: the sheets it holds, in the order they were read.
///
/// The format is a set of CSV files — one per sheet, named `<prefix>_<Sheet>.csv` — or the XLSX
/// workbook that holds the same sheets; the specification is file-format independent (§2). This
/// crate reads and writes the CSV form; see [`TabularQualModel::read_path`] and
/// [`TabularQualModel::write_path`] for the file-system form and [`TabularQualModel::parse`] and
/// [`core::fmt::Display`] for the text form of the same content.
///
/// Four sheets define a model: **Species** and **Transitions** are required, **Model** and
/// **Interactions** are optional (§2.1). Every other sheet — the template's README and Appendix,
/// or anything else — is kept as ignored content and written back unchanged; unknown columns and
/// unknown fields are kept the same way. Nothing is dropped silently.
///
/// # Example
///
/// ```
/// use biodivine_lib_io_tabular_qual::TabularQualModel;
///
/// let model = TabularQualModel::parse(
///     "=== Model.csv\nModel_ID,Toy\n\n\
///      === Species.csv\nSpecies_ID,Name,Type\nA,Stimulus,Input\nB,Target,Internal\n\n\
///      === Transitions.csv\nTransitions_ID,Target,Level,Rule\ntr_A,A,1,TRUE\ntr_B,B,1,A\n",
/// )
/// .expect("valid")
/// .into_value();
///
/// // The species, in the order of the file.
/// let species: Vec<_> = model
///     .species_sheet()
///     .expect("the Species sheet")
///     .entries()
///     .iter()
///     .map(|s| s.id().expect("an id"))
///     .collect();
/// assert_eq!(species, ["A", "B"]);
///
/// // The update functions, one per target.
/// let functions: Vec<_> = model
///     .transitions_sheet()
///     .expect("the Transitions sheet")
///     .update_functions()
///     .collect();
/// assert_eq!(functions.len(), 2);
///
/// // Printing gives the text form back, and parsing it again gives the same model.
/// let again = TabularQualModel::parse(&model.to_string())
///     .expect("still valid")
///     .into_value();
/// assert_eq!(again, model);
/// ```
///
/// # Diagnostic codes
///
/// Errors, each with the position of the cell or line it holds:
///
/// - `missing-sheet` — the model has no Species or no Transitions sheet (§2.1);
/// - `missing-column` — a required column is absent: `Species_ID` or `Name` in the Species
///   sheet, `Target` or `Rule` in the Transitions sheet, or a sheet that holds no header at all;
/// - `missing-identifier` — a species row with neither id nor name (§2.2.2);
/// - `missing-target` — a transition or interaction row without its `Target` (or `Source`);
/// - `empty-rule` — a transition row with an empty `Rule` cell;
/// - `duplicate-column` — the same known column twice in one header;
/// - `duplicate-species` — the same `Species_ID` twice;
/// - `duplicate-identifier` — the same `Transitions_ID` twice;
/// - `duplicate-sheet` — two files hold the same sheet;
/// - `invalid-csv` — the text of a sheet is not valid CSV;
/// - `invalid-integer` — a level column holds something that is not a non-negative integer;
/// - `invalid-bundle` — the text form is not a sequence of sections;
/// - `invalid-sheet-name` — a sheet name the format cannot write;
/// - `invalid-file-name` — a part name [`TabularQualModel::read_parts`] cannot use;
/// - `too-many-rows`, `part-too-large`, `too-many-sheets`, `worksheet-too-large` — the input
///   crosses a limit of [`crate::ReadOptions`] (rows of one sheet, bytes of one CSV part, number of
///   sheets, cells of one worksheet); the limits are generous and raisable;
/// - `unknown-species` — a rule, a target or an interaction names something that is not a
///   species of the Species sheet;
/// - `invalid-operator`, `invalid-comparison`, `invalid-literal`, `function-call`,
///   `unexpected-character`, `unexpected-token`, `unexpected-end-of-input`,
///   `expected-closing-parenthesis`, `invalid-quoted-name`, `nesting-too-deep` — a rule that
///   does not follow the grammar of the format; the crate documentation describes the grammar;
/// - `invalid-workbook` — the bytes are not an XLSX workbook
///   (`TabularQualModel::read_workbook_bytes`, the `xlsx` feature);
/// - `invalid-worksheet` — a worksheet of the workbook cannot be read (same feature).
///
/// Warnings, with the content kept in the model:
///
/// - `unknown-sheet` — a sheet the format does not define, kept as ignored content (the
///   template's README and Appendix are named by the specification and are not reported);
/// - `unknown-column` — a column the sheet does not define, kept and written back;
/// - `unknown-field` — a field of the Model sheet the specification does not define, kept and
///   written back;
/// - `unknown-vocabulary-value` — a `Type`, `Constant`, `Sign` or `Relation` value outside the
///   controlled vocabulary, kept as written;
/// - `invalid-identifier` — an id cell that is not a valid SBML SId (§3), kept as written;
/// - `initial-exceeds-max` — a species whose `InitialLevel` exceeds its `MaxLevel` (§2.2.2);
/// - `ragged-row` — a row with cells beyond the header, kept as ignored content.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TabularQualModel {
    sheets: Vec<Sheet>,
}

/// One sheet of a model.
///
/// ```
/// use biodivine_lib_io_tabular_qual::{Sheet, TabularQualModel};
///
/// let model = TabularQualModel::parse(
///     "=== Species.csv\nSpecies_ID\nA\n\n=== Transitions.csv\nTarget,Rule\nA,TRUE\n",
/// )
/// .expect("valid")
/// .into_value();
/// let names: Vec<_> = model.sheets().iter().map(|s| s.name()).collect();
/// assert_eq!(names, ["Species", "Transitions"]);
/// assert!(matches!(model.sheets()[0], Sheet::Species(_)));
/// ```
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum Sheet {
    /// The Model sheet (§2.2.1): the metadata of the model.
    Model(model_sheet::ModelSheet),
    /// The Species sheet (§2.2.2): the species of the model.
    Species(species_sheet::SpeciesSheet),
    /// The Transitions sheet (§2.2.4): the rules of the model.
    Transitions(transitions_sheet::TransitionsSheet),
    /// The Interactions sheet (§2.2.3): the annotated relations.
    Interactions(interactions_sheet::InteractionsSheet),
    /// A sheet the format does not define, kept as it was read.
    Other(ignored_sheet::IgnoredSheet),
}

impl Sheet {
    /// The name of the sheet: `Model`, `Species`, `Transitions`, `Interactions`, or the name of
    /// an ignored sheet.
    pub fn name(&self) -> &str {
        match self {
            Sheet::Model(_) => "Model",
            Sheet::Species(_) => "Species",
            Sheet::Transitions(_) => "Transitions",
            Sheet::Interactions(_) => "Interactions",
            Sheet::Other(sheet) => sheet.name(),
        }
    }

    /// The Model sheet, when this is one.
    pub fn as_model(&self) -> Option<&model_sheet::ModelSheet> {
        match self {
            Sheet::Model(sheet) => Some(sheet),
            _ => None,
        }
    }

    /// The Species sheet, when this is one.
    pub fn as_species(&self) -> Option<&species_sheet::SpeciesSheet> {
        match self {
            Sheet::Species(sheet) => Some(sheet),
            _ => None,
        }
    }

    /// The Transitions sheet, when this is one.
    pub fn as_transitions(&self) -> Option<&transitions_sheet::TransitionsSheet> {
        match self {
            Sheet::Transitions(sheet) => Some(sheet),
            _ => None,
        }
    }

    /// The Interactions sheet, when this is one.
    pub fn as_interactions(&self) -> Option<&interactions_sheet::InteractionsSheet> {
        match self {
            Sheet::Interactions(sheet) => Some(sheet),
            _ => None,
        }
    }

    /// The ignored sheet, when this is one.
    pub fn as_ignored(&self) -> Option<&ignored_sheet::IgnoredSheet> {
        match self {
            Sheet::Other(sheet) => Some(sheet),
            _ => None,
        }
    }

    /// The CSV text of the sheet, header row included (the Model sheet holds none).
    pub(crate) fn write_sheet(&self) -> String {
        match self {
            Sheet::Model(sheet) => sheet.write_sheet(),
            Sheet::Species(sheet) => sheet.write_sheet(),
            Sheet::Transitions(sheet) => sheet.write_sheet(),
            Sheet::Interactions(sheet) => sheet.write_sheet(),
            Sheet::Other(sheet) => sheet.write_sheet(),
        }
    }

    /// The file name the sheet lives under in the file-system form.
    fn file_name(&self) -> String {
        format!("{}.csv", self.name())
    }
}

impl TabularQualModel {
    /// An empty model.
    ///
    /// A model needs a Species and a Transitions sheet to be read back;
    /// [`TabularQualModel::add_species`] and [`TabularQualModel::add_transition`] create them.
    pub fn new() -> Self {
        Self::default()
    }

    /// Parses the text form of a model; the sections are the sheets, each introduced by a line
    /// `=== <file>.csv` (see the [crate documentation](crate) for the grammar of the form).
    pub fn parse(input: &str) -> Result<Parsed<Self>, ParseError> {
        let input = TextInput::new(input);
        let sections = match bundle::split(input.text()) {
            Ok(sections) => sections,
            Err((span, message)) => {
                return Err(ParseError::single(Diagnostic::new(
                    "invalid-bundle",
                    Severity::Error,
                    span,
                    input.position(span.start()),
                    message,
                )));
            }
        };
        let parts: Vec<Part> = sections
            .iter()
            .map(|section| {
                let text = &input.text()[section.content.0..section.content.1];
                Part {
                    file_name: section.file_name.clone(),
                    text: TextInput::new(text),
                    base: section.content.0,
                }
            })
            .collect();
        build(parts, Some(&input), &crate::options::ReadOptions::new())
    }

    /// Reads a model from `(file name, CSV text)` pairs, without touching the file system.
    ///
    /// The names follow the file-system form: `<prefix>_<Sheet>.csv` for the four sheets of the
    /// format, any other `<name>.csv` for an ignored sheet. The order of the pairs is the order
    /// of the sheets in the model. The diagnostics point into the text of each file.
    pub fn read_parts(
        parts: impl IntoIterator<Item = (String, String)>,
    ) -> Result<Parsed<Self>, ParseError> {
        Self::read_parts_with(parts, &crate::options::ReadOptions::new())
    }

    /// Reads a model from `(file name, CSV text)` pairs, with the resource limits of `options`.
    ///
    /// See [`TabularQualModel::read_parts`]; the limits of [`crate::ReadOptions`] bound the size of the
    /// input a reading accepts, and a part that crosses one is reported
    /// (`too-many-rows`, `part-too-large`, `too-many-sheets`).
    pub fn read_parts_with(
        parts: impl IntoIterator<Item = (String, String)>,
        options: &crate::options::ReadOptions,
    ) -> Result<Parsed<Self>, ParseError> {
        let mut parsed = Vec::new();
        for (file_name, content) in parts {
            if file_name.is_empty()
                || file_name.contains(['\n', '\r', '/'])
                || !file_name.to_ascii_lowercase().ends_with(".csv")
            {
                return Err(ParseError::single(Diagnostic::new(
                    "invalid-file-name",
                    Severity::Error,
                    Span::new(0, 0),
                    biodivine_lib_io_core::Position::new(1, 1),
                    format!("`{file_name}` is not a file name of the form `<prefix>_<Sheet>.csv`"),
                )));
            }
            parsed.push(Part {
                file_name,
                text: TextInput::new(&content),
                base: 0,
            });
        }
        // The positions of `read_parts` point into each file on its own.
        build(parsed, None, options)
    }

    /// Reads the CSV files of a directory.
    ///
    /// Every `*.csv` file of the directory (not its subdirectories, in a deterministic order) is
    /// a sheet; the prefix of `<prefix>_<Sheet>.csv` is the file-system convention of the
    /// reference implementation and is not part of the model. This function touches the file
    /// system, as its name says.
    pub fn read_path(path: impl AsRef<Path>) -> Result<Parsed<Self>, ReadError> {
        Self::read_path_with(path, &crate::options::ReadOptions::new())
    }

    /// Reads the CSV files of a directory, with the resource limits of `options`.
    ///
    /// See [`TabularQualModel::read_path`].
    pub fn read_path_with(
        path: impl AsRef<Path>,
        options: &crate::options::ReadOptions,
    ) -> Result<Parsed<Self>, ReadError> {
        let path = path.as_ref();
        let mut entries = Vec::new();
        for entry in std::fs::read_dir(path)? {
            let entry = entry?;
            let file_name = entry.file_name();
            let file_name = file_name.to_string_lossy().into_owned();
            if file_name.to_ascii_lowercase().ends_with(".csv") {
                entries.push((file_name, entry.path()));
            }
        }
        entries.sort_by(|a, b| a.0.cmp(&b.0));
        let mut parts = Vec::new();
        for (file_name, file_path) in entries {
            let content = std::fs::read_to_string(&file_path)?;
            parts.push((file_name, content));
        }
        Ok(Self::read_parts_with(parts, options)?)
    }

    /// The sheets of the model as `(file name, CSV text)` pairs, the file-system form of the
    /// model. The inverse of [`TabularQualModel::read_parts`].
    pub fn write_parts(&self) -> Vec<(String, String)> {
        self.sheets
            .iter()
            .map(|sheet| (sheet.file_name(), sheet.write_sheet()))
            .collect()
    }

    /// Writes the model as CSV files into `path`, creating the directory when it does not exist.
    ///
    /// The files carry no prefix: `Species.csv`, `Transitions.csv`, and one file per ignored
    /// sheet. [`TabularQualModel::read_path`] reads them back.
    pub fn write_path(&self, path: impl AsRef<Path>) -> Result<(), crate::error::WriteError> {
        let path = path.as_ref();
        std::fs::create_dir_all(path)?;
        for (file_name, content) in self.write_parts() {
            std::fs::write(path.join(file_name), content)?;
        }
        Ok(())
    }

    /// Reads a model from an XLSX workbook (the `xlsx` feature).
    ///
    /// Every worksheet of the workbook is one sheet: the four sheets of the format are named
    /// `Model`, `Species`, `Transitions` and `Interactions` (exactly, as in the CSV file names
    /// without their prefix), and every other worksheet is kept as ignored content. The cells are
    /// converted to the CSV text of their sheet and parsed by the same machinery as the CSV form,
    /// so a workbook and its CSV version give equal models; see the
    /// [crate documentation](crate) for the cell encoding.
    ///
    /// ```
    /// # #[cfg(feature = "xlsx")] {
    /// use biodivine_lib_io_tabular_qual::TabularQualModel;
    ///
    /// let model = TabularQualModel::parse(
    ///     "=== Species.csv\nSpecies_ID,Name\nA,Stimulus\n\n=== Transitions.csv\nTarget,Rule\nA,TRUE\n",
    /// )
    /// .expect("valid")
    /// .into_value();
    /// let mut workbook = Vec::new();
    /// model.write_workbook(&mut workbook).expect("writes");
    /// let again = TabularQualModel::read_workbook_bytes(&workbook)
    ///     .expect("reads")
    ///     .into_value();
    /// assert_eq!(again, model);
    /// # }
    /// ```
    #[cfg(feature = "xlsx")]
    pub fn read_workbook_bytes(bytes: &[u8]) -> Result<Parsed<Self>, ParseError> {
        Self::read_workbook_bytes_with(bytes, &crate::options::ReadOptions::new())
    }

    /// Reads a model from an XLSX workbook, with the resource limits of `options` (the `xlsx`
    /// feature).
    ///
    /// See [`TabularQualModel::read_workbook_bytes`]; the limits bound the number of worksheets
    /// (`too-many-sheets`) and the cells of one worksheet (`worksheet-too-large`).
    #[cfg(feature = "xlsx")]
    pub fn read_workbook_bytes_with(
        bytes: &[u8],
        options: &crate::options::ReadOptions,
    ) -> Result<Parsed<Self>, ParseError> {
        crate::xlsx::read_workbook(bytes, options)
    }

    /// Reads a model from the XLSX workbook at `path` (the `xlsx` feature).
    ///
    /// This function touches the file system, as its name says.
    #[cfg(feature = "xlsx")]
    pub fn read_workbook_path(path: impl AsRef<Path>) -> Result<Parsed<Self>, ReadError> {
        let bytes = std::fs::read(path.as_ref())?;
        Ok(Self::read_workbook_bytes(&bytes)?)
    }

    /// Writes the model as an XLSX workbook into `writer` (the `xlsx` feature).
    ///
    /// Every sheet of the model becomes one worksheet, in the order of the model, with the cells
    /// of its CSV text. The workbook reads back with [`TabularQualModel::read_workbook_bytes`];
    /// trailing empty cells of a row are not distinguishable from absent cells in a workbook, so
    /// they are the one content the round trip normalises away (the crate documentation says
    /// which cell encodings are canonical).
    #[cfg(feature = "xlsx")]
    pub fn write_workbook(
        &self,
        writer: impl std::io::Write + Send,
    ) -> Result<(), crate::error::WriteError> {
        crate::xlsx::write_workbook(self, writer)
    }

    /// Writes the model as the XLSX workbook at `path` (the `xlsx` feature).
    ///
    /// This function touches the file system, as its name says; it does not create directories.
    #[cfg(feature = "xlsx")]
    pub fn write_workbook_path(
        &self,
        path: impl AsRef<Path>,
    ) -> Result<(), crate::error::WriteError> {
        let file = std::fs::File::create(path.as_ref())?;
        self.write_workbook(std::io::BufWriter::new(file))
    }

    /// The sheets, in the order they were read.
    pub fn sheets(&self) -> &[Sheet] {
        &self.sheets
    }

    /// The sheet with this name.
    pub fn find_sheet(&self, name: &str) -> Option<&Sheet> {
        self.sheets.iter().find(|sheet| sheet.name() == name)
    }

    /// The Model sheet, when the model holds one.
    pub fn model_sheet(&self) -> Option<&model_sheet::ModelSheet> {
        self.find_sheet("Model").and_then(Sheet::as_model)
    }

    /// The Species sheet, when the model holds one.
    pub fn species_sheet(&self) -> Option<&species_sheet::SpeciesSheet> {
        self.find_sheet("Species").and_then(Sheet::as_species)
    }

    /// The Transitions sheet, when the model holds one.
    pub fn transitions_sheet(&self) -> Option<&transitions_sheet::TransitionsSheet> {
        self.find_sheet("Transitions")
            .and_then(Sheet::as_transitions)
    }

    /// The Interactions sheet, when the model holds one.
    pub fn interactions_sheet(&self) -> Option<&interactions_sheet::InteractionsSheet> {
        self.find_sheet("Interactions")
            .and_then(Sheet::as_interactions)
    }

    /// The sheet with this name, mutably.
    pub fn find_sheet_mut(&mut self, name: &str) -> Option<&mut Sheet> {
        self.sheets.iter_mut().find(|sheet| sheet.name() == name)
    }

    /// The Species sheet, mutably, when the model holds one.
    ///
    /// This is the edit side of the read accessors: the entries of the sheet change in place
    /// through [`crate::SpeciesSheet::entry_mut`], without removing and re-adding the sheet.
    pub fn species_sheet_mut(&mut self) -> Option<&mut species_sheet::SpeciesSheet> {
        self.find_sheet_mut("Species")
            .and_then(Sheet::as_species_mut)
    }

    /// The Transitions sheet, mutably, when the model holds one.
    ///
    /// This is the edit side of the read accessors: the rules of the sheet change in place
    /// through [`crate::TransitionsSheet::entry_mut`], without removing and re-adding the sheet.
    pub fn transitions_sheet_mut(&mut self) -> Option<&mut transitions_sheet::TransitionsSheet> {
        self.find_sheet_mut("Transitions")
            .and_then(Sheet::as_transitions_mut)
    }

    /// The species that no transition updates: their levels are fixed, which is what the format
    /// means by a constant species. (A species with the `Constant` column set is an additional
    /// marking, kept in [`species_sheet::Species::constant`].)
    pub fn constants(&self) -> impl Iterator<Item = &species_sheet::Species> {
        let targets: Vec<&str> = self
            .transitions_sheet()
            .map(|transitions| {
                transitions
                    .entries()
                    .iter()
                    .map(|transition| species_sheet::unquote(transition.target()).1)
                    .collect()
            })
            .unwrap_or_default();
        self.species_sheet()
            .into_iter()
            .flat_map(|species| species.entries())
            .filter(move |entry| {
                !targets.iter().any(|name| {
                    Some(*name) == entry.id.as_deref() || Some(*name) == entry.name.as_deref()
                })
            })
    }

    /// Adds a sheet; it fails when the model already holds a sheet with this name.
    pub fn add_sheet(&mut self, sheet: Sheet) -> Result<(), ModelError> {
        let name = sheet.name().to_owned();
        if self.find_sheet(&name).is_some() {
            return Err(ModelError::DuplicateSheet { name });
        }
        self.sheets.push(sheet);
        Ok(())
    }

    /// Removes and returns the sheet with this name.
    pub fn remove_sheet(&mut self, name: &str) -> Result<Sheet, ModelError> {
        let index = self
            .sheets
            .iter()
            .position(|sheet| sheet.name() == name)
            .ok_or_else(|| ModelError::MissingSheet {
                name: name.to_owned(),
            })?;
        Ok(self.sheets.remove(index))
    }

    /// Adds a species, creating the Species sheet when the model does not hold one.
    pub fn add_species(&mut self, species: species_sheet::Species) -> Result<(), ModelError> {
        if species.id.is_none() && species.name.is_none() {
            return Err(ModelError::MissingSpeciesIdentifier);
        }
        if !self
            .sheets
            .iter()
            .any(|sheet| matches!(sheet, Sheet::Species(_)))
        {
            self.sheets
                .push(Sheet::Species(species_sheet::SpeciesSheet::new()));
        }
        let sheet = self
            .sheets
            .iter_mut()
            .find_map(|sheet| sheet.as_species_mut())
            .expect("the Species sheet was just ensured");
        sheet.add(species)
    }

    /// Adds a rule, creating the Transitions sheet when the model does not hold one.
    ///
    /// The rule and the target are checked against the species of the model: every name must be
    /// the id or the name of a species.
    pub fn add_transition(
        &mut self,
        transition: transitions_sheet::Transition,
    ) -> Result<(), ModelError> {
        let Some(species) = self.species_sheet() else {
            return Err(ModelError::UnknownSpecies {
                name: transition.target().to_owned(),
            });
        };
        let problems =
            crate::rule::check_rule(&transition.rule, &|name| species.resolve(name).is_some());
        if let Some(problem) = problems.first() {
            return Err(ModelError::RuleProblem {
                code: problem.code.to_owned(),
                message: problem.message.clone(),
            });
        }
        let (_, name) = species_sheet::unquote(transition.target());
        if species.resolve(name).is_none() {
            return Err(ModelError::UnknownSpecies {
                name: transition.target().to_owned(),
            });
        }
        if !self
            .sheets
            .iter()
            .any(|sheet| matches!(sheet, Sheet::Transitions(_)))
        {
            self.sheets.push(Sheet::Transitions(
                transitions_sheet::TransitionsSheet::new(),
            ));
        }
        let sheet = self
            .sheets
            .iter_mut()
            .find_map(|sheet| sheet.as_transitions_mut())
            .expect("the Transitions sheet was just ensured");
        sheet.add(transition)
    }
}

impl Sheet {
    /// The Species sheet, mutably, when this is one.
    pub fn as_species_mut(&mut self) -> Option<&mut species_sheet::SpeciesSheet> {
        match self {
            Sheet::Species(sheet) => Some(sheet),
            _ => None,
        }
    }

    /// The Transitions sheet, mutably, when this is one.
    pub fn as_transitions_mut(&mut self) -> Option<&mut transitions_sheet::TransitionsSheet> {
        match self {
            Sheet::Transitions(sheet) => Some(sheet),
            _ => None,
        }
    }
}

impl fmt::Display for TabularQualModel {
    /// Writes the text form of the model: one section per sheet, in the order of the model.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for sheet in &self.sheets {
            writeln!(f, "=== {}", sheet.file_name())?;
            write!(f, "{}", sheet.write_sheet())?;
        }
        Ok(())
    }
}

impl FromStr for TabularQualModel {
    type Err = ParseError;

    /// Parses the text form of a model; the warnings of a parse that succeeded with complaints
    /// are dropped here, use [`TabularQualModel::parse`] to see them.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Ok(Self::parse(s)?.into_value())
    }
}

/// One part of the input: the text of one sheet, and where its positions point.
pub(crate) struct Part {
    pub(crate) file_name: String,
    /// The text of the sheet, with a byte-order mark removed.
    pub(crate) text: TextInput,
    /// The byte offset of the sheet text within the source the positions refer to: the whole
    /// text form of the model for a parse of that form, unused for parts read on their own.
    pub(crate) base: usize,
}

/// Which sheet a part is.
enum SheetName {
    Known(&'static str),
    Ignored(String),
}

impl SheetName {
    fn as_str(&self) -> &str {
        match self {
            SheetName::Known(name) => name,
            SheetName::Ignored(name) => name,
        }
    }
}

/// Builds the model from the parts.
///
/// `position_source` is the text the positions of the diagnostics refer to: the whole text form
/// for a parse of that form. Without it — parts read on their own — every position points into
/// its own file.
pub(crate) fn build(
    parts: Vec<Part>,
    position_source: Option<&TextInput>,
    limits: &crate::options::ReadOptions,
) -> Result<Parsed<TabularQualModel>, ParseError> {
    let mut diagnostics: Vec<Diagnostic> = Vec::new();
    let mut warnings: Vec<Diagnostic> = Vec::new();

    // The resource limits (see `ReadOptions`): a reading refuses input whose size is out of
    // proportion to what the format holds, and reports every part that crosses a limit.
    if parts.len() > limits.max_sheets() {
        diagnostics.push(Diagnostic::new(
            "too-many-sheets",
            Severity::Error,
            Span::new(0, 0),
            biodivine_lib_io_core::Position::new(1, 1),
            format!(
                "the input holds {} sheets; the limit is {} (raise it with \
                 `ReadOptions::with_max_sheets`)",
                parts.len(),
                limits.max_sheets()
            ),
        ));
    }
    for part in &parts {
        let text = part.text.text();
        if text.len() > limits.max_part_bytes() {
            diagnostics.push(Diagnostic::new(
                "part-too-large",
                Severity::Error,
                Span::new(0, 0),
                position_of(part, position_source, 0),
                format!(
                    "the sheet `{}` holds {} bytes; the limit is {} (raise it with \
                     `ReadOptions::with_max_part_bytes`)",
                    part.file_name,
                    text.len(),
                    limits.max_part_bytes()
                ),
            ));
        }
        let rows = 1 + text.bytes().filter(|byte| *byte == b'\n').count();
        if rows > limits.max_rows_per_sheet() {
            diagnostics.push(Diagnostic::new(
                "too-many-rows",
                Severity::Error,
                Span::new(0, 0),
                position_of(part, position_source, 0),
                format!(
                    "the sheet `{}` holds {rows} rows; the limit is {} (raise it with \
                     `ReadOptions::with_max_rows_per_sheet`)",
                    part.file_name,
                    limits.max_rows_per_sheet()
                ),
            ));
        }
    }
    if !diagnostics.is_empty() {
        return Err(ParseError::new(diagnostics).expect("the limits reported diagnostics"));
    }

    // 1. Name the sheets: the four of the format, or ignored sheets.
    let mut named: Vec<(SheetName, Part)> = Vec::with_capacity(parts.len());
    for part in parts {
        let stem = part.file_name.trim_end_matches(".csv");
        let lower = stem.to_ascii_lowercase();
        let canonical = ["model", "species", "transitions", "interactions"]
            .iter()
            .find_map(|name| {
                if lower == *name || lower.strip_suffix(&format!("_{name}")).is_some() {
                    Some(*name)
                } else {
                    None
                }
            });
        let name = match canonical {
            Some("model") => SheetName::Known("Model"),
            Some("species") => SheetName::Known("Species"),
            Some("transitions") => SheetName::Known("Transitions"),
            Some("interactions") => SheetName::Known("Interactions"),
            _ => SheetName::Ignored(stem.to_owned()),
        };
        let sheet_name = name.as_str();
        if sheet_name.is_empty() || sheet_name.contains(['\n', '\r']) {
            diagnostics.push(Diagnostic::new(
                "invalid-sheet-name",
                Severity::Error,
                Span::new(0, 0),
                position_of(&part, position_source, 0),
                format!(
                    "`{sheet_name}` is not a name a sheet can hold; the file is `{}`",
                    part.file_name
                ),
            ));
            continue;
        }
        named.push((name, part));
    }

    // 2. Duplicate sheets.
    let mut seen: Vec<usize> = Vec::new();
    for (index, (name, _)) in named.iter().enumerate() {
        if seen.contains(&index) {
            continue;
        }
        let duplicates: Vec<usize> = named
            .iter()
            .enumerate()
            .filter(|(_, (other, _))| other.as_str() == name.as_str())
            .map(|(index, _)| index)
            .collect();
        if duplicates.len() > 1 {
            for &duplicate in &duplicates[1..] {
                let part = &named[duplicate].1;
                diagnostics.push(Diagnostic::new(
                    "duplicate-sheet",
                    Severity::Error,
                    Span::new(0, 0),
                    position_of(part, position_source, 0),
                    format!(
                        "the sheet `{}` is held by more than one file",
                        name.as_str()
                    ),
                ));
            }
            seen.extend(duplicates);
        }
    }

    // 3. The species sheet first: the rules resolve against it.
    let mut species: Option<species_sheet::SpeciesSheet> = None;
    for (name, part) in &named {
        if matches!(name, SheetName::Known("Species")) && species.is_none() {
            let source = common::SourcePart {
                file_name: &part.file_name,
                text: part.text.text(),
                source: position_source.unwrap_or(&part.text),
                base: part.base,
            };
            let (sheet, errors, warns) = species_sheet::parse_sheet(&source);
            diagnostics.extend(errors);
            warnings.extend(warns);
            species = Some(sheet);
        }
    }
    let resolve_sheet = species.clone();
    let resolve = |name: &str| {
        resolve_sheet
            .as_ref()
            .map(|sheet| sheet.resolve(name).is_some())
            .unwrap_or(false)
    };

    // 4. The rest of the sheets, in the order of the input.
    let mut sheets: Vec<Sheet> = Vec::with_capacity(named.len());
    for (name, part) in &named {
        let source = common::SourcePart {
            file_name: &part.file_name,
            text: part.text.text(),
            source: position_source.unwrap_or(&part.text),
            base: part.base,
        };
        match name {
            SheetName::Known("Model") => {
                let (sheet, errors, warns) = model_sheet::parse_sheet(&source);
                diagnostics.extend(errors);
                warnings.extend(warns);
                sheets.push(Sheet::Model(sheet));
            }
            SheetName::Known("Species") => {
                if let Some(sheet) = species.take() {
                    sheets.push(Sheet::Species(sheet));
                } else {
                    // A duplicate Species file: the first one was parsed above.
                    sheets.push(Sheet::Species(species_sheet::SpeciesSheet::default()));
                }
            }
            SheetName::Known("Transitions") => {
                let (sheet, errors, warns) = transitions_sheet::parse_sheet(&source, &resolve);
                diagnostics.extend(errors);
                warnings.extend(warns);
                sheets.push(Sheet::Transitions(sheet));
            }
            SheetName::Known("Interactions") => {
                let (sheet, errors, warns) = interactions_sheet::parse_sheet(&source, &resolve);
                diagnostics.extend(errors);
                warnings.extend(warns);
                sheets.push(Sheet::Interactions(sheet));
            }
            SheetName::Ignored(sheet_name) => {
                let (sheet, errors) = ignored_sheet::parse_sheet(sheet_name, &source);
                diagnostics.extend(errors);
                if sheet_name != "README" && sheet_name != "Appendix" {
                    warnings.push(Diagnostic::new(
                        "unknown-sheet",
                        Severity::Warning,
                        Span::new(0, 0),
                        position_of(part, position_source, 0),
                        format!(
                            "the sheet `{sheet_name}` is not one of the four of the format; it \
                             is kept as ignored content and written back [in {}]",
                            part.file_name
                        ),
                    ));
                }
                sheets.push(Sheet::Other(sheet));
            }
            SheetName::Known(_) => unreachable!("the four are handled above"),
        }
    }

    // 5. The required sheets.
    for required in ["Species", "Transitions"] {
        if !sheets.iter().any(|sheet| sheet.name() == required) {
            diagnostics.push(Diagnostic::new(
                "missing-sheet",
                Severity::Error,
                Span::new(0, 0),
                position_source
                    .map(|s| s.position(0))
                    .unwrap_or(biodivine_lib_io_core::Position::new(1, 1)),
                format!(
                    "the model needs a {required} sheet (specification §2.1); the input holds \
                     none"
                ),
            ));
        }
    }

    if !diagnostics.is_empty() {
        return Err(ParseError::new(diagnostics).expect("diagnostics are not empty"));
    }
    Ok(Parsed::new(TabularQualModel { sheets }, warnings))
}

/// The position of an offset in a part's file.
fn position_of(
    part: &Part,
    position_source: Option<&TextInput>,
    offset: usize,
) -> biodivine_lib_io_core::Position {
    match position_source {
        Some(source) => source.position(part.base + offset),
        None => part.text.position(offset),
    }
}
