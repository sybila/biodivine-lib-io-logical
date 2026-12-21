//! The model: the variables, update rules, initial values and comments of a BooleanNet file.

use std::fmt;
use std::str::FromStr;

use biodivine_lib_io_core::{Expression, Parsed};

/// The name of a variable, exactly as the file writes it.
///
/// The grammar of the format allows the letters, the digits, `_`, `+` and `-`, with a letter,
/// `_`, `+` or `-` first, and the name must not be one of the reserved words `and`, `or`, `not`,
/// `True`, `False` and `Random` (those are keywords, never names). Names with `+` and `-`, such
/// as `Ca2+c` or `IL-2`, are common in BooleanNet files and are kept as written; older readers
/// escaped them, which lost the original name.
///
/// ```
/// use biodivine_lib_io_booleannet::VariableName;
///
/// let name: VariableName = "Ca2+c".parse().expect("a valid name");
/// assert_eq!(name.as_str(), "Ca2+c");
/// assert!("and".parse::<VariableName>().is_err());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct VariableName(String);

impl VariableName {
    /// A name, validated against the grammar of the format: the letters, the digits, `_`, `+`
    /// and `-`, with a letter, `_`, `+` or `-` first, and none of the reserved words.
    ///
    /// This is the validating constructor of the type; [`FromStr`](std::str::FromStr) does the
    /// same, so that `"a".parse::<VariableName>()` and
    /// [`VariableName::new`] are interchangeable.
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::InvalidVariableName`] when the text does not follow the grammar.
    pub fn new(name: &str) -> Result<Self, ModelError> {
        if !is_valid_name(name) {
            return Err(ModelError::InvalidVariableName {
                name: name.to_owned(),
            });
        }
        Ok(Self(name.to_owned()))
    }

    /// The name as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Builds a name without checking it. Used by the lexer, which has already checked.
    pub(crate) fn new_unchecked(name: String) -> Self {
        Self(name)
    }
}

impl fmt::Display for VariableName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for VariableName {
    type Err = ModelError;

    /// Parses a name and checks it against the grammar of the format, so that a model built by
    /// hand prints text that parses back to the same model.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::new(s)
    }
}

/// Whether `name` follows the identifier grammar of the format and is not a reserved word.
fn is_valid_name(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_' || first == '+' || first == '-') {
        return false;
    }
    if !chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '+' || c == '-') {
        return false;
    }
    !matches!(name, "and" | "or" | "not" | "True" | "False" | "Random")
}

/// The initial value of a variable: one of the three literals the format writes.
///
/// `Random` selects the value at random when a simulation starts; the model keeps it as written.
///
/// ```
/// use biodivine_lib_io_booleannet::InitialValue;
///
/// assert_eq!(InitialValue::True.to_string(), "True");
/// assert_eq!(InitialValue::Random.to_string(), "Random");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InitialValue {
    /// The literal `True`.
    True,
    /// The literal `False`.
    False,
    /// The literal `Random`.
    Random,
}

impl InitialValue {
    /// The literal as the format writes it.
    pub(crate) fn as_str(&self) -> &'static str {
        match self {
            InitialValue::True => "True",
            InitialValue::False => "False",
            InitialValue::Random => "Random",
        }
    }

    /// The literal `name`, when it is one of the three.
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        match name {
            "True" => Some(InitialValue::True),
            "False" => Some(InitialValue::False),
            "Random" => Some(InitialValue::Random),
            _ => None,
        }
    }
}

impl fmt::Display for InitialValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One update rule: the variable it updates, its update function, and the rank it was written
/// with.
///
/// The rank is the number before the colon (`5: A* = B` gives `A` rank 5); a rule without a rank
/// has none, and the order of the rules in the file decides the update order. The update function
/// is the shared expression tree of `biodivine-lib-io-core`, printed with the operators `and`,
/// `or` and `not` of the format.
///
/// ```
/// use biodivine_lib_io_booleannet::BooleannetModel;
///
/// let model = BooleannetModel::parse("5: A* = B and C\n")
///     .expect("valid")
///     .into_value();
/// let rule = model.rules().next().expect("one rule");
/// assert_eq!(rule.target().as_str(), "A");
/// assert_eq!(rule.rank(), Some(5));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Rule {
    pub(crate) target: VariableName,
    pub(crate) rank: Option<u64>,
    pub(crate) function: Expression,
}

