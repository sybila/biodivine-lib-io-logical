use crate::dialect::dialect;
use crate::function::check_function;
use crate::symbols::{Problem, Symbols};
use crate::{Annotation, ModelError, Regulation, VariableName};
use biodivine_lib_io_core::{Expression, ParseError, Parsed};
use std::collections::HashSet;
use std::fmt::{self, Display};
use std::hash::{Hash, Hasher};
use std::str::FromStr;

/// An update function together with the variable that it updates.
///
/// A name in the function is a variable if the model has such a variable (see
/// [`AeonModel::variables`]), a constant (`true`, `false`, `0`, `1`, `True` or `False`), or an
/// uninterpreted function without arguments.
///
/// ```
/// use biodivine_lib_io_aeon::{AeonModel, dialect};
///
/// let model: AeonModel = "$a: b & !f(c)\n".parse().expect("valid");
/// let function = model.update_functions().next().expect("there is one function");
/// assert_eq!(function.target().as_str(), "a");
/// assert_eq!(dialect().print_expression(function.function()), "b & !f(c)");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct UpdateFunction {
    pub(crate) target: VariableName,
    pub(crate) function: Expression,
}

impl UpdateFunction {
    /// The variable that this function updates.
    pub fn target(&self) -> &VariableName {
        &self.target
    }

    /// The update function. When it was read from a file, the spans of the expression refer to the
    /// text of that file.
    pub fn function(&self) -> &Expression {
        &self.function
    }
}

impl Display for UpdateFunction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let function = dialect().print_expression(&self.function);
        write!(f, "${}: {function}", self.target)
    }
}

/// A line of the file.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum Element {
    Regulation(Regulation),
    Function(UpdateFunction),
    /// The text after the `#`.
    Comment(String),
    Annotation(Annotation),
}

impl Element {
    fn as_regulation(&self) -> Option<&Regulation> {
        match self {
            Element::Regulation(regulation) => Some(regulation),
            _ => None,
        }
    }

    fn as_function(&self) -> Option<&UpdateFunction> {
        match self {
            Element::Function(function) => Some(function),
            _ => None,
        }
    }

    fn as_comment(&self) -> Option<&String> {
        match self {
            Element::Comment(text) => Some(text),
            _ => None,
        }
    }

    fn as_annotation(&self) -> Option<&Annotation> {
        match self {
            Element::Annotation(annotation) => Some(annotation),
            _ => None,
        }
    }
}

/// The content of an `.aeon` file: regulations, update functions, comments and annotations, in the
/// order of the file.
///
/// The model is written with [`Display`], one line for each item.
///
/// # Example
///
/// This example reads a model, replaces one update function, and writes the result.
///
/// ```
/// use biodivine_lib_io_aeon::{AeonModel, VariableName, dialect};
/// use biodivine_lib_io_core::parse_expression;
///
/// let file = "# A toggle.\na -| b\nb -| a\n$a: !b\n$b: !a\n";
/// let mut model = AeonModel::parse(file).expect("valid").into_value();
///
/// let target = VariableName::new("a").expect("valid");
/// let function = parse_expression(dialect(), "f(b)").expect("valid").into_value();
/// model.set_update_function(target, function).expect("valid");
///
/// assert_eq!(model.to_string(), "# A toggle.\na -| b\nb -| a\n$a: f(b)\n$b: !a\n");
/// ```
#[derive(Debug, Clone, Default)]
pub struct AeonModel {
    elements: Vec<Element>,
    /// Always describes `elements`.
    symbols: Symbols,
}

impl AeonModel {
    /// Creates an empty model.
    pub fn new() -> Self {
        Self::default()
    }

    /// Reads an `.aeon` file.
    ///
    /// The result contains the warnings; use [`FromStr`] when they are not needed.
    ///
    /// # Errors
    ///
    /// Returns a [`ParseError`] with the problems of all lines.
    pub fn parse(input: &str) -> Result<Parsed<Self>, ParseError> {
        crate::parser::parse(input)
    }

