//! The model: variables, regulations, update functions, comments and annotations of a `.aeon`
//! file, in file order.

use std::collections::HashSet;
use std::fmt;
use std::str::FromStr;

use biodivine_lib_io_core::{Expression, Parsed};

use crate::dialect::{is_constant_text, name_chars};

/// The name of a variable.
///
/// The `.aeon` format has **one definition of a name** (defect D13): a non-empty sequence of
/// characters that are Unicode letters or numbers (what `char::is_alphanumeric` accepts), the
/// underscore, or the curly braces `{` and `}`. The same rule covers variable names, regulation
/// endpoints, update-function targets and the names referenced inside update functions; older
/// readers of the format accepted `{}` and non-ASCII names only inside functions, which made
/// `a{1} -> b` invalid while `$a: a{1}` was not. Names may start with a digit.
///
/// A name that reads as one of the constants — `true`, `false`, `0`, `1`, and the legacy
/// `True`, `False` — is not a valid variable name (defect D12): inside an update function such
/// a name is the constant, never the variable.
///
/// ```
/// use biodivine_lib_io_aeon::VariableName;
///
/// let name: VariableName = "v_Gene_1".parse().expect("a plain name");
/// assert_eq!(name.as_str(), "v_Gene_1");
///
/// // Braces and non-ASCII letters are part of the one name rule:
/// assert!("a{1}".parse::<VariableName>().is_ok());
/// assert!("β".parse::<VariableName>().is_ok());
///
/// // Constants are never variable names:
/// assert!("1".parse::<VariableName>().is_err());
/// assert!("true".parse::<VariableName>().is_err());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct VariableName(String);

impl VariableName {
    /// The name of a variable.
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::InvalidName`] when the text is empty, contains a character
    /// outside the name rule, or reads as a constant (see the type's documentation).
    pub fn new(name: &str) -> Result<Self, ModelError> {
        if !is_valid_name(name) {
            return Err(ModelError::InvalidName {
                name: name.to_owned(),
            });
        }
        Ok(Self(name.to_owned()))
    }

    /// The name as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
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

/// Whether `text` is a valid `.aeon` name: non-empty, every character in [`name_chars`], and
/// not one of the constant spellings.
fn is_valid_name(text: &str) -> bool {
    !text.is_empty() && !is_constant_text(text) && text.chars().all(|c| name_chars().contains(c))
}

/// The sign of a regulation: how the source influences the target.
///
/// The `.aeon` format writes the sign in the regulation arrow: `>` is
/// [`Sign::Positive`], `|` is [`Sign::Negative`] and `?` is [`Sign::Unknown`]. The format
/// cannot express a dual sign; the converter of `biodivine-lib-io-logical` maps this enum onto
/// the sign of its common model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Sign {
    /// The source increases the target (`>`).
    Positive,
    /// The source decreases the target (`|`).
    Negative,
    /// The format does not say (`?`).
    Unknown,
}

impl Sign {
    pub(crate) fn symbol(self) -> &'static str {
        match self {
            Sign::Positive => ">",
            Sign::Negative => "|",
            Sign::Unknown => "?",
        }
    }

    pub(crate) fn from_symbol(symbol: char) -> Option<Self> {
        match symbol {
            '>' => Some(Sign::Positive),
            '|' => Some(Sign::Negative),
            '?' => Some(Sign::Unknown),
            _ => None,
        }
    }
}

/// One regulation: a source variable, a target variable, a sign and an observability mark.
///
/// The `.aeon` format's own word for the second mark is *observability*: an **observable**
/// regulation is one where the source *must* have an influence on the outcome of the target's
/// update function in some context; a non-observable one only *can* have such an influence.
/// This is the concept the common model of the workspace calls *essentiality*; the translation
/// is the converter's job, and the format model keeps what the file says.
///
/// The format has no regulation thresholds; the common model's optional threshold is simply
/// absent from every `.aeon` regulation.
///
/// ```
/// use biodivine_lib_io_aeon::{Regulation, Sign, VariableName};
///
/// let a: VariableName = "a".parse().unwrap();
/// let b: VariableName = "b".parse().unwrap();
///
/// let reg = Regulation::new(a.clone(), b.clone(), Sign::Positive);
/// assert_eq!(reg.to_string(), "a -> b");
///
/// let reg = Regulation::unobservable(a, b, Sign::Negative);
/// assert_eq!(reg.to_string(), "a -|? b");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Regulation {
    source: VariableName,
    target: VariableName,
    sign: Sign,
    observable: bool,
}