impl Rule {
    pub(crate) fn new(target: VariableName, rank: Option<u64>, function: Expression) -> Self {
        Self {
            target,
            rank,
            function,
        }
    }

    /// The variable this rule updates.
    pub fn target(&self) -> &VariableName {
        &self.target
    }

    /// The rank of the rule, the number before the colon, when the file wrote one.
    pub fn rank(&self) -> Option<u64> {
        self.rank
    }

    /// The update function, as the shared expression tree.
    pub fn function(&self) -> &Expression {
        &self.function
    }
}

/// A line of the file: an update rule, an initial-value statement, or a comment. Private; the
/// model exposes filtered views.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum Element {
    Rule(Rule),
    /// An initial-value statement. The file may chain several variables into one statement
    /// (`A = B = True` initialises both); the chain is kept as written.
    Initial {
        /// The variables the statement initialises, in the order they were written.
        targets: Vec<VariableName>,
        /// The value they all take.
        value: InitialValue,
    },
    /// The text after the `#`, exactly as written (without trailing whitespace, which the
    /// reference reader strips from every line).
    Comment(String),
}

/// A parsed BooleanNet model: the rules, initial-value statements and comments of the file, in
/// the order the file holds them.
///
/// The order of the file is part of the model: [`BooleannetModel::variables`],
/// [`BooleannetModel::rules`] and [`BooleannetModel::initial_values`] iterate in file order, and
/// nothing about a model depends on the iteration order of a hash container.
///
/// # Example
///
/// ```
/// use biodivine_lib_io_booleannet::{BooleannetModel, InitialValue};
///
/// let model = BooleannetModel::parse(
///     "# an example\nA = B = True\n1: A* = not B\nB* = A and B\n",
/// )
/// .expect("valid")
/// .into_value();
///
/// // Variables are the targets of rules and initial statements, in order of first appearance.
/// let names: Vec<_> = model.variables().map(|v| v.as_str()).collect();
/// assert_eq!(names, ["A", "B"]);
///
/// // The chained statement `A = B = True` initialises both variables.
/// assert_eq!(model.find_initial_value(&"A".parse().unwrap()), Some(InitialValue::True));
/// assert_eq!(model.find_initial_value(&"B".parse().unwrap()), Some(InitialValue::True));
///
/// // Printing gives the file format back, and parsing it again gives the same model.
/// let again = BooleannetModel::parse(&model.to_string())
///     .expect("still valid")
///     .into_value();
/// assert_eq!(again, model);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct BooleannetModel {
    pub(crate) elements: Vec<Element>,
}

impl BooleannetModel {
    /// An empty model: no rules, no initial values, no comments.
    pub fn new() -> Self {
        Self::default()
    }

    /// Parses a BooleanNet file.
    ///
    /// Every problem is reported: the result is an error holding **all** diagnostics of the
    /// input when any of them is an error, and a [`Parsed`] model with the warnings when the
    /// input parses. Parsing recovers at the next line after a bad one.
    pub fn parse(input: &str) -> Result<Parsed<Self>, biodivine_lib_io_core::ParseError> {
        crate::parser::parse(input)
    }

    /// The variables of the model: the targets of the rules and of the initial-value statements,
    /// in the order they first appear in the file, each once.
    ///
    /// A variable that only occurs inside an update function is not a target and does not appear
    /// here; the converter decides what the variable set of a converted model is.
    pub fn variables(&self) -> impl Iterator<Item = &VariableName> {
        Variables {
            model: self,
            index: 0,
            target_index: 0,
            seen: std::collections::HashSet::new(),
        }
    }

    /// All update rules of the model, in file order.
    pub fn rules(&self) -> impl Iterator<Item = &Rule> {
        self.elements.iter().filter_map(|element| match element {
            Element::Rule(rule) => Some(rule),
            _ => None,
        })
    }

