use crate::dialect::dialect;
use biodivine_lib_io_core::{Expression, ParseError, Parsed, parse_expression};
use std::collections::HashSet;
use std::fmt::{self, Display};
use std::slice;
use std::str::FromStr;

/// The words that cannot be names.
/// The words that cannot be names, in any letter case.
const RESERVED: [&str; 6] = ["and", "or", "not", "True", "False", "Random"];

/// The constants, as they are written in a file.
const CONSTANTS: [&str; 3] = ["True", "False", "Random"];

/// The standard form of a constant that can have another letter case.
pub(crate) fn find_constant(text: &str) -> Option<&'static str> {
    let mut constants = CONSTANTS.into_iter();
    constants.find(|constant| constant.eq_ignore_ascii_case(text))
}

/// Replaces the constants of an update function by their standard form.
pub(crate) fn standardize_constants(function: &mut Expression) {
    match function {
        Expression::Identifier { name, .. } => {
            if let Some(constant) = find_constant(name) {
                *name = constant.to_owned();
            }
        }
        Expression::Prefix { operand, .. } => standardize_constants(operand),
        Expression::Nary { operands, .. } => operands.iter_mut().for_each(standardize_constants),
        // The format has no other expressions with parts.
        _ => {}
    }
}

/// The name of a variable (a *node* in the words of BooleanNet).
///
/// A name is a letter, `_`, `+` or `-`, followed by letters, digits and the same symbols (ASCII
/// only). The words `and`, `or`, `not`, `True`, `False` and `Random` are not names, in any letter case.
///
/// ```
/// use biodivine_lib_io_booleannet::VariableName;
///
/// let name = VariableName::new("Ca2+c").expect("a valid name");
/// assert_eq!(name.as_str(), "Ca2+c");
/// assert!(VariableName::new("Random").is_err());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct VariableName(String);

impl VariableName {
    /// Creates a name from its text.
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::InvalidName`] when the text is not a valid name.
    pub fn new(name: impl Into<String>) -> Result<Self, ModelError> {
        let name = name.into();
        let is_reserved = RESERVED.iter().any(|word| word.eq_ignore_ascii_case(&name));
        if dialect().identifier().matches(&name) && !is_reserved {
            Ok(Self(name))
        } else {
            Err(ModelError::InvalidName { name })
        }
    }

    /// The name as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Display for VariableName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for VariableName {
    type Err = ModelError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::new(s)
    }
}

/// The initial value of a variable.
///
/// ```
/// use biodivine_lib_io_booleannet::InitialValue;
///
/// assert_eq!(InitialValue::Random.to_string(), "Random");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InitialValue {
    /// The variable starts with the value true.
    True,
    /// The variable starts with the value false.
    False,
    /// The value is chosen randomly at the start of a simulation.
    Random,
}

impl InitialValue {
    /// Returns `None` when `text` is not one of the three constants. The letter case can differ.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        match find_constant(text)? {
            "True" => Some(Self::True),
            "False" => Some(Self::False),
            _ => Some(Self::Random),
        }
    }
}

impl Display for InitialValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::True => "True",
            Self::False => "False",
            Self::Random => "Random",
        })
    }
}

/// One update rule of a model: a variable, its update function, and optionally a rank.
///
/// ```
/// use biodivine_lib_io_booleannet::{BooleannetModel, dialect};
///
/// let model: BooleannetModel = "5: A* = not B or C\n".parse().expect("valid");
/// let rule = model.rules().next().expect("there is one rule");
/// assert_eq!(rule.target().as_str(), "A");
/// assert_eq!(rule.rank(), Some(5));
/// assert_eq!(dialect().print_expression(rule.function()), "not B or C");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Rule {
    pub(crate) target: VariableName,
    pub(crate) rank: Option<u64>,
    pub(crate) function: Expression,
}

impl Rule {
    /// The variable that this rule updates.
    pub fn target(&self) -> &VariableName {
        &self.target
    }

    /// The number before the colon, if there is one. The [documentation of this crate](crate)
    /// describes its meaning.
    pub fn rank(&self) -> Option<u64> {
        self.rank
    }

    /// The update function. The documentation of [`dialect`] says how constants are represented.
    /// When the rule was read from a file, the spans of the expression refer to the text of that
    /// file.
    pub fn function(&self) -> &Expression {
        &self.function
    }
}

impl Display for Rule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(rank) = self.rank {
            write!(f, "{rank}: ")?;
        }
        let function = dialect().print_expression(&self.function);
        write!(f, "{}* = {function}", self.target)
    }
}