impl Regulation {
    /// An **observable** regulation `source -sign target`.
    pub fn new(source: VariableName, target: VariableName, sign: Sign) -> Self {
        Self {
            source,
            target,
            sign,
            observable: true,
        }
    }

    /// A **non-observable** regulation `source -sign? target`.
    pub fn unobservable(source: VariableName, target: VariableName, sign: Sign) -> Self {
        Self {
            source,
            target,
            sign,
            observable: false,
        }
    }

    /// The regulated variable. The format's own word is *regulator*.
    pub fn source(&self) -> &VariableName {
        &self.source
    }

    /// The regulating variable.
    pub fn target(&self) -> &VariableName {
        &self.target
    }

    /// The sign of the regulation.
    pub fn sign(&self) -> Sign {
        self.sign
    }

    /// Whether the regulation is observable; see the type's documentation.
    pub fn observable(&self) -> bool {
        self.observable
    }
}

impl fmt::Display for Regulation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let observable = if self.observable { "" } else { "?" };
        write!(
            f,
            "{} -{}{} {}",
            self.source,
            self.sign.symbol(),
            observable,
            self.target
        )
    }
}

/// One update-function line `$target: function` of a `.aeon` file.
///
/// The function is the shared expression tree of `biodivine-lib-io-core`. Its identifiers are
/// variables of the model or names of uninterpreted function parameters — which is which is
/// decided by the model as a whole (a name that is a variable cannot be called, and every use
/// of a function name takes the same number of arguments); the parser of this crate checks that
/// consistency, and the converter reads the result. The spellings `true`, `false`, `0` and `1`
/// are the constants of the format; the legacy spellings `True` and `False` parse with a
/// warning.
///
/// ```
/// use biodivine_lib_io_aeon::{AeonModel, UpdateFunction, VariableName};
///
/// let model = AeonModel::parse("$a: b & !c\n").expect("valid").into_value();
/// let function = model.update_functions().next().expect("one function");
/// assert_eq!(function.target().as_str(), "a");
/// assert_eq!(function.to_string(), "$a: b & !c");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct UpdateFunction {
    target: VariableName,
    function: Expression,
}

impl UpdateFunction {
    /// The update function of `target`, which is the function tree as written.
    pub fn new(target: VariableName, function: Expression) -> Self {
        Self { target, function }
    }

    /// The variable this function updates.
    pub fn target(&self) -> &VariableName {
        &self.target
    }

    /// The update function, as the shared expression tree.
    pub fn function(&self) -> &Expression {
        &self.function
    }
}

impl fmt::Display for UpdateFunction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "${}: ", self.target)?;
        f.write_str(&crate::printer::expression_text(&self.function))
    }
}

/// One `#!` annotation line of a `.aeon` file: a path and a value.
///
/// The path is a sequence of segments; the value is the text that follows the last segment.
/// Both are kept as parsed, so an annotation survives printing: a segment that is not plain
/// `[A-Za-z0-9_]*` is written between backticks, and a value that contains a colon, that would
/// be read as an escape, or that has leading or trailing whitespace, is written between
/// `` #` `` and `` `# ``.
///
/// ```
/// use biodivine_lib_io_aeon::Annotation;
///
/// let annotation = Annotation::new(vec!["layout".to_string()], "10,20").unwrap();
/// assert_eq!(annotation.to_string(), "#!layout:10,20");
///
/// // A value with a colon is escaped so that it parses back to the same annotation:
/// let annotation = Annotation::new(vec!["note".to_string()], "a:b").unwrap();
/// assert_eq!(annotation.to_string(), "#!note:#`a:b`#");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Annotation {
    path: Vec<String>,
    value: String,
}

impl Annotation {
    /// An annotation with the given path segments and value.
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::UnrepresentableText`] when a segment contains a backtick or a
    /// line break, or the value contains a line break: the line format cannot express them.
    pub fn new(path: Vec<String>, value: impl Into<String>) -> Result<Self, ModelError> {
        let value = value.into();
        if value.contains(['\n', '\r']) || path.iter().any(|s| s.contains(['\n', '\r', '`'])) {
            return Err(ModelError::UnrepresentableText);
        }
        Ok(Self { path, value })
    }
}