    /// The rules that update `target`, in file order. More than one rule for one target is
    /// unusual but legal; the file order decides which comes first.
    pub fn rules_for(&self, target: &VariableName) -> impl Iterator<Item = &Rule> {
        self.rules().filter(move |rule| &rule.target == target)
    }

    /// The initial values of the model, in file order, as `(variable, value)` pairs. A chained
    /// statement (`A = B = True`) yields one pair per variable it initialises.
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

    /// The initial value of `variable`, when the file gives one.
    pub fn find_initial_value(&self, variable: &VariableName) -> Option<InitialValue> {
        self.elements.iter().find_map(|element| match element {
            Element::Initial { targets, value } if targets.iter().any(|t| t == variable) => {
                Some(*value)
            }
            _ => None,
        })
    }

    /// The comments of the model, in file order, each as the text after its `#`.
    pub fn comments(&self) -> impl Iterator<Item = &str> {
        self.elements.iter().filter_map(|element| match element {
            Element::Comment(text) => Some(text.as_str()),
            _ => None,
        })
    }

    /// Appends an update rule.
    ///
    /// The rule is appended after everything the model already holds; use it to build a model
    /// line by line. The `function` must be an expression of the format — the operators `and`,
    /// `or` and `not`, the literals `True`, `False` and `Random`, and names; an expression built
    /// by hand with other operators prints with parentheses around its operands and does not
    /// parse back.
    ///
    /// This never fails.
    pub fn add_rule(&mut self, target: VariableName, function: Expression, rank: Option<u64>) {
        self.elements
            .push(Element::Rule(Rule::new(target, rank, function)));
    }

    /// Sets the rule of a variable: when the target already has a rule, the **first** one is
    /// replaced **in place** — it keeps its position in the file's list — and when it has none,
    /// the rule is appended as [`BooleannetModel::add_rule`] would.
    ///
    /// This is the way to change the update function of an existing variable without the
    /// remove-and-re-add dance that moves it to the end of the list.
    ///
    /// This never fails.
    pub fn set_rule(&mut self, target: VariableName, function: Expression, rank: Option<u64>) {
        if let Some(position) = self.elements.iter().position(
            |element| matches!(element, Element::Rule(existing) if existing.target == target),
        ) {
            self.elements[position] = Element::Rule(Rule::new(target, rank, function));
            return;
        }
        self.add_rule(target, function, rank);
    }

    /// Appends an initial-value statement for one variable.
    ///
    /// This never fails; a chained statement (`A = B = True`) is read as several statements of
    /// one variable each when built by hand, and prints as several lines, which is the same
    /// model.
    pub fn add_initial_value(&mut self, target: VariableName, value: InitialValue) {
        self.elements.push(Element::Initial {
            targets: vec![target],
            value,
        });
    }

