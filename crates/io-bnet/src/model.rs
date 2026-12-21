//! The model: variables, rules and comments of a `.bnet` file.

use std::fmt;
use std::str::FromStr;

use biodivine_lib_io_core::{Expression, Parsed};

/// The name of a variable — a *gene*, in the `.bnet` format's own words.
///
/// The name is kept exactly as the file writes it; the format constrains it to non-empty text on
/// one line that is not split by a comma and carries no surrounding whitespace (the parser
/// trims each field, so a name with surrounding whitespace would not survive a print/parse
/// round trip). [`VariableName::new`] (and with it [`FromStr`]) enforces exactly that, so a
/// model built by hand prints text that parses back to the same model; it is the converter's job
/// (not this type's) to check whether a target format can express the name.
///
/// ```
/// use biodivine_lib_io_bnet::VariableName;
///
/// let name = VariableName::new("Gene1").expect("a valid name");
/// assert_eq!(name.as_str(), "Gene1");
///
/// // The comma splits the line into two targets, so this name cannot round-trip:
/// assert!(VariableName::new("a,b").is_err());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct VariableName(String);

impl VariableName {
    /// A name, validated against the grammar of the format: non-empty, free of commas and line
    /// breaks, and without leading or trailing whitespace.
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::InvalidVariableName`] when the text does not round-trip.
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

    /// A name without validation, for the parser (which splits fields and trims them before the
    /// name is built) and other crate-internal paths that have already checked.
    pub(crate) fn new_unchecked(name: String) -> Self {
        Self(name)
    }
}

/// Whether `name` follows the target-field grammar of a `.bnet` file: the parser splits each
/// line at the commas and trims each field, so a name that is empty, contains a comma or a line
/// break, or carries surrounding whitespace does not survive a print/parse round trip.
fn is_valid_name(name: &str) -> bool {
    !name.is_empty() && !name.contains([',', '\n', '\r']) && name.trim() == name
}

impl fmt::Display for VariableName {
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

/// One rule line of a `.bnet` file: a target, its function, and an optional probability.
///
/// A target may carry several rules (a probabilistic network); [`BnetModel::rules_for`] finds
/// them all, in file order.
///
/// ```
/// use biodivine_lib_io_bnet::BnetModel;
///
/// let model = BnetModel::parse("targets, factors\nGene1, !Gene2 | Gene3\n")
///     .expect("valid")
///     .into_value();
/// let rule = model.rules().next().expect("one rule");
/// assert_eq!(rule.target().as_str(), "Gene1");
/// assert_eq!(rule.probability(), None);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Rule {
    target: VariableName,
    function: Expression,
    /// The probability exactly as written, validated to be a number in `[0, 1]` when the rule
    /// was created. Keeping the text makes the model equal to the re-parse of its own printing.
    probability: Option<String>,
}

impl Rule {
    pub(crate) fn new(
        target: VariableName,
        function: Expression,
        probability: Option<String>,
    ) -> Self {
        Self {
            target,
            function,
            probability,
        }
    }

    /// The variable this rule updates.
    pub fn target(&self) -> &VariableName {
        &self.target
    }

    /// The update function, as the shared expression tree.
    pub fn function(&self) -> &Expression {
        &self.function
    }

    /// The probability as it was written, if the rule has one.
    pub(crate) fn probability_text(&self) -> Option<&str> {
        self.probability.as_deref()
    }

    /// The probability of this rule, if it has one.
    ///
    /// The value was validated when the rule was created (parsing or [`BnetModel::add_rule`]),
    /// so this never fails; the text as written is kept separately and printed back unchanged.
    pub fn probability(&self) -> Option<f64> {
        self.probability
            .as_deref()
            .and_then(|text| text.parse().ok())
    }
}

/// A line of the file: either a rule or a comment. Private; the model exposes filtered views.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum Element {
    Rule(Rule),
    /// The text after the `#`, exactly as written.
    Comment(String),
}

/// Which words the header uses. The grammar of the format writes `targets, factors`; its
/// documentation also records `targets, functions`, and a probabilistic file may add a third
/// column `probabilities`. The model keeps what the file says, so that it prints back the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub(crate) struct Header {
    /// `false` for `factors` (the grammar's word), `true` for `functions`.
    pub(crate) functions_word: bool,
    /// Whether the header declares a third column `probabilities`.
    pub(crate) probabilities_column: bool,
}

impl Header {
    pub(crate) fn render(&self) -> String {
        let second = if self.functions_word {
            "functions"
        } else {
            "factors"
        };
        if self.probabilities_column {
            format!("targets, {second}, probabilities")
        } else {
            format!("targets, {second}")
        }
    }
}

