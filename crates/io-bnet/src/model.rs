use crate::dialect::dialect;
use crate::function::check_function;
use biodivine_lib_io_core::{Expression, ParseError, Parsed};
use std::collections::HashSet;
use std::fmt::{self, Display};
use std::str::FromStr;

/// The name of a variable (a *gene* in the words of the format).
///
/// A name is a letter or an underscore, followed by letters, digits and underscores (ASCII only).
/// The documentation of the format does not say which names are valid; these are the ones that all
/// common tools can read.
///
/// ```
/// use biodivine_lib_io_bnet::VariableName;
///
/// let name = VariableName::new("Gene_1").expect("a valid name");
/// assert_eq!(name.as_str(), "Gene_1");
/// assert!(VariableName::new("Gene 1").is_err());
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
        if dialect().identifier().matches(&name) {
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

/// A probability together with its text, so that it is written as it was read.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Probability(String);

impl Probability {
    /// Returns `None` when `text` is not a number between 0 and 1.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let value: f64 = text.parse().ok()?;
        (0.0..=1.0).contains(&value).then(|| Self(text.to_owned()))
    }

    fn new(value: f64) -> Result<Self, ModelError> {
        Self::parse(&value.to_string()).ok_or(ModelError::InvalidProbability { value })
    }

    fn value(&self) -> f64 {
        self.0.parse().expect("the text was checked")
    }
}

/// One rule of a model: a variable, its update function, and optionally a probability.
///
/// ```
/// use biodivine_lib_io_bnet::{BnetModel, dialect};
///
/// let model: BnetModel = "targets, factors\nA, !B | C, 0.5\n".parse().expect("valid");
/// let rule = model.rules().next().expect("there is one rule");
/// assert_eq!(rule.target().as_str(), "A");
/// assert_eq!(dialect().print_expression(rule.function()), "!B | C");
/// assert_eq!(rule.probability(), Some(0.5));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Rule {
    pub(crate) target: VariableName,
    pub(crate) function: Expression,
    pub(crate) probability: Option<Probability>,
}

impl Rule {
    fn new(
        target: VariableName,
        function: Expression,
        probability: Option<f64>,
    ) -> Result<Self, ModelError> {
        if let Err(reason) = check_function(&function) {
            return Err(ModelError::InvalidFunction { reason });
        }
        Ok(Self {
            target,
            function,
            probability: probability.map(Probability::new).transpose()?,
        })
    }

    /// The variable that this rule updates.
    pub fn target(&self) -> &VariableName {
        &self.target
    }

    /// The update function. When the rule was read from a file, the spans of the expression refer
    /// to the text of that file.
    pub fn function(&self) -> &Expression {
        &self.function
    }

    /// The probability of this rule, if it has one.
    pub fn probability(&self) -> Option<f64> {
        self.probability.as_ref().map(Probability::value)
    }
}

impl Display for Rule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let function = dialect().print_expression(&self.function);
        write!(f, "{}, {function}", self.target)?;
        if let Some(Probability(text)) = &self.probability {
            write!(f, ", {text}")?;
        }
        Ok(())
    }
}

/// A line of the file after the header.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum Element {
    Rule(Rule),
    /// The text after the `#`.
    Comment(String),
}

/// The variant of the header that a file uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub(crate) struct Header {
    /// The second column is `functions`, not `factors`.
    pub(crate) uses_functions: bool,
    /// There is a third column `probabilities`.
    pub(crate) has_probabilities: bool,
}

impl Display for Header {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match (self.uses_functions, self.has_probabilities) {
            (false, false) => "targets, factors",
            (false, true) => "targets, factors, probabilities",
            (true, false) => "targets, functions",
            (true, true) => "targets, functions, probabilities",
        })
    }
}

/// The content of a `.bnet` file: the rules and the comments, in the order of the file.
///
/// The model is written with [`Display`], one line for each rule and comment. Comments that are
/// before the header in a file are written after it.
///
/// # Example
///
/// This example reads a model, replaces one update function, and writes the result.
///
/// ```
/// use biodivine_lib_io_bnet::{BnetModel, VariableName, dialect};
/// use biodivine_lib_io_core::parse_expression;
///
/// let file = "targets, factors\n# An input.\nA, A\nB, A & !C\nC, B\n";
/// let mut model = BnetModel::parse(file).expect("valid").into_value();
///
/// let target = VariableName::new("B").expect("valid");
/// let function = parse_expression(dialect(), "A | C").expect("valid").into_value();
/// model.set_rule(target, function, None).expect("valid");
///
/// assert_eq!(model.to_string(), "targets, factors\n# An input.\nA, A\nB, A | C\nC, B\n");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct BnetModel {
    pub(crate) header: Header,
    pub(crate) elements: Vec<Element>,
}

impl BnetModel {
    /// Creates a model without rules and comments.
    pub fn new() -> Self {
        Self::default()
    }