/// Checks that `function` can be written to a file and read again. If not, returns the reason.
fn check_function(function: &Expression) -> Result<(), String> {
    if function.depth() > Expression::MAX_DEPTH {
        return Err(format!(
            "more than {} operators contain each other",
            Expression::MAX_DEPTH
        ));
    }
    let text = dialect().print_expression(function);
    match parse_expression(dialect(), &text) {
        Ok(parsed) if parsed.value() == function => Ok(()),
        Ok(_) => Err(format!(
            "`{text}` has a different structure when it is read again"
        )),
        Err(error) => Err(error.first().message().to_owned()),
    }
}

/// A part of the file. Each one is written on its own line.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum Element {
    Rule(Rule),
    /// One or more variables with the same initial value, as in `A = B = True`.
    Initial {
        targets: Vec<VariableName>,
        value: InitialValue,
    },
    /// The text after the `#`.
    Comment(String),
}

/// The content of a file: the rules, the initial values and the comments, in the order of the file.
///
/// The model is written with [`Display`], one line for each of them. A comment that is after a
/// statement in a file is written on its own line before the statement.
///
/// # Example
///
/// This example reads a model, replaces one update function, and writes the result.
///
/// ```
/// use biodivine_lib_io_booleannet::{BooleannetModel, VariableName, dialect};
/// use biodivine_lib_io_core::parse_expression;
///
/// let file = "# The initial state.\nA = B = True\n1: A* = not B\n2: B* = A and B\n";
/// let mut model = BooleannetModel::parse(file).expect("valid").into_value();
///
/// let target = VariableName::new("B").expect("valid");
/// let function = parse_expression(dialect(), "A or B").expect("valid").into_value();
/// model.set_rule(target, function, Some(1)).expect("valid");
///
/// let expected = "# The initial state.\nA = B = True\n1: A* = not B\n1: B* = A or B\n";
/// assert_eq!(model.to_string(), expected);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct BooleannetModel {
    pub(crate) elements: Vec<Element>,
}

impl BooleannetModel {
    /// Creates a model without rules, initial values and comments.
    pub fn new() -> Self {
        Self::default()
    }

    /// Reads a BooleanNet file.
    ///
    /// The result contains the warnings; use [`FromStr`] when they are not needed.
    ///
    /// # Errors
    ///
    /// Returns a [`ParseError`] with the problems of all lines.
    pub fn parse(input: &str) -> Result<Parsed<Self>, ParseError> {
        crate::parser::parse(input)
    }

    /// The variables that have a rule or an initial value, in the order in which these first
    /// appear.
    ///
    /// A variable that only appears in update functions is not included.
    pub fn variables(&self) -> impl Iterator<Item = &VariableName> {
        let mut seen = HashSet::new();
        self.elements
            .iter()
            .flat_map(|element| match element {
                Element::Rule(rule) => slice::from_ref(&rule.target),
                Element::Initial { targets, .. } => targets,
                Element::Comment(_) => &[],
            })
            .filter(move |target| seen.insert(*target))
    }

    /// All rules, in the order of the file.
    pub fn rules(&self) -> impl Iterator<Item = &Rule> {
        self.elements.iter().filter_map(|element| match element {
            Element::Rule(rule) => Some(rule),
            _ => None,
        })
    }

    /// The rules that update `target`, in the order of the file.
    pub fn rules_for(&self, target: &VariableName) -> impl Iterator<Item = &Rule> {
        self.rules().filter(move |rule| &rule.target == target)
    }

    /// The variables with their initial values, in the order of the file. The line `A = B = True`
    /// gives two items.
    pub fn initial_values(&self) -> impl Iterator<Item = (&VariableName, InitialValue)> {
        self.elements
            .iter()
            .filter_map(|element| match element {
                Element::Initial { targets, value } => {
                    Some(targets.iter().map(move |target| (target, *value)))
                }
                _ => None,
            })
            .flatten()
    }

    /// The initial value of `variable`. If there are more of them, this is the last one, because
    /// it replaces the earlier ones.
    pub fn find_initial_value(&self, variable: &VariableName) -> Option<InitialValue> {
        self.initial_values()
            .filter(|(target, _)| *target == variable)
            .map(|(_, value)| value)
            .last()
    }

    /// The comments, in the order of the file. Each is the text after the `#`.
    pub fn comments(&self) -> impl Iterator<Item = &str> {
        self.elements.iter().filter_map(|element| match element {
            Element::Comment(text) => Some(text.as_str()),
            _ => None,
        })
    }