/// A parsed `.bnet` model: the header, and the rules and comments of the file in order.
///
/// The order of the file is part of the model: [`BnetModel::rules`] and
/// [`BnetModel::variables`] iterate in the order the file defines, and nothing about a model
/// depends on the iteration order of a hash container.
///
/// # Example
///
/// ```
/// use biodivine_lib_io_bnet::BnetModel;
///
/// let model = BnetModel::parse(
///     "# an example from the format's documentation\ntargets, factors\nGene1, !Gene2 | !Gene3\nGene2, Gene3 & Gene4\nGene3, Gene2 & !Gene1\nGene4, 1\n",
/// )
/// .expect("valid")
/// .into_value();
/// assert_eq!(
///     model.variables().map(|v| v.as_str()).collect::<Vec<_>>(),
///     ["Gene1", "Gene2", "Gene3", "Gene4"],
/// );
/// assert_eq!(
///     model.comments().next(),
///     Some(" an example from the format's documentation"),
/// );
/// // Printing and parsing again gives the same model.
/// let again = BnetModel::parse(&model.to_string())
///     .expect("still valid")
///     .into_value();
/// assert_eq!(again, model);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct BnetModel {
    pub(crate) header: Header,
    pub(crate) elements: Vec<Element>,
}

impl BnetModel {
    /// An empty model: the default header `targets, factors` and no rules or comments.
    pub fn new() -> Self {
        Self::default()
    }

    /// Parses a `.bnet` file.
    ///
    /// Every problem is reported: the result is an error holding **all** diagnostics of the
    /// input when any of them is an error, and a [`Parsed`] model with the warnings when the
    /// input parses. Parsing recovers at the next line after a bad one.
    pub fn parse(input: &str) -> Result<Parsed<Self>, biodivine_lib_io_core::ParseError> {
        crate::parser::parse(input)
    }

    /// The variables of the model: the targets of the rules, in the order they first appear in
    /// the file, each once.
    ///
    /// A variable that only occurs inside a function is not a target and does not appear here;
    /// the converter decides what the variable set of a converted model is.
    pub fn variables(&self) -> impl Iterator<Item = &VariableName> {
        Variables {
            model: self,
            index: 0,
            seen: std::collections::HashSet::new(),
        }
    }

    /// All rules of the model, in file order.
    pub fn rules(&self) -> impl Iterator<Item = &Rule> {
        self.elements.iter().filter_map(|element| match element {
            Element::Rule(rule) => Some(rule),
            Element::Comment(_) => None,
        })
    }

    /// The rules that update `target`, in file order. More than one rule means a probabilistic
    /// network.
    pub fn rules_for(&self, target: &VariableName) -> impl Iterator<Item = &Rule> {
        self.rules().filter(move |rule| &rule.target == target)
    }

    /// The rule that updates `target`, if there is one.
    ///
    /// A valid `.bnet` file has at most one rule per target; when the file repeats a target (a
    /// probabilistic network), this returns the first rule in file order, and
    /// [`BnetModel::rules_for`] returns them all.
    pub fn find_rule(&self, target: &VariableName) -> Option<&Rule> {
        self.rules().find(move |rule| &rule.target == target)
    }

    /// The comments of the model, in file order, each as the text after its `#`.
    pub fn comments(&self) -> impl Iterator<Item = &str> {
        self.elements.iter().filter_map(|element| match element {
            Element::Comment(text) => Some(text.as_str()),
            Element::Rule(_) => None,
        })
    }

