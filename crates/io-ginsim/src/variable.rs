use crate::annotation::{Annotation, check_text};
use crate::error::ModelError;
use crate::expression::{self, is_valid_id};
use crate::xml::XmlElement;
use biodivine_lib_io_core::TextInput;

/// A variable of a model (a *node* in the words of the format).
///
/// A variable has the levels from 0 to [`Variable::max_level`]. Its update function is given by
/// parameters, by expression terms, or by both; [`GinsimModel::update_function`] combines them.
///
/// To change a variable of a model, change a copy, and pass it to [`GinsimModel::set_variable`].
///
/// # Example
///
/// This example creates a variable with three levels and an update function.
///
/// ```
/// use biodivine_lib_io_ginsim::{ExpressionTerm, Variable};
///
/// let mut variable = Variable::new("CycB").expect("valid");
/// variable.set_name("Cyclin B").expect("valid");
/// variable.set_max_level(2);
/// variable.set_expression_terms([
///     ExpressionTerm::new(2, ["!Cdc20 & !Cdh1"]).expect("valid"),
///     ExpressionTerm::new(1, ["Cdc20 & !Cdh1"]).expect("valid"),
/// ]);
/// variable.set_position(100, 50);
///
/// assert_eq!(variable.max_level(), 2);
/// assert_eq!(variable.expression_terms().count(), 2);
/// ```
///
/// [`GinsimModel::set_variable`]: crate::GinsimModel::set_variable
/// [`GinsimModel::update_function`]: crate::GinsimModel::update_function
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Variable {
    pub(crate) element: XmlElement,
}

