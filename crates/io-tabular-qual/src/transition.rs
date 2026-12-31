use crate::annotation::impl_row;
use crate::cells::Cells;
use crate::dialect::dialect;
use crate::error::ModelError;
use crate::rule::check_rule;
use crate::species::Species;
use biodivine_lib_io_core::Expression;

/// One row of the sheet *Transitions*: the target gets the level when the rule holds.
///
/// Several rows with the same target are the terms of one update function. See
/// [`TabularQualModel::update_functions`](crate::TabularQualModel::update_functions).
///
/// ```
/// use biodivine_lib_io_core::parse_expression;
/// use biodivine_lib_io_tabular_qual::{Transition, dialect};
///
/// let rule = parse_expression(dialect(), "A:2 & !B").expect("valid").into_value();
/// let mut transition = Transition::new("C", rule).expect("valid");
/// transition.set_level(2);
/// assert_eq!(transition.target(), "C");
/// assert_eq!(dialect().print_expression(transition.rule()), "A >= 2 & !B");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Transition {
    pub(crate) cells: Cells,
    pub(crate) rule: Expression,
}

impl Transition {
    /// Creates a transition with level 1. The target is the id or the name of a species, without
    /// quotes.
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::InvalidRule`] when the format cannot express the rule. The names are
    /// checked later, when the transition is added to a model.
    pub fn new(target: &str, rule: Expression) -> Result<Self, ModelError> {
        let rule = check_rule(rule).map_err(|reason| ModelError::InvalidRule { reason })?;
        let mut cells = Cells::default();
        cells.set("Target", target);
        Ok(Self { cells, rule })
    }

    /// The text in the column `Transitions_ID`. Transitions with the same target can have the same
    /// id.
    pub fn id(&self) -> Option<&str> {
        self.cells.get("Transitions_ID")
    }

    /// Sets the text in the column `Transitions_ID`. An empty text removes it.
    pub fn set_id(&mut self, id: &str) {
        self.cells.set("Transitions_ID", id);
    }

    /// The text in the column `Name`.
    pub fn name(&self) -> Option<&str> {
        self.cells.get("Name")
    }

    /// Sets the text in the column `Name`. An empty text removes it.
    pub fn set_name(&mut self, name: &str) {
        self.cells.set("Name", name);
    }

    /// The id or the name of the species that this transition updates, without quotes. Use
    /// [`TabularQualModel::find_species`](crate::TabularQualModel::find_species) to get the
    /// species.
    pub fn target(&self) -> &str {
        self.cells.get("Target").unwrap_or_default()
    }

    /// The level that the target gets when the rule holds. It is 1 when the cell is empty.
    pub fn level(&self) -> u32 {
        self.cells.level("Level").unwrap_or(1)
    }

    /// Sets the level.
    pub fn set_level(&mut self, level: u32) {
        self.cells.set("Level", &level.to_string());
    }

    /// The rule. A comparison is always written with one of the operators `>=`, `>`, `<=`, `<`,
    /// `=` and `!=`, and a constant is `TRUE`, `FALSE` or a number. When the rule was read
    /// from a file, the spans of the expression refer to the text of the cell.
    pub fn rule(&self) -> &Expression {
        &self.rule
    }

    /// Replaces the rule.
    ///
    /// # Errors
    ///
    /// The same as for [`Transition::new`].
    pub fn set_rule(&mut self, rule: Expression) -> Result<(), ModelError> {
        self.rule = check_rule(rule).map_err(|reason| ModelError::InvalidRule { reason })?;
        Ok(())
    }

    fn text_of(&self, column: &str) -> String {
        match column {
            "Rule" => dialect().print_expression(&self.rule),
            "Target" => write_reference(self.target()),
            _ => self.cells.get(column).unwrap_or_default().to_owned(),
        }
    }
}

impl_row!(Transition, TRANSITIONS, "isDescribedBy");

/// Writes the id or the name of a species. Names that are not identifiers have quotes.
pub(crate) fn write_reference(name: &str) -> String {
    if dialect().identifier().matches(name) {
        name.to_owned()
    } else {
        format!("\"{name}\"")
    }
}

/// The inverse of [`write_reference`]. The quotes are always optional.
pub(crate) fn read_reference(text: &str) -> &str {
    let name = text
        .strip_prefix('"')
        .and_then(|text| text.strip_suffix('"'));
    name.unwrap_or(text)
}

/// The update function of one species: all transitions with this target.
///
/// The species has the level of the first term whose rule holds. When no rule holds, the level
/// is 0.
///
/// ```
/// use biodivine_lib_io_tabular_qual::TabularQualModel;
///
/// let files = [
///     ("Species.csv", "Species_ID\nA\nB\n"),
///     ("Transitions.csv", "Target,Level,Rule\nA,1,B\nA,2,B:2\n"),
/// ];
/// let model = TabularQualModel::read_parts(files).expect("valid").into_value();
///
/// let function = model.update_functions().next().expect("there is one");
/// assert_eq!(function.target().id(), Some("A"));
/// let levels: Vec<u32> = function.terms().iter().map(|term| term.level()).collect();
/// assert_eq!(levels, [2, 1]);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct UpdateFunction<'a> {
    pub(crate) target: &'a Species,
    pub(crate) terms: Vec<&'a Transition>,
}

impl<'a> UpdateFunction<'a> {
    /// The species that this function updates.
    pub fn target(&self) -> &'a Species {
        self.target
    }

    /// The transitions, from the highest level to the lowest one. Transitions with the same level
    /// are in the order of the file.
    pub fn terms(&self) -> &[&'a Transition] {
        &self.terms
    }
}