    /// Adds a rule to the end of the model.
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::InvalidFunction`] when the format cannot express the function.
    pub fn add_rule(
        &mut self,
        target: VariableName,
        mut function: Expression,
        rank: Option<u64>,
    ) -> Result<(), ModelError> {
        if let Err(reason) = check_function(&function) {
            return Err(ModelError::InvalidFunction { reason });
        }
        standardize_constants(&mut function);
        self.elements.push(Element::Rule(Rule {
            target,
            rank,
            function,
        }));
        Ok(())
    }

    /// Replaces the first rule of `target`, which keeps its place in the file. If there is no such
    /// rule, this is the same as [`BooleannetModel::add_rule`].
    ///
    /// # Errors
    ///
    /// The same as for [`BooleannetModel::add_rule`].
    pub fn set_rule(
        &mut self,
        target: VariableName,
        function: Expression,
        rank: Option<u64>,
    ) -> Result<(), ModelError> {
        let first = self
            .elements
            .iter()
            .position(|element| matches!(element, Element::Rule(rule) if rule.target == target));
        self.add_rule(target, function, rank)?;
        if let Some(first) = first {
            // This moves the new rule, which is the last one, to the place of the old one.
            self.elements.swap_remove(first);
        }
        Ok(())
    }

    /// Adds an initial value to the end of the model. It replaces the earlier initial values of
    /// `target` in a simulation, but they stay in the model.
    pub fn add_initial_value(&mut self, target: VariableName, value: InitialValue) {
        self.elements.push(Element::Initial {
            targets: vec![target],
            value,
        });
    }

    /// Adds a comment to the end of the model. The text does not include the `#`.
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::InvalidComment`] when the text has more than one line.
    pub fn add_comment(&mut self, text: impl Into<String>) -> Result<(), ModelError> {
        let text = text.into();
        if text.contains(['\n', '\r']) {
            return Err(ModelError::InvalidComment);
        }
        self.elements.push(Element::Comment(text));
        Ok(())
    }

    /// Removes the rule at position `index` of [`BooleannetModel::rules`]. Returns `None` when
    /// there is no such rule.
    pub fn remove_rule(&mut self, index: usize) -> Option<Rule> {
        let is_rule = |element: &Element| matches!(element, Element::Rule(_));
        match self.remove_element(index, is_rule)? {
            Element::Rule(rule) => Some(rule),
            _ => None,
        }
    }

    /// Removes the item at position `index` of [`BooleannetModel::initial_values`]. Returns `None`
    /// when there is no such item. The other variables of the same line keep their values.
    pub fn remove_initial_value(&mut self, index: usize) -> Option<(VariableName, InitialValue)> {
        let mut index = index;
        for position in 0..self.elements.len() {
            let Element::Initial { targets, value } = &mut self.elements[position] else {
                continue;
            };
            if index >= targets.len() {
                index -= targets.len();
                continue;
            }
            let removed = (targets.remove(index), *value);
            if targets.is_empty() {
                self.elements.remove(position);
            }
            return Some(removed);
        }
        None
    }

    /// Removes the comment at position `index` of [`BooleannetModel::comments`]. Returns `None`
    /// when there is no such comment.
    pub fn remove_comment(&mut self, index: usize) -> Option<String> {
        let is_comment = |element: &Element| matches!(element, Element::Comment(_));
        match self.remove_element(index, is_comment)? {
            Element::Comment(text) => Some(text),
            _ => None,
        }
    }

    fn remove_element(
        &mut self,
        index: usize,
        is_counted: impl Fn(&Element) -> bool,
    ) -> Option<Element> {
        let mut counted = (0..self.elements.len()).filter(|&i| is_counted(&self.elements[i]));
        let position = counted.nth(index)?;
        Some(self.elements.remove(position))
    }
}

impl Display for BooleannetModel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for element in &self.elements {
            match element {
                Element::Rule(rule) => writeln!(f, "{rule}")?,
                Element::Initial { targets, value } => {
                    for target in targets {
                        write!(f, "{target} = ")?;
                    }
                    writeln!(f, "{value}")?;
                }
                Element::Comment(text) => writeln!(f, "#{text}")?,
            }
        }
        Ok(())
    }
}

impl FromStr for BooleannetModel {
    type Err = ParseError;

    /// Reads a BooleanNet file and ignores the warnings. See [`BooleannetModel::parse`].
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Ok(Self::parse(s)?.into_value())
    }
}

/// Why a [`BooleannetModel`] or a [`VariableName`] cannot have the given content.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum ModelError {
    /// The text is not a valid name of a variable.
    #[error(
        "expected a name of a variable (letters, digits, `_`, `+` and `-`, not starting with a \
         digit, and not a reserved word), found `{name}`"
    )]
    InvalidName {
        /// The invalid text.
        name: String,
    },
    /// The update function cannot be written to a file and read again.
    #[error("the update function is not valid in this format: {reason}")]
    InvalidFunction {
        /// What is wrong with the function.
        reason: String,
    },
    /// The text of a comment has more than one line.
    #[error("a comment cannot have more than one line")]
    InvalidComment,
}