impl Variable {
    /// Creates a variable with the levels 0 and 1 and without an update function.
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::InvalidId`] when the text is not a letter or `_`, followed by letters,
    /// digits, `_` and `-` (ASCII only).
    pub fn new(id: impl Into<String>) -> Result<Self, ModelError> {
        let id = id.into();
        if !is_valid_id(&id) {
            return Err(ModelError::InvalidId { id });
        }
        let element = XmlElement::new("node").with_attribute("id", id);
        let element = element.with_attribute("maxvalue", 1);
        Ok(Self { element })
    }

    /// The identifier, which expressions and edges use.
    pub fn id(&self) -> &str {
        self.element.attribute("id").unwrap_or_default()
    }

    /// The name for users, if there is one.
    pub fn name(&self) -> Option<&str> {
        self.element
            .attribute("name")
            .filter(|name| !name.is_empty())
    }

    /// Sets the name for users. An empty text removes it.
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::InvalidText`] when an XML file cannot contain the text.
    pub fn set_name(&mut self, name: impl Into<String>) -> Result<(), ModelError> {
        let name = Some(check_text(name)?).filter(|name| !name.is_empty());
        self.element.set_attribute("name", name);
        Ok(())
    }

    /// The highest level. It is 1 when the file does not say it.
    pub fn max_level(&self) -> u32 {
        level(&self.element, "maxvalue").unwrap_or(1)
    }

    /// Sets the highest level.
    pub fn set_max_level(&mut self, level: u32) {
        self.element.set_attribute("maxvalue", Some(level));
    }

    /// The level that the variable gets when none of its regulators is active, if it is given. It
    /// has the same meaning as a [`Parameter`] without interactions.
    pub fn base_level(&self) -> Option<u32> {
        level(&self.element, "basevalue")
    }

    /// Sets or removes the base level.
    pub fn set_base_level(&mut self, level: Option<u32>) {
        self.element.set_attribute("basevalue", level);
    }

    /// Whether the variable is an input, which keeps its level.
    pub fn is_input(&self) -> bool {
        self.element.attribute("input") == Some("true")
    }

    /// Makes the variable an input.
    pub fn make_input(&mut self) {
        self.element.set_attribute("input", Some("true"));
    }

    /// Makes the variable a normal variable, which is not an input.
    pub fn make_internal(&mut self) {
        self.element.set_attribute("input", None::<&str>);
    }

    /// The parameters, in the order of the file.
    pub fn parameters(&self) -> impl Iterator<Item = Parameter> {
        self.elements("parameter").map(|element| Parameter {
            level: level(element, "val").unwrap_or(0),
            interactions: element
                .attribute("idActiveInteractions")
                .map(|ids| ids.split_whitespace().map(str::to_owned).collect())
                .unwrap_or_default(),
        })
    }

    /// Replaces all parameters.
    pub fn set_parameters(&mut self, parameters: impl IntoIterator<Item = Parameter>) {
        let elements = parameters.into_iter().map(|parameter| {
            let element = XmlElement::new("parameter").with_attribute("val", parameter.level);
            if parameter.interactions.is_empty() {
                return element;
            }
            element.with_attribute("idActiveInteractions", parameter.interactions.join(" "))
        });
        let followers = ["value", "annotation", "nodevisualsetting"];
        self.element
            .replace_children("parameter", &followers, elements);
    }

    /// The expression terms, in the order of the file. Terms without expressions are left out,
    /// because they have no effect.
    pub fn expression_terms(&self) -> impl Iterator<Item = ExpressionTerm> {
        let terms = self.elements("value").map(|element| ExpressionTerm {
            level: level(element, "val").unwrap_or(0),
            expressions: element
                .child_elements()
                .filter(|child| child.name() == "exp")
                .filter_map(|child| expression_text(child).map(str::to_owned))
                .collect(),
        });
        terms.filter(|term| !term.expressions.is_empty())
    }

    /// Replaces all expression terms.
    pub fn set_expression_terms(&mut self, terms: impl IntoIterator<Item = ExpressionTerm>) {
        let elements = terms.into_iter().map(|term| {
            let mut element = XmlElement::new("value").with_attribute("val", term.level);
            for expression in term.expressions {
                element.push(XmlElement::new("exp").with_attribute("str", expression));
            }
            element
        });
        let followers = ["annotation", "nodevisualsetting"];
        self.element.replace_children("value", &followers, elements);
    }

    /// The links and the comment.
    pub fn annotation(&self) -> Annotation {
        Annotation::read(&self.element)
    }

    /// Replaces the links and the comment.
    pub fn set_annotation(&mut self, annotation: Annotation) {
        annotation.write(&mut self.element, &["nodevisualsetting"]);
    }

    /// The coordinates `x` and `y` in the drawing of the model, if they are given.
    pub fn position(&self) -> Option<(i32, i32)> {
        let layout = self.element.find_child("nodevisualsetting")?;
        let mut shapes = SHAPES.iter().filter_map(|name| layout.find_child(name));
        let element = shapes.next().unwrap_or(layout);
        let coordinate = |name| element.attribute(name)?.trim().parse().ok();
        Some((coordinate("x")?, coordinate("y")?))
    }

    /// Sets the coordinates in the drawing of the model. The rest of the layout does not change.
    pub fn set_position(&mut self, x: i32, y: i32) {
        const LAYOUT: &str = "nodevisualsetting";
        if self.element.find_child(LAYOUT).is_none() {
            let layout = XmlElement::new(LAYOUT).with_attribute("style", "");
            self.element.push(layout);
        }
        let layout = self.element.find_child_mut(LAYOUT);
        let layout = layout.expect("it was added when it was missing");
        let shape = SHAPES.iter().find(|name| layout.find_child(name).is_some());
        let element = match shape {
            Some(name) => layout.find_child_mut(name).expect("it was just found"),
            None => layout,
        };
        element.set_attribute("x", Some(x));
        element.set_attribute("y", Some(y));
    }

    /// The whole content of the variable in the file. Use it to read the content without methods of
    /// its own, such as the style of the node.
    pub fn element(&self) -> &XmlElement {
        &self.element
    }

    /// The elements in this variable that the format does not define. They are kept when the model
    /// is written.
    pub fn unknown_elements(&self) -> impl Iterator<Item = &XmlElement> {
        self.element.unknown_elements().into_iter()
    }

    fn elements(&self, name: &str) -> impl Iterator<Item = &XmlElement> {
        let children = self.element.child_elements();
        children.filter(move |child| child.name() == name)
    }
}

/// The elements that contain the position in files of GINsim 2.
const SHAPES: [&str; 3] = ["rect", "ellipse", "point"];

/// Reads an attribute with a level. Returns `None` when it is missing or not a number.
pub(crate) fn level(element: &XmlElement, attribute: &str) -> Option<u32> {
    element.attribute(attribute)?.trim().parse().ok()
}