impl Annotation {
    /// An annotation built by the parser: the segments and the value are already known to be
    /// representable (they come from one line; a scanned segment cannot contain a backtick).
    pub(crate) fn from_parsed(path: Vec<String>, value: &str) -> Self {
        Self {
            path,
            value: value.to_owned(),
        }
    }

    /// The path segments of the annotation, in order. The path may be empty.
    pub fn path(&self) -> &[String] {
        &self.path
    }

    /// The value of the annotation; it may be empty.
    pub fn value(&self) -> &str {
        &self.value
    }
}

impl fmt::Display for Annotation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("#!")?;
        for segment in &self.path {
            let plain = !segment.is_empty()
                && segment
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_');
            if plain {
                f.write_str(segment)?;
            } else {
                f.write_str("`")?;
                f.write_str(segment)?;
                f.write_str("`")?;
            }
            f.write_str(":")?;
        }
        if !self.value.is_empty() && Self::value_needs_escape(&self.value) {
            f.write_str("#`")?;
            f.write_str(&self.value)?;
            f.write_str("`#")?;
        } else {
            f.write_str(&self.value)?;
        }
        Ok(())
    }
}

impl Annotation {
    /// Whether a value must be written between `` #` `` and `` `# `` so that it parses back to
    /// itself: when it contains a colon (which would read as a path separator), when it already
    /// looks like an escape sequence (which would be unwrapped), or when it has leading or
    /// trailing whitespace (which the reader trims away). Only called for a non-empty value.
    fn value_needs_escape(value: &str) -> bool {
        if value.contains(':') || (value.starts_with("#`") && value.ends_with("`#")) {
            return true;
        }
        let first = value.chars().next();
        let last = value.chars().last();
        first.is_none_or(char::is_whitespace) || last.is_none_or(char::is_whitespace)
    }
}

/// A line of the file: a regulation, an update function, a comment or an annotation.
/// Private; the model exposes filtered views.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum Element {
    Regulation(Regulation),
    UpdateFunction(UpdateFunction),
    /// The text after the `#`, exactly as written (a `#!` line is an annotation, not a
    /// comment).
    Comment(String),
    Annotation(Annotation),
}

/// A parsed `.aeon` model: the regulations, update functions, comments and annotations of the
/// file, **in file order**.
///
/// The order of the file is part of the model and nothing about it depends on the iteration
/// order of a hash container. The variables of the model are the endpoints of the regulations
/// and the targets of the update functions, in the order they first appear; a name that occurs
/// only inside a function is not a variable but a name of an uninterpreted function parameter
/// (the parser has checked that every use of such a name is consistent).
///
/// Multi-valued variables are outside the scope of this crate: the format it reads is the
/// Boolean one, and nothing in the model assumes or forbids more than the file says.
///
/// # Example
///
/// ```
/// use biodivine_lib_io_aeon::{AeonModel, Sign};
///
/// let model = AeonModel::parse(
///     "# an example\n#! layout : v_a : 10,20\nv_a -> v_b\nv_b -|? v_a\nv_b -> v_c\n$v_a: v_b & !v_c\n$v_b: v_c\n",
/// )
/// .expect("valid")
/// .into_value();
///
/// let names: Vec<_> = model.variables().map(|v| v.as_str()).collect();
/// assert_eq!(names, ["v_a", "v_b", "v_c"]);
/// assert_eq!(model.regulations().count(), 3);
/// assert_eq!(model.comments().next(), Some(" an example"));
///
/// // Printing gives the file format back, and parsing it again gives the same model.
/// let again = AeonModel::parse(&model.to_string()).expect("still valid").into_value();
/// assert_eq!(again, model);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct AeonModel {
    pub(crate) elements: Vec<Element>,
}

impl AeonModel {
    /// An empty model.
    pub fn new() -> Self {
        Self::default()
    }