    /// Appends a rule.
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::ProbabilityOutOfRange`] when `probability` is not a finite number
    /// in `[0, 1]`.
    pub fn add_rule(
        &mut self,
        target: VariableName,
        function: Expression,
        probability: Option<f64>,
    ) -> Result<(), ModelError> {
        let text = match probability {
            None => None,
            Some(value) if value.is_finite() && (0.0..=1.0).contains(&value) => {
                Some(value.to_string())
            }
            Some(value) => return Err(ModelError::ProbabilityOutOfRange { value }),
        };
        self.elements
            .push(Element::Rule(Rule::new(target, function, text)));
        Ok(())
    }

    /// Sets the rule of a variable: when the target already has a rule, the **first** one is
    /// replaced **in place** — it keeps its position in the file's list — and when it has none,
    /// the rule is appended as [`BnetModel::add_rule`] would.
    ///
    /// This is the way to change the update function of an existing variable without the
    /// remove-and-re-add dance that moves it to the end of the list. A repeated target (a
    /// probabilistic network) keeps its other rules; the format reads the first one as the
    /// function of the variable.
    ///
    /// # Errors
    ///
    /// The same errors as [`BnetModel::add_rule`] (a probability outside `[0, 1]`); replacing
    /// an existing rule cannot fail.
    pub fn set_rule(
        &mut self,
        target: VariableName,
        function: Expression,
        probability: Option<f64>,
    ) -> Result<(), ModelError> {
        let text = match probability {
            None => None,
            Some(value) if value.is_finite() && (0.0..=1.0).contains(&value) => {
                Some(value.to_string())
            }
            Some(value) => return Err(ModelError::ProbabilityOutOfRange { value }),
        };
        if let Some(position) = self.elements.iter().position(
            |element| matches!(element, Element::Rule(existing) if existing.target == target),
        ) {
            self.elements[position] = Element::Rule(Rule::new(target, function, text));
            return Ok(());
        }
        self.elements
            .push(Element::Rule(Rule::new(target, function, text)));
        Ok(())
    }

    /// Appends a comment with the given text (written after a `#`).
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::NewlineInComment`] when the text contains a line break, which a
    /// `.bnet` comment cannot.
    pub fn add_comment(&mut self, text: &str) -> Result<(), ModelError> {
        if text.contains(['\n', '\r']) {
            return Err(ModelError::NewlineInComment);
        }
        self.elements.push(Element::Comment(text.to_owned()));
        Ok(())
    }

    /// Removes and returns the rule at position `index` of [`BnetModel::rules`].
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
            // The position was found among the rules, so this cannot happen.
            Element::Comment(_) => unreachable!("a rule position held a comment"),
        }
    }

    /// Removes and returns the comment at position `index` of [`BnetModel::comments`], as its
    /// text after the `#`.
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
            // The position was found among the comments, so this cannot happen.
            Element::Rule(_) => unreachable!("a comment position held a rule"),
        }
    }
}

/// Helper iterator behind [`BnetModel::variables`]: the targets in order of first appearance.
struct Variables<'a> {
    model: &'a BnetModel,
    index: usize,
    /// Lookup only — never iterated, so the iteration order stays the file's order.
    seen: std::collections::HashSet<&'a str>,
}

impl<'a> Iterator for Variables<'a> {
    type Item = &'a VariableName;

    fn next(&mut self) -> Option<Self::Item> {
        while self.index < self.model.elements.len() {
            let element = &self.model.elements[self.index];
            self.index += 1;
            if let Element::Rule(rule) = element
                && self.seen.insert(rule.target.as_str())
            {
                return Some(&rule.target);
            }
        }
        None
    }
}