/// The level of a variable for one set of active edges (a *logical parameter*).
///
/// The parameter applies when all its interactions are active and all other edges to the variable
/// are not. An interaction is one of these:
///
/// - the identifier of an edge;
/// - `source:target`, when there is only one edge between these variables;
/// - `source:target:level`, when no edge has this identifier. It is active when the source has
///   exactly this level.
///
/// ```
/// use biodivine_lib_io_ginsim::Parameter;
///
/// let parameter = Parameter::new(1, ["A:C", "B:C"]).expect("valid");
/// assert_eq!(parameter.level(), 1);
/// assert_eq!(parameter.interactions(), ["A:C", "B:C"]);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Parameter {
    level: u32,
    interactions: Vec<String>,
}

impl Parameter {
    /// Creates a parameter from the level and the active interactions.
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::InvalidText`] when an interaction is empty or contains whitespace.
    pub fn new<T: Into<String>>(
        level: u32,
        interactions: impl IntoIterator<Item = T>,
    ) -> Result<Self, ModelError> {
        let interactions = interactions.into_iter().map(check_word);
        Ok(Self {
            level,
            interactions: interactions.collect::<Result<_, _>>()?,
        })
    }

    /// The level that the variable gets.
    pub fn level(&self) -> u32 {
        self.level
    }

    /// The active interactions, in the order of the file.
    pub fn interactions(&self) -> &[String] {
        &self.interactions
    }
}

/// Checks that a text can be an item of a list that is separated by spaces.
pub(crate) fn check_word(text: impl Into<String>) -> Result<String, ModelError> {
    let text = check_text(text)?;
    if text.is_empty() || text.contains(char::is_whitespace) {
        let reason = "expected a word without spaces";
        return Err(ModelError::InvalidText { text, reason });
    }
    Ok(text)
}

/// A level of a variable, with the expressions that select it. One of the expressions must hold.
///
/// The operators are `!`, `&` and `|`. The other parts of an expression are references to
/// regulators, which the [crate documentation](crate#references) explains. Expressions have no
/// constants.
///
/// ```
/// use biodivine_lib_io_ginsim::ExpressionTerm;
///
/// let term = ExpressionTerm::new(1, ["A & !B", "C:2"]).expect("valid");
/// assert_eq!(term.level(), 1);
/// assert_eq!(term.expressions(), ["A & !B", "C:2"]);
/// assert!(ExpressionTerm::new(1, ["A &"]).is_err());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ExpressionTerm {
    level: u32,
    expressions: Vec<String>,
}

impl ExpressionTerm {
    /// Creates a term from the level and the expressions. Use [`dialect`](crate::dialect) to get
    /// the text of an [`Expression`](crate::Expression).
    ///
    /// # Errors
    ///
    /// - [`ModelError::InvalidExpression`] when a text is not a valid expression;
    /// - [`ModelError::Empty`] when there are no expressions.
    pub fn new<T: Into<String>>(
        level: u32,
        expressions: impl IntoIterator<Item = T>,
    ) -> Result<Self, ModelError> {
        let expressions: Vec<String> = expressions.into_iter().map(Into::into).collect();
        for text in &expressions {
            if let Err(error) = expression::parse(&TextInput::new(text)) {
                return Err(ModelError::InvalidExpression {
                    expression: text.clone(),
                    reason: error.first().message().to_owned(),
                });
            }
        }
        if expressions.is_empty() {
            return Err(ModelError::Empty("the list of expressions"));
        }
        Ok(Self { level, expressions })
    }

    /// The level that the variable gets.
    pub fn level(&self) -> u32 {
        self.level
    }

    /// The expressions, in the order of the file. When the term was read from a file, they can be
    /// invalid; [`GinsimModel::update_function`](crate::GinsimModel::update_function) checks them.
    pub fn expressions(&self) -> &[String] {
        &self.expressions
    }
}

/// The expression in an element `exp`, or `None` when it is missing or empty.
pub(crate) fn expression_text(element: &XmlElement) -> Option<&str> {
    let text = element.attribute("str");
    text.filter(|text| !text.trim().is_empty())
}