    /// Appends a comment with the given text (written after a `#`).
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::NewlineInComment`] when the text contains a line break, which a
    /// BooleanNet comment cannot.
    pub fn add_comment(&mut self, text: &str) -> Result<(), ModelError> {
        if text.contains(['\n', '\r']) {
            return Err(ModelError::NewlineInComment);
        }
        self.elements.push(Element::Comment(text.to_owned()));
        Ok(())
    }

    /// Removes and returns the rule at position `index` of [`BooleannetModel::rules`].
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::IndexOutOfRange`] when there is no such rule.
    pub fn remove_rule(&mut self, index: usize) -> Result<Rule, ModelError> {
        let position = self
            .elements
            .iter()
            .enumerate()
            .filter(|(_, element)| matches!(element, Element::Rule(_)))
            .nth(index)
            .map(|(position, _)| position)
            .ok_or(ModelError::IndexOutOfRange {
                index,
                len: self.rules().count(),
            })?;
        match self.elements.remove(position) {
            Element::Rule(rule) => Ok(rule),
            _ => unreachable!("a rule position held another kind of element"),
        }
    }

    /// Removes and returns the initial value at position `index` of
    /// [`BooleannetModel::initial_values`], as `(variable, value)`.
    ///
    /// When the initial value belongs to a chained statement, the variable is taken out of the
    /// chain; the chain keeps the remaining variables.
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::IndexOutOfRange`] when there is no such initial value.
    pub fn remove_initial_value(
        &mut self,
        index: usize,
    ) -> Result<(VariableName, InitialValue), ModelError> {
        let total = self.initial_values().count();
        // Locate the element and the position of the target inside it.
        let mut seen = 0;
        let mut found: Option<(usize, usize, InitialValue)> = None;
        for (position, element) in self.elements.iter().enumerate() {
            if let Element::Initial { targets, value } = element {
                if index < seen + targets.len() {
                    found = Some((position, index - seen, *value));
                    break;
                }
                seen += targets.len();
            }
        }
        let Some((position, target_index, value)) = found else {
            return Err(ModelError::IndexOutOfRange { index, len: total });
        };
        let target = match &mut self.elements[position] {
            Element::Initial { targets, .. } => targets.remove(target_index),
            _ => unreachable!("the position was found among the initial statements"),
        };
        // An element whose chain is empty no longer holds anything.
        if matches!(&self.elements[position], Element::Initial { targets, .. } if targets.is_empty())
        {
            self.elements.remove(position);
        }
        Ok((target, value))
    }

    /// Removes and returns the comment at position `index` of [`BooleannetModel::comments`], as
    /// its text after the `#`.
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::IndexOutOfRange`] when there is no such comment.
    pub fn remove_comment(&mut self, index: usize) -> Result<String, ModelError> {
        let position = self
            .elements
            .iter()
            .enumerate()
            .filter(|(_, element)| matches!(element, Element::Comment(_)))
            .nth(index)
            .map(|(position, _)| position)
            .ok_or(ModelError::IndexOutOfRange {
                index,
                len: self.comments().count(),
            })?;
        match self.elements.remove(position) {
            Element::Comment(text) => Ok(text),
            _ => unreachable!("a comment position held another kind of element"),
        }
    }
}

/// Helper iterator behind [`BooleannetModel::variables`]: the targets in order of first
/// appearance. The hash set is a lookup only — never iterated — so the iteration order is the
/// file's order.
struct Variables<'a> {
    model: &'a BooleannetModel,
    /// The element being visited.
    index: usize,
    /// The target within that element (an initial-value statement chains several names).
    target_index: usize,
    seen: std::collections::HashSet<&'a str>,
}

impl<'a> Iterator for Variables<'a> {
    type Item = &'a VariableName;

    fn next(&mut self) -> Option<Self::Item> {
        while self.index < self.model.elements.len() {
            let element = &self.model.elements[self.index];
            let targets: &[VariableName] = match element {
                Element::Rule(rule) => std::slice::from_ref(&rule.target),
                Element::Initial { targets, .. } => targets,
                Element::Comment(_) => &[],
            };
            if self.target_index < targets.len() {
                let target = &targets[self.target_index];
                self.target_index += 1;
                if self.seen.insert(target.as_str()) {
                    return Some(target);
                }
            } else {
                self.index += 1;
                self.target_index = 0;
            }
        }
        None
    }
}

/// Why an edit of a [`BooleannetModel`] failed.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum ModelError {
    /// An index passed to a `remove_*` method is not a position of the model.
    IndexOutOfRange {
        /// The index that was passed.
        index: usize,
        /// How many rules, initial values or comments the model holds.
        len: usize,
    },
    /// A comment cannot contain a line break.
    NewlineInComment,
    /// A name does not follow the grammar of the format, or is a reserved word.
    InvalidVariableName {
        /// The name that was passed.
        name: String,
    },
}

impl fmt::Display for ModelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ModelError::IndexOutOfRange { index, len } => {
                write!(
                    f,
                    "there is no element at index {index}; the model holds {len}"
                )
            }
            ModelError::NewlineInComment => {
                write!(f, "a comment cannot contain a line break")
            }
            ModelError::InvalidVariableName { name } => {
                write!(
                    f,
                    "`{name}` is not a valid BooleanNet name: expected a letter, `_`, `+` or \
                     `-` first, then letters, digits, `_`, `+` or `-`, and the name must not be \
                     one of the reserved words `and`, `or`, `not`, `True`, `False`, `Random`"
                )
            }
        }
    }
}

impl std::error::Error for ModelError {}

#[cfg(test)]
mod tests {
    use super::*;
    use biodivine_lib_io_core::Span;

    fn identifier(name: &str) -> Expression {
        Expression::identifier(name, Span::new(0, name.len()))
    }

    #[test]
    fn names_follow_the_grammar() {
        assert!("Ca2+c".parse::<VariableName>().is_ok());
        assert!("IL-2".parse::<VariableName>().is_ok());
        assert!("_x".parse::<VariableName>().is_ok());
        assert!("A_B9".parse::<VariableName>().is_ok());
        assert!("".parse::<VariableName>().is_err());
        assert!("9A".parse::<VariableName>().is_err());
        assert!("A B".parse::<VariableName>().is_err());
        assert!("A.B".parse::<VariableName>().is_err());
        for reserved in ["and", "or", "not", "True", "False", "Random"] {
            assert!(reserved.parse::<VariableName>().is_err(), "{reserved}");
        }
    }

    #[test]
    fn add_and_remove() {
        let mut model = BooleannetModel::new();
        model.add_rule("a".parse().unwrap(), identifier("b"), Some(1));
        model.add_initial_value("b".parse().unwrap(), InitialValue::Random);
        model.add_comment(" a note").unwrap();
        assert_eq!(model.rules().count(), 1);
        assert_eq!(model.initial_values().count(), 1);
        assert_eq!(model.comments().count(), 1);

        let rule = model.remove_rule(0).unwrap();
        assert_eq!(rule.target().as_str(), "a");
        let (name, value) = model.remove_initial_value(0).unwrap();
        assert_eq!(name.as_str(), "b");
        assert_eq!(value, InitialValue::Random);
        assert_eq!(model.remove_comment(0).unwrap(), " a note");

        assert_eq!(
            model.remove_rule(0),
            Err(ModelError::IndexOutOfRange { index: 0, len: 0 })
        );
        assert!(model.add_comment("a\nb").is_err());
    }

    #[test]
    fn remove_initial_value_from_a_chain() {
        let mut model = BooleannetModel::new();
        // `A = B = C = True` as one chained element.
        model.elements.push(Element::Initial {
            targets: vec![
                "a".parse().unwrap(),
                "b".parse().unwrap(),
                "c".parse().unwrap(),
            ],
            value: InitialValue::True,
        });
        let (name, value) = model.remove_initial_value(1).unwrap();
        assert_eq!(name.as_str(), "b");
        assert_eq!(value, InitialValue::True);
        assert_eq!(
            model
                .initial_values()
                .map(|(n, _)| n.as_str().to_owned())
                .collect::<Vec<_>>(),
            ["a", "c"]
        );
        // Removing the last two empties the element.
        model.remove_initial_value(0).unwrap();
        model.remove_initial_value(0).unwrap();
        assert!(model.elements.is_empty());
    }
}

#[cfg(test)]
mod set_rule_tests {
    //! The edit idiom of the format: `set_rule` replaces the first rule of a variable in place,
    //! keeping its position (the remove-and-re-add dance moved it to the end).
    use super::*;
    use biodivine_lib_io_core::Span;

    fn id(name: &str) -> Expression {
        Expression::identifier(name, Span::new(0, name.len()))
    }

    #[test]
    fn set_rule_replaces_in_place() {
        let mut model = BooleannetModel::parse("A* = B\nB* = A\n")
            .expect("valid")
            .into_value();
        model.set_rule(
            "A".parse().unwrap(),
            Expression::prefix("not", id("B")),
            Some(3),
        );
        let written = model.to_string();
        let lines: Vec<&str> = written.lines().collect();
        // The rank prints as its label before the rule: `3: A* = not B`.
        assert!(lines[0].starts_with("3: A* = not B"), "{written}");
        let again = BooleannetModel::parse(&written)
            .expect("valid")
            .into_value();
        assert_eq!(again, model);
        // A variable without a rule gets one appended.
        model.set_rule("C".parse().unwrap(), id("A"), None);
        assert!(
            BooleannetModel::parse(&model.to_string())
                .expect("valid")
                .into_value()
                .rules()
                .any(|r| r.target().as_str() == "C")
        );
    }
}