    /// Parses a `.aeon` file.
    ///
    /// Every problem is reported: the result is an error holding **all** diagnostics of the
    /// input when any of them is an error, and a [`Parsed`] model with the warnings when the
    /// input parses. Parsing recovers at the next line after a bad one.
    pub fn parse(input: &str) -> Result<Parsed<Self>, biodivine_lib_io_core::ParseError> {
        crate::parser::parse(input)
    }

    /// The variables of the model: the endpoints of the regulations and the targets of the
    /// update functions, in the order they first appear in the file, each once.
    pub fn variables(&self) -> impl Iterator<Item = &VariableName> {
        Variables {
            model: self,
            index: 0,
            phase: 0,
            seen: HashSet::new(),
        }
    }

    /// All regulations of the model, in file order.
    pub fn regulations(&self) -> impl Iterator<Item = &Regulation> {
        self.elements.iter().filter_map(|element| match element {
            Element::Regulation(regulation) => Some(regulation),
            _ => None,
        })
    }

    /// All update functions of the model, in file order.
    pub fn update_functions(&self) -> impl Iterator<Item = &UpdateFunction> {
        self.elements.iter().filter_map(|element| match element {
            Element::UpdateFunction(function) => Some(function),
            _ => None,
        })
    }

    /// The update function of `target`, if the model has one.
    pub fn find_update_function(&self, target: &VariableName) -> Option<&UpdateFunction> {
        self.update_functions().find(|f| &f.target == target)
    }

    /// The comments of the model, in file order, each as the text after its `#`.
    pub fn comments(&self) -> impl Iterator<Item = &str> {
        self.elements.iter().filter_map(|element| match element {
            Element::Comment(text) => Some(text.as_str()),
            _ => None,
        })
    }

    /// The annotations of the model, in file order.
    pub fn annotations(&self) -> impl Iterator<Item = &Annotation> {
        self.elements.iter().filter_map(|element| match element {
            Element::Annotation(annotation) => Some(annotation),
            _ => None,
        })
    }