    /// The variables, in the order in which they first appear in the file.
    ///
    /// A variable is the source or target of a regulation, or the target of an update function.
    /// Any other name in an update function is an uninterpreted function.
    pub fn variables(&self) -> impl Iterator<Item = &VariableName> {
        let mut seen = HashSet::new();
        self.elements
            .iter()
            .flat_map(|element| match element {
                Element::Regulation(item) => [Some(item.source()), Some(item.target())],
                Element::Function(item) => [Some(item.target()), None],
                Element::Comment(_) | Element::Annotation(_) => [None, None],
            })
            .flatten()
            .filter(move |name| seen.insert(*name))
    }

    /// The regulations, in the order of the file.
    pub fn regulations(&self) -> impl Iterator<Item = &Regulation> {
        self.elements.iter().filter_map(Element::as_regulation)
    }

    /// The update functions, in the order of the file.
    pub fn update_functions(&self) -> impl Iterator<Item = &UpdateFunction> {
        self.elements.iter().filter_map(Element::as_function)
    }

    /// The update function of `target`. A variable does not need to have one.
    pub fn find_update_function(&self, target: &VariableName) -> Option<&UpdateFunction> {
        self.update_functions().find(|item| &item.target == target)
    }

    /// The comments, in the order of the file. Each is the text after the `#`.
    pub fn comments(&self) -> impl Iterator<Item = &str> {
        let comments = self.elements.iter().filter_map(Element::as_comment);
        comments.map(String::as_str)
    }

    /// The annotations, in the order of the file.
    pub fn annotations(&self) -> impl Iterator<Item = &Annotation> {
        self.elements.iter().filter_map(Element::as_annotation)
    }

    /// Adds a regulation to the end of the model.
    ///
    /// # Errors
    ///
    /// - [`ModelError::DuplicateRegulation`] when there is a regulation with the same source and
    ///   target;
    /// - [`ModelError::VariableFunctionClash`] when an update function calls the source or the
    ///   target as a function.
    pub fn add_regulation(&mut self, regulation: Regulation) -> Result<(), ModelError> {
        first_error(self.insert(Element::Regulation(regulation)))
    }

    /// Adds an update function to the end of the model.
    ///
    /// # Errors
    ///
    /// - [`ModelError::InvalidFunction`] when the format cannot express the function;
    /// - [`ModelError::DuplicateFunction`] when `target` already has an update function;
    /// - [`ModelError::VariableFunctionClash`] when the function calls a variable, or `target` is
    ///   called as a function;
    /// - [`ModelError::InconsistentArity`] when the function uses an uninterpreted function with a
    ///   different number of arguments than the rest of the model.
    pub fn add_update_function(
        &mut self,
        target: VariableName,
        function: Expression,
    ) -> Result<(), ModelError> {
        first_error(self.insert(new_function(target, function)?))
    }

    /// Replaces the update function of `target`, which keeps its place in the file. If there is
    /// none, this is the same as [`AeonModel::add_update_function`].
    ///
    /// # Errors
    ///
    /// The same as for [`AeonModel::add_update_function`], except for
    /// [`ModelError::DuplicateFunction`].
    pub fn set_update_function(
        &mut self,
        target: VariableName,
        function: Expression,
    ) -> Result<(), ModelError> {
        let is_replaced =
            |element: &Element| element.as_function().is_some_and(|f| f.target == target);
        let Some(index) = self.elements.iter().position(is_replaced) else {
            return self.add_update_function(target, function);
        };
        let new = new_function(target, function)?;
        self.symbols.remove(&self.elements[index]);
        let result = first_error(self.symbols.check(&new));
        if result.is_ok() {
            self.elements[index] = new;
        }
        self.symbols.add(&self.elements[index]);
        result
    }