/// Why an edit of a [`BnetModel`] failed.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum ModelError {
    /// An index passed to a `remove_*` method is not a position of the model.
    IndexOutOfRange {
        /// The index that was passed.
        index: usize,
        /// How many rules or comments the model holds.
        len: usize,
    },
    /// A probability must be a finite number in `[0, 1]`.
    ProbabilityOutOfRange {
        /// The value that was passed.
        value: f64,
    },
    /// A comment cannot contain a line break.
    NewlineInComment,
    /// A variable name must be non-empty text on one line, without commas and without leading
    /// or trailing whitespace, so that it survives the print/parse round trip.
    InvalidVariableName {
        /// The text that was passed.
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
            ModelError::ProbabilityOutOfRange { value } => {
                write!(f, "the probability {value} is not a number in [0, 1]")
            }
            ModelError::NewlineInComment => {
                write!(f, "a comment cannot contain a line break")
            }
            ModelError::InvalidVariableName { name } => {
                write!(
                    f,
                    "the variable name {name:?} is not a valid .bnet name: it must be non-empty, \
                     free of commas and line breaks, and without surrounding whitespace"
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
    fn add_rule_rejects_an_invalid_probability() {
        let mut model = BnetModel::new();
        assert!(
            model
                .add_rule("a".parse().unwrap(), identifier("b"), Some(1.5))
                .is_err()
        );
        assert!(
            model
                .add_rule("a".parse().unwrap(), identifier("b"), Some(f64::NAN))
                .is_err()
        );
        assert!(
            model
                .add_rule("a".parse().unwrap(), identifier("b"), Some(-0.1))
                .is_err()
        );
        assert!(
            model
                .add_rule("a".parse().unwrap(), identifier("b"), None)
                .is_ok()
        );
        assert!(
            model
                .add_rule("a".parse().unwrap(), identifier("b"), Some(0.5))
                .is_ok()
        );
        assert_eq!(model.rules().count(), 2);
    }

    #[test]
    fn remove_reports_out_of_range() {
        let mut model = BnetModel::new();
        model
            .add_rule("a".parse().unwrap(), identifier("b"), None)
            .unwrap();
        let error = model.remove_rule(1).unwrap_err();
        assert_eq!(error, ModelError::IndexOutOfRange { index: 1, len: 1 });
        let error = model.remove_comment(0).unwrap_err();
        assert_eq!(error, ModelError::IndexOutOfRange { index: 0, len: 0 });
    }

    #[test]
    fn comment_rejects_newlines() {
        let mut model = BnetModel::new();
        assert_eq!(model.add_comment("a\nb"), Err(ModelError::NewlineInComment));
        assert!(model.add_comment("a b").is_ok());
    }
}

#[cfg(test)]
mod name_tests {
    //! AR-3: a `VariableName` cannot be built unvalidated, so every model that can be built by
    //! hand prints text that parses back to the same model.

    use super::*;
    use biodivine_lib_io_core::Span;

    #[test]
    fn invalid_names_are_rejected() {
        for name in ["", "a,b", " a", "a ", "a\nb", "a\r\nb"] {
            assert!(
                VariableName::new(name).is_err(),
                "{name:?} must not be a valid name"
            );
            assert!(name.parse::<VariableName>().is_err());
        }
        for name in ["a", "Gene1", "a b", "β", "a{1}", "a-b"] {
            assert!(
                VariableName::new(name).is_ok(),
                "{name:?} must be a valid name"
            );
        }
    }

    #[test]
    fn a_hand_built_model_round_trips() {
        let mut model = BnetModel::new();
        let target = VariableName::new("a").expect("valid");
        model
            .add_rule(target, Expression::identifier("b", Span::new(0, 1)), None)
            .expect("valid");
        let written = model.to_string();
        let again = BnetModel::parse(&written).expect("valid").into_value();
        assert_eq!(again, model);
    }

    #[test]
    fn find_rule_returns_the_first_rule() {
        let mut model = BnetModel::new();
        model
            .add_rule(
                "a".parse().unwrap(),
                Expression::identifier("b", Span::new(0, 1)),
                Some(0.5),
            )
            .unwrap();
        model
            .add_rule(
                "a".parse().unwrap(),
                Expression::identifier("c", Span::new(0, 1)),
                Some(0.5),
            )
            .unwrap();
        let target: VariableName = "a".parse().unwrap();
        assert_eq!(model.rules_for(&target).count(), 2);
        let found = model.find_rule(&target).expect("found");
        assert_eq!(
            found.function(),
            &Expression::identifier("b", Span::new(0, 1))
        );
        assert!(model.find_rule(&"z".parse().unwrap()).is_none());
    }
}

#[cfg(test)]
mod set_rule_tests {
    //! The edit idiom of the format: `set_rule` replaces the first rule of a target in place,
    //! keeping its position (the remove-and-re-add dance moved it to the end).
    use super::*;
    use biodivine_lib_io_core::Span;

    fn id(name: &str) -> Expression {
        Expression::identifier(name, Span::new(0, name.len()))
    }

    #[test]
    fn set_rule_replaces_in_place_and_keeps_probability() {
        let mut model = BnetModel::parse("targets, factors\na, b\nb, a\n")
            .expect("valid")
            .into_value();
        model
            .set_rule(
                "a".parse().unwrap(),
                Expression::prefix("!", id("b")),
                Some(0.5),
            )
            .expect("replaces");
        let written = model.to_string();
        assert!(written.contains("a, !b, 0.5"), "{written}");
        let again = BnetModel::parse(&written).expect("valid").into_value();
        assert_eq!(again, model);
        // A target without a rule gets one appended.
        model
            .set_rule("c".parse().unwrap(), id("a"), None)
            .expect("appends");
        assert!(model.find_rule(&"c".parse().unwrap()).is_some());
        // A repeated target keeps its other rules; the first is the one replaced.
        let mut probs = BnetModel::parse("targets, factors, probabilities\na, b, 0.5\na, c, 0.5\n")
            .expect("valid")
            .into_value();
        probs
            .set_rule("a".parse().unwrap(), id("d"), Some(0.25))
            .expect("replaces the first");
        assert_eq!(probs.rules_for(&"a".parse().unwrap()).count(), 2);
        let written = probs.to_string();
        assert_eq!(
            BnetModel::parse(&written).expect("valid").into_value(),
            probs
        );
    }
}