    /// Appends a regulation.
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::DuplicateRegulation`] when the model already regulates the same
    /// target from the same source: the format allows one regulation per ordered pair.
    pub fn add_regulation(&mut self, regulation: Regulation) -> Result<(), ModelError> {
        if self
            .regulations()
            .any(|r| r.source == regulation.source && r.target == regulation.target)
        {
            return Err(ModelError::DuplicateRegulation {
                source: regulation.source.to_string(),
                target: regulation.target.to_string(),
            });
        }
        self.elements.push(Element::Regulation(regulation));
        Ok(())
    }

    /// Appends an update function.
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::DuplicateUpdateFunction`] when the target already has a function,
    /// or the clash the parser reports for a file — a name that is both a variable and a called
    /// function, a function name used with two different numbers of arguments, or a call of a
    /// constant name — as [`ModelError::VariableFunctionClash`],
    /// [`ModelError::InconsistentFunctionArity`] or [`ModelError::ConstantName`].
    pub fn add_update_function(&mut self, function: UpdateFunction) -> Result<(), ModelError> {
        if self.find_update_function(&function.target).is_some() {
            return Err(ModelError::DuplicateUpdateFunction {
                target: function.target.to_string(),
            });
        }
        let variables: HashSet<&str> = self.variables().map(|v| v.as_str()).collect();
        crate::parser::check_function_consistency(&function, &variables)?;
        self.elements.push(Element::UpdateFunction(function));
        Ok(())
    }

    /// Sets the update function of a variable: when the target already has a function, it is
    /// replaced **in place** — the function keeps its position in the file's list — and when it
    /// has none, the function is appended as [`AeonModel::add_update_function`] would.
    ///
    /// This is the way to change the update function of an existing variable without the
    /// remove-and-re-add dance that moves it to the end of the list.
    ///
    /// # Errors
    ///
    /// The same errors as [`AeonModel::add_update_function`] (a name that is both a variable
    /// and a called function, a function name used with two different numbers of arguments, or
    /// a call of a constant name); replacing an existing function cannot fail.
    pub fn set_update_function(&mut self, function: UpdateFunction) -> Result<(), ModelError> {
        if let Some(position) = self
            .elements
            .iter()
            .position(|element| {
                matches!(element, Element::UpdateFunction(existing) if existing.target == function.target)
            })
        {
            self.elements[position] = Element::UpdateFunction(function);
            return Ok(());
        }
        self.add_update_function(function)
    }

    /// Appends a comment with the given text (written after a `#`).
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::NewlineInText`] when the text contains a line break, and
    /// [`ModelError::InvalidComment`] when the text starts with `!`: the line would be written
    /// as a `#!` annotation and would not parse back as a comment.
    pub fn add_comment(&mut self, text: &str) -> Result<(), ModelError> {
        if text.contains(['\n', '\r']) {
            return Err(ModelError::NewlineInText);
        }
        if text.starts_with('!') {
            return Err(ModelError::InvalidComment {
                text: text.to_owned(),
            });
        }
        self.elements.push(Element::Comment(text.to_owned()));
        Ok(())
    }

    /// Appends an annotation. Unlike [`AeonModel::add_regulation`] and its siblings this cannot
    /// fail, so it does not return a `Result`: an annotation has no cross-line invariant — it
    /// is one line of text under a `#!` — and an annotation that cannot be written as one line
    /// is refused when it is constructed ([`Annotation::new`]), not when it is added.
    pub fn add_annotation(&mut self, annotation: Annotation) {
        self.elements.push(Element::Annotation(annotation));
    }

    /// Removes and returns the regulation at position `index` of [`AeonModel::regulations`].
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::IndexOutOfRange`] when there is no such regulation.
    pub fn remove_regulation(&mut self, index: usize) -> Result<Regulation, ModelError> {
        let position = self.element_position(self.regulations().count(), index, |element| {
            matches!(element, Element::Regulation(_))
        })?;
        match self.elements.remove(position) {
            Element::Regulation(regulation) => Ok(regulation),
            _ => unreachable!("the position was found among the regulations"),
        }
    }

    /// Removes and returns the update function at position `index` of
    /// [`AeonModel::update_functions`].
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::IndexOutOfRange`] when there is no such update function.
    pub fn remove_update_function(&mut self, index: usize) -> Result<UpdateFunction, ModelError> {
        let position =
            self.element_position(self.update_functions().count(), index, |element| {
                matches!(element, Element::UpdateFunction(_))
            })?;
        match self.elements.remove(position) {
            Element::UpdateFunction(function) => Ok(function),
            _ => unreachable!("the position was found among the update functions"),
        }
    }

    /// Removes and returns the comment at position `index` of [`AeonModel::comments`], as its
    /// text after the `#`.
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::IndexOutOfRange`] when there is no such comment.
    pub fn remove_comment(&mut self, index: usize) -> Result<String, ModelError> {
        let position = self.element_position(self.comments().count(), index, |element| {
            matches!(element, Element::Comment(_))
        })?;
        match self.elements.remove(position) {
            Element::Comment(text) => Ok(text),
            _ => unreachable!("the position was found among the comments"),
        }
    }

    /// Removes and returns the annotation at position `index` of [`AeonModel::annotations`].
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::IndexOutOfRange`] when there is no such annotation.
    pub fn remove_annotation(&mut self, index: usize) -> Result<Annotation, ModelError> {
        let position = self.element_position(self.annotations().count(), index, |element| {
            matches!(element, Element::Annotation(_))
        })?;
        match self.elements.remove(position) {
            Element::Annotation(annotation) => Ok(annotation),
            _ => unreachable!("the position was found among the annotations"),
        }
    }

    /// The position in `elements` of the `index`-th element matching `matches`, or
    /// `IndexOutOfRange`.
    fn element_position(
        &self,
        len: usize,
        index: usize,
        matches: fn(&Element) -> bool,
    ) -> Result<usize, ModelError> {
        if index >= len {
            return Err(ModelError::IndexOutOfRange { index, len });
        }
        self.elements
            .iter()
            .enumerate()
            .filter(|(_, element)| matches(element))
            .nth(index)
            .map(|(position, _)| position)
            .ok_or(ModelError::IndexOutOfRange { index, len })
    }
}

/// Helper iterator behind [`AeonModel::variables`]: the names in order of first appearance.
struct Variables<'a> {
    model: &'a AeonModel,
    index: usize,
    /// Where a regulation has been processed up to: 0 — nothing yet, 1 — the source was
    /// offered, 2 — done with this element.
    phase: usize,
    /// Lookup only — never iterated, so the iteration order stays the file's order.
    seen: HashSet<&'a str>,
}