    /// Reads a `.bnet` file.
    ///
    /// The result contains the warnings; use [`FromStr`] when they are not needed.
    ///
    /// # Errors
    ///
    /// Returns a [`ParseError`] with the problems of all lines.
    pub fn parse(input: &str) -> Result<Parsed<Self>, ParseError> {
        crate::parser::parse(input)
    }

    /// The variables that have a rule, in the order of their first rules.
    ///
    /// A variable that only appears in update functions is not included.
    pub fn variables(&self) -> impl Iterator<Item = &VariableName> {
        let mut seen = HashSet::new();
        self.rules()
            .map(Rule::target)
            .filter(move |target| seen.insert(*target))
    }

    /// All rules, in the order of the file.
    pub fn rules(&self) -> impl Iterator<Item = &Rule> {
        self.elements.iter().filter_map(|element| match element {
            Element::Rule(rule) => Some(rule),
            Element::Comment(_) => None,
        })
    }

    /// The rules that update `target`, in the order of the file. There can be more than one in a
    /// probabilistic network.
    pub fn rules_for(&self, target: &VariableName) -> impl Iterator<Item = &Rule> {
        self.rules().filter(move |rule| &rule.target == target)
    }

    /// The first rule that updates `target`.
    pub fn find_rule(&self, target: &VariableName) -> Option<&Rule> {
        self.rules_for(target).next()
    }

    /// The comments, in the order of the file. Each is the text after the `#`.
    pub fn comments(&self) -> impl Iterator<Item = &str> {
        self.elements.iter().filter_map(|element| match element {
            Element::Comment(text) => Some(text.as_str()),
            Element::Rule(_) => None,
        })
    }

    /// Adds a rule to the end of the model. A rule with a probability also adds the column
    /// `probabilities` to the header.
    ///
    /// # Errors
    ///
    /// - [`ModelError::InvalidFunction`] when the format cannot express the function;
    /// - [`ModelError::InvalidProbability`] when the probability is not between 0 and 1.
    pub fn add_rule(
        &mut self,
        target: VariableName,
        function: Expression,
        probability: Option<f64>,
    ) -> Result<(), ModelError> {
        let rule = Rule::new(target, function, probability)?;
        self.header.has_probabilities |= rule.probability.is_some();
        self.elements.push(Element::Rule(rule));
        Ok(())
    }

    /// Replaces the first rule of `target`, which keeps its place in the file. If there is no such
    /// rule, this is the same as [`BnetModel::add_rule`].
    ///
    /// # Errors
    ///
    /// The same as for [`BnetModel::add_rule`].
    pub fn set_rule(
        &mut self,
        target: VariableName,
        function: Expression,
        probability: Option<f64>,
    ) -> Result<(), ModelError> {
        let first = self
            .elements
            .iter()
            .position(|element| matches!(element, Element::Rule(rule) if rule.target == target));
        self.add_rule(target, function, probability)?;
        if let Some(first) = first {
            // This moves the new rule, which is the last one, to the place of the old one.
            self.elements.swap_remove(first);
        }
        Ok(())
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

    /// Removes the rule at position `index` of [`BnetModel::rules`]. Returns `None` when there is
    /// no such rule.
    pub fn remove_rule(&mut self, index: usize) -> Option<Rule> {
        let is_rule = |element: &Element| matches!(element, Element::Rule(_));
        match self.remove_element(index, is_rule)? {
            Element::Rule(rule) => Some(rule),
            Element::Comment(_) => None,
        }
    }

    /// Removes the comment at position `index` of [`BnetModel::comments`]. Returns `None` when
    /// there is no such comment.
    pub fn remove_comment(&mut self, index: usize) -> Option<String> {
        let is_comment = |element: &Element| matches!(element, Element::Comment(_));
        match self.remove_element(index, is_comment)? {
            Element::Comment(text) => Some(text),
            Element::Rule(_) => None,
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

impl Display for BnetModel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "{}", self.header)?;
        for element in &self.elements {
            match element {
                Element::Rule(rule) => writeln!(f, "{rule}")?,
                Element::Comment(text) => writeln!(f, "#{text}")?,
            }
        }
        Ok(())
    }
}

impl FromStr for BnetModel {
    type Err = ParseError;

    /// Reads a `.bnet` file and ignores the warnings. See [`BnetModel::parse`].
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Ok(Self::parse(s)?.into_value())
    }
}

/// Why a [`BnetModel`] or a [`VariableName`] cannot have the given content.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum ModelError {
    /// The text is not a valid name of a variable.
    #[error(
        "expected a name of a variable (letters, digits and `_`, not starting with a digit), \
         found `{name}`"
    )]
    InvalidName {
        /// The invalid text.
        name: String,
    },
    /// The update function cannot be written to a `.bnet` file and read again.
    #[error("the update function is not valid in this format: {reason}")]
    InvalidFunction {
        /// What is wrong with the function.
        reason: String,
    },
    /// The probability is not a number between 0 and 1.
    #[error("expected a probability between 0 and 1, found {value}")]
    InvalidProbability {
        /// The invalid value.
        value: f64,
    },
    /// The text of a comment has more than one line.
    #[error("a comment cannot have more than one line")]
    InvalidComment,
}