    /// Adds a comment to the end of the model. The text does not include the `#`.
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::InvalidComment`] when the text has more than one line, or when it
    /// starts with `!`, because it would be read as an annotation.
    pub fn add_comment(&mut self, text: impl Into<String>) -> Result<(), ModelError> {
        let text = text.into();
        if text.starts_with('!') || text.contains(['\n', '\r']) {
            return Err(ModelError::InvalidComment);
        }
        self.elements.push(Element::Comment(text));
        Ok(())
    }

    /// Adds an annotation to the end of the model.
    pub fn add_annotation(&mut self, annotation: Annotation) {
        self.elements.push(Element::Annotation(annotation));
    }

    /// Removes the regulation at position `index` of [`AeonModel::regulations`]. Returns `None`
    /// when there is no such regulation.
    ///
    /// A variable that is not a part of any other regulation and has no update function is then no
    /// longer a variable of the model.
    pub fn remove_regulation(&mut self, index: usize) -> Option<Regulation> {
        self.remove(index, Element::as_regulation)
    }

    /// Removes the update function at position `index` of [`AeonModel::update_functions`]. Returns
    /// `None` when there is no such function.
    ///
    /// A variable that is not a part of any regulation is then no longer a variable of the model.
    pub fn remove_update_function(&mut self, index: usize) -> Option<UpdateFunction> {
        self.remove(index, Element::as_function)
    }

    /// Removes the comment at position `index` of [`AeonModel::comments`]. Returns `None` when
    /// there is no such comment.
    pub fn remove_comment(&mut self, index: usize) -> Option<String> {
        self.remove(index, Element::as_comment)
    }

    /// Removes the annotation at position `index` of [`AeonModel::annotations`]. Returns `None`
    /// when there is no such annotation.
    pub fn remove_annotation(&mut self, index: usize) -> Option<Annotation> {
        self.remove(index, Element::as_annotation)
    }

    /// Adds a line whose own content is valid, unless it conflicts with the rest of the model.
    pub(crate) fn insert(&mut self, element: Element) -> Vec<Problem> {
        let problems = self.symbols.check(&element);
        if problems.is_empty() {
            self.symbols.add(&element);
            self.elements.push(element);
        }
        problems
    }

    /// Removes the item at position `index` among those that `select` returns.
    fn remove<T: Clone>(&mut self, index: usize, select: fn(&Element) -> Option<&T>) -> Option<T> {
        let items = self.elements.iter().enumerate();
        let mut items = items.filter_map(|(i, element)| Some((i, select(element)?)));
        let (position, item) = items.nth(index)?;
        let item = item.clone();
        self.symbols.remove(&self.elements.remove(position));
        Some(item)
    }
}

fn new_function(target: VariableName, function: Expression) -> Result<Element, ModelError> {
    match check_function(&function) {
        Ok(()) => Ok(Element::Function(UpdateFunction { target, function })),
        Err(reason) => Err(ModelError::InvalidFunction { reason }),
    }
}

fn first_error(problems: Vec<Problem>) -> Result<(), ModelError> {
    let first = problems.into_iter().next();
    first.map_or(Ok(()), |problem| Err(problem.error))
}

// The symbols follow from the elements, so they are not compared.
impl PartialEq for AeonModel {
    fn eq(&self, other: &Self) -> bool {
        self.elements == other.elements
    }
}

impl Eq for AeonModel {}

impl Hash for AeonModel {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.elements.hash(state);
    }
}

impl Display for AeonModel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for element in &self.elements {
            match element {
                Element::Regulation(regulation) => writeln!(f, "{regulation}")?,
                Element::Function(function) => writeln!(f, "{function}")?,
                Element::Comment(text) => writeln!(f, "#{text}")?,
                Element::Annotation(annotation) => writeln!(f, "{annotation}")?,
            }
        }
        Ok(())
    }
}

impl FromStr for AeonModel {
    type Err = ParseError;

    /// Reads an `.aeon` file and ignores the warnings. See [`AeonModel::parse`].
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Ok(Self::parse(s)?.into_value())
    }
}