impl<'a> Iterator for Variables<'a> {
    type Item = &'a VariableName;

    fn next(&mut self) -> Option<Self::Item> {
        while self.index < self.model.elements.len() {
            let element = &self.model.elements[self.index];
            match element {
                Element::Regulation(regulation) => {
                    // The source first, then the target; both belong to this element, so the
                    // index moves only after the target was offered.
                    if self.phase == 0 {
                        self.phase = 1;
                        if self.seen.insert(regulation.source.as_str()) {
                            return Some(&regulation.source);
                        }
                        continue;
                    }
                    self.phase = 0;
                    self.index += 1;
                    if self.seen.insert(regulation.target.as_str()) {
                        return Some(&regulation.target);
                    }
                }
                Element::UpdateFunction(function) => {
                    self.phase = 0;
                    self.index += 1;
                    if self.seen.insert(function.target.as_str()) {
                        return Some(&function.target);
                    }
                }
                _ => {
                    self.phase = 0;
                    self.index += 1;
                }
            }
        }
        None
    }
}

/// Why an edit of a model failed, or why a name is not a name.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum ModelError {
    /// The text is not a valid `.aeon` name: it is empty, a character is outside the name rule
    /// (Unicode letters and numbers, `_`, `{`, `}`), or it reads as a constant (`true`, `false`,
    /// `0`, `1`, and the legacy `True`, `False`).
    InvalidName {
        /// The offending text.
        name: String,
    },
    /// The model already has a regulation with the same source and target.
    DuplicateRegulation {
        /// The source of the new regulation.
        source: String,
        /// The target of the new regulation.
        target: String,
    },
    /// The target already has an update function.
    DuplicateUpdateFunction {
        /// The target of the new function.
        target: String,
    },
    /// A name that is a variable is called as a function; in `.aeon` a name is either a
    /// variable or an uninterpreted function, never both.
    VariableFunctionClash {
        /// The offending name.
        name: String,
    },
    /// A function name is used with two different numbers of arguments (a bare use counts as
    /// zero).
    InconsistentFunctionArity {
        /// The offending name.
        name: String,
        /// The argument counts found, in order of first appearance.
        arities: Vec<usize>,
    },
    /// A constant spelling (`true`, `false`, `0`, `1`, `True`, `False`) was used as a function
    /// name.
    ConstantName {
        /// The offending name.
        name: String,
    },
    /// An index passed to a `remove_*` method is not a position of the model.
    IndexOutOfRange {
        /// The index that was passed.
        index: usize,
        /// How many elements of that kind the model holds.
        len: usize,
    },
    /// A comment or an annotation cannot contain a line break.
    NewlineInText,
    /// A comment whose text starts with `!` would be written as a `#!` annotation line, so it
    /// cannot parse back as a comment.
    InvalidComment {
        /// The text that was passed.
        text: String,
    },
    /// An annotation path segment or value contains text the line format cannot express (a
    /// backtick in a segment, a line break anywhere).
    UnrepresentableText,
}

impl fmt::Display for ModelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ModelError::InvalidName { name } => write!(
                f,
                "`{name}` is not a valid .aeon name: expected a non-empty text of letters, \
                 digits, `_`, `{{` and `}}` that is not one of the constants `true`, `false`, \
                 `0`, `1`"
            ),
            ModelError::DuplicateRegulation { source, target } => write!(
                f,
                "the model already regulates `{target}` from `{source}`; the format allows one \
                 regulation per ordered pair"
            ),
            ModelError::DuplicateUpdateFunction { target } => {
                write!(f, "`{target}` already has an update function")
            }
            ModelError::VariableFunctionClash { name } => write!(
                f,
                "`{name}` is a variable and is called as a function; a name is either a \
                 variable or an uninterpreted function, never both"
            ),
            ModelError::InconsistentFunctionArity { name, arities } => write!(
                f,
                "the function name `{name}` is used with {} argument{}; every use of a function \
                 name must take the same number of arguments",
                arities
                    .iter()
                    .map(usize::to_string)
                    .collect::<Vec<_>>()
                    .join(", "),
                if arities.len() == 1 { "" } else { "s" },
            ),
            ModelError::ConstantName { name } => write!(
                f,
                "`{name}` is one of the constants of the format and cannot be a function name"
            ),
            ModelError::IndexOutOfRange { index, len } => {
                write!(
                    f,
                    "there is no element at index {index}; the model holds {len}"
                )
            }
            ModelError::NewlineInText => {
                write!(f, "a comment or an annotation cannot contain a line break")
            }
            ModelError::InvalidComment { text } => write!(
                f,
                "a comment whose text starts with `!` (`{text}`) would be written as a `#!` \
                 annotation line and could not parse back as a comment"
            ),
            ModelError::UnrepresentableText => write!(
                f,
                "the annotation cannot be written as one line: a path segment contains a \
                 backtick or a line break, or the value contains a line break"
            ),
        }
    }
}

impl std::error::Error for ModelError {}

#[cfg(test)]
mod tests {
    use super::*;
    use biodivine_lib_io_core::{Expression, Span};

    fn identifier(name: &str) -> Expression {
        Expression::identifier(name, Span::new(0, name.len()))
    }

    #[test]
    fn variable_names_follow_the_one_name_rule() {
        assert!("v_a".parse::<VariableName>().is_ok());
        assert!("_x".parse::<VariableName>().is_ok());
        assert!("123".parse::<VariableName>().is_ok());
        assert!("a{1}".parse::<VariableName>().is_ok());
        assert!("β".parse::<VariableName>().is_ok());
        assert!("".parse::<VariableName>().is_err());
        assert!("a-b".parse::<VariableName>().is_err());
        assert!("a b".parse::<VariableName>().is_err());
        // Defect D12: a constant spelling is never a variable name.
        for text in ["1", "0", "true", "false", "True", "False"] {
            assert_eq!(
                text.parse::<VariableName>(),
                Err(ModelError::InvalidName {
                    name: text.to_owned()
                }),
                "`{text}` must not be a variable name"
            );
        }
    }

    #[test]
    fn regulations_render_both_marks() {
        let a: VariableName = "a".parse().unwrap();
        let b: VariableName = "b".parse().unwrap();
        assert_eq!(
            Regulation::new(a.clone(), b.clone(), Sign::Positive).to_string(),
            "a -> b"
        );
        assert_eq!(
            Regulation::new(a.clone(), b.clone(), Sign::Negative).to_string(),
            "a -| b"
        );
        assert_eq!(
            Regulation::new(a.clone(), b.clone(), Sign::Unknown).to_string(),
            "a -? b"
        );
        assert_eq!(
            Regulation::unobservable(a.clone(), b.clone(), Sign::Positive).to_string(),
            "a ->? b"
        );
        assert_eq!(
            Regulation::unobservable(a.clone(), b.clone(), Sign::Negative).to_string(),
            "a -|? b"
        );
        assert_eq!(
            Regulation::unobservable(a, b, Sign::Unknown).to_string(),
            "a -?? b"
        );
    }

    #[test]
    fn annotations_escape_what_the_reader_would_change() {
        let plain = Annotation::new(vec!["layout".to_string()], "10,20").unwrap();
        assert_eq!(plain.to_string(), "#!layout:10,20");

        let colon = Annotation::new(vec!["note".to_string()], "a:b").unwrap();
        assert_eq!(colon.to_string(), "#!note:#`a:b`#");

        let whitespace = Annotation::new(vec![], " x ").unwrap();
        assert_eq!(whitespace.to_string(), "#!#` x `#");

        let empty = Annotation::new(vec!["is_multivalued".to_string()], "").unwrap();
        assert_eq!(empty.to_string(), "#!is_multivalued:");

        let nothing = Annotation::new(vec![], "").unwrap();
        assert_eq!(nothing.to_string(), "#!");

        let backticked = Annotation::new(vec!["a:b".to_string()], "v").unwrap();
        assert_eq!(backticked.to_string(), "#!`a:b`:v");
    }

    #[test]
    fn backticks_and_newlines_are_refused() {
        assert!(Annotation::new(vec!["a`b".to_string()], "v").is_err());
        assert!(Annotation::new(vec!["a".to_string()], "v\nw").is_err());
    }

    #[test]
    fn remove_reports_out_of_range() {
        let mut model = AeonModel::new();
        let error = model.remove_regulation(0).unwrap_err();
        assert_eq!(error, ModelError::IndexOutOfRange { index: 0, len: 0 });
        let error = model.remove_update_function(0).unwrap_err();
        assert_eq!(error, ModelError::IndexOutOfRange { index: 0, len: 0 });
        let error = model.remove_comment(0).unwrap_err();
        assert_eq!(error, ModelError::IndexOutOfRange { index: 0, len: 0 });
        let error = model.remove_annotation(0).unwrap_err();
        assert_eq!(error, ModelError::IndexOutOfRange { index: 0, len: 0 });
    }

    #[test]
    fn duplicates_are_refused_when_editing() {
        let mut model = AeonModel::new();
        let a: VariableName = "a".parse().unwrap();
        let b: VariableName = "b".parse().unwrap();
        model
            .add_regulation(Regulation::new(a.clone(), b.clone(), Sign::Positive))
            .unwrap();
        assert!(
            model
                .add_regulation(Regulation::new(a.clone(), b, Sign::Negative))
                .is_err()
        );

        model
            .add_update_function(UpdateFunction::new(a.clone(), identifier("b")))
            .unwrap();
        assert!(
            model
                .add_update_function(UpdateFunction::new(a, identifier("b")))
                .is_err()
        );
    }

    #[test]
    fn add_update_function_checks_the_name_consistency() {
        let mut model = AeonModel::new();
        let a: VariableName = "a".parse().unwrap();
        let b: VariableName = "b".parse().unwrap();
        model
            .add_regulation(Regulation::new(a.clone(), b.clone(), Sign::Positive))
            .unwrap();
        // `a` is a variable, so calling it clashes.
        let clash = Expression::call("a", vec![identifier("b")], Span::new(0, 5));
        assert!(
            model
                .add_update_function(UpdateFunction::new(b.clone(), clash))
                .is_err()
        );
        // Two arities of one function name clash.
        let two = Expression::infix(
            Expression::call("p", vec![identifier("a")], Span::new(0, 5)),
            "&",
            Expression::call(
                "p",
                vec![identifier("a"), identifier("b")],
                Span::new(6, 12),
            ),
        );
        assert!(
            model
                .add_update_function(UpdateFunction::new(b.clone(), two))
                .is_err()
        );
        // A consistent use is fine.
        let fine = Expression::call("p", vec![identifier("a"), identifier("b")], Span::new(0, 7));
        assert!(
            model
                .add_update_function(UpdateFunction::new(b, fine))
                .is_ok()
        );
    }
}

#[cfg(test)]
mod set_tests {
    //! The edit idiom of the format: `set_update_function` replaces a function in place, so the
    //! order of the file's list does not change under an edit (the remove-and-re-add dance did).
    use super::*;
    use biodivine_lib_io_core::{Expression, Span};

    fn id(name: &str) -> Expression {
        Expression::identifier(name, Span::new(0, name.len()))
    }

    #[test]
    fn set_update_function_replaces_in_place() {
        let mut model = AeonModel::parse("a -> b\n$a: c\n$b: a\n")
            .expect("valid")
            .into_value();
        let target = VariableName::new("a").expect("valid");
        model
            .set_update_function(UpdateFunction::new(
                target.clone(),
                Expression::prefix("!", id("c")),
            ))
            .expect("replaces");
        // The function of `a` is still the FIRST function of the file.
        let written = model.to_string();
        assert!(
            written.lines().position(|l| l.starts_with("$a:")).unwrap()
                < written.lines().position(|l| l.starts_with("$b:")).unwrap(),
            "{written}"
        );
        assert_eq!(
            model.find_update_function(&target).expect("a").function(),
            &Expression::prefix("!", id("c"))
        );
        // A target without a function gets one appended.
        model
            .set_update_function(UpdateFunction::new(
                VariableName::new("b2").expect("valid"),
                id("a"),
            ))
            .expect("appends");
        assert!(
            model
                .find_update_function(&VariableName::new("b2").expect("valid"))
                .is_some()
        );
        // The written model parses back to itself.
        assert_eq!(
            AeonModel::parse(&model.to_string())
                .expect("valid")
                .into_value(),
            model
        );
    }
}
