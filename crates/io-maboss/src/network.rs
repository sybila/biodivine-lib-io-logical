mod parser;

use crate::comment::Comment;
use crate::dialect::dialect;
use crate::error::ModelError;
use crate::file_kind::FileKind;
use biodivine_lib_io_core::{Expression, ParseError, Parsed};
use std::fmt::{self, Display};
use std::str::FromStr;

/// The content of a `.bnd` file: a network of nodes.
///
/// ```
/// use biodivine_lib_io_maboss::BndModel;
///
/// let network = BndModel::parse("node A { rate_up = B ? 1 : 0; rate_down = 0.5; }\nB : !A;")
///     .expect("valid")
///     .into_value();
/// let names: Vec<&str> = network.nodes().map(|node| node.name()).collect();
/// assert_eq!(names, ["A", "B"]);
/// // The short form of `B` has the same meaning as a node with the attribute `logic`.
/// assert!(network.find_node("B").unwrap().expression("logic").is_some());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct BndModel {
    elements: Vec<Element>,
}

/// One element of a [`BndModel`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Element {
    /// The declaration of a node.
    Node(NodeDecl),
    /// A comment between the declarations.
    Comment(Comment),
}

impl BndModel {
    /// Creates a network without nodes.
    pub fn new() -> Self {
        Self::default()
    }

    /// Parses a `.bnd` file.
    ///
    /// Several declarations of the same node are not an error, because MaBoSS has options that
    /// allow them.
    ///
    /// # Errors
    ///
    /// Returns a [`ParseError`] with the problems of the whole file. The documentation of the
    /// [crate](crate) lists their codes.
    pub fn parse(input: &str) -> Result<Parsed<Self>, ParseError> {
        parser::parse(input)
    }

    /// The nodes and comments, in the order of the file.
    pub fn elements(&self) -> &[Element] {
        &self.elements
    }

    /// The nodes, in the order of the file.
    pub fn nodes(&self) -> impl Iterator<Item = &NodeDecl> {
        self.elements.iter().filter_map(|element| match element {
            Element::Node(node) => Some(node),
            Element::Comment(_) => None,
        })
    }

    /// The first node with the given name.
    pub fn find_node(&self, name: &str) -> Option<&NodeDecl> {
        self.nodes().find(|node| node.name == name)
    }

    /// The first node with the given name, for changes.
    pub fn node_mut(&mut self, name: &str) -> Option<&mut NodeDecl> {
        self.elements.iter_mut().find_map(|element| match element {
            Element::Node(node) if node.name == name => Some(node),
            _ => None,
        })
    }

    /// Adds a node or a comment at the end.
    ///
    /// ```
    /// use biodivine_lib_io_maboss::{BndModel, Comment, Element, NodeDecl};
    ///
    /// let mut network = BndModel::new();
    /// network.add_element(Element::Comment(Comment::new(" An input.").expect("valid")));
    /// network.add_element(Element::Node(NodeDecl::new("A").expect("valid")));
    /// assert_eq!(network.to_string(), "// An input.\nnode A {\n}\n");
    /// ```
    pub fn add_element(&mut self, element: Element) {
        self.elements.push(element);
    }

    /// Removes the element at the given index of [`BndModel::elements`], and returns it. Returns
    /// `None` when there is no such element.
    pub fn remove_element(&mut self, index: usize) -> Option<Element> {
        (index < self.elements.len()).then(|| self.elements.remove(index))
    }
}

impl FromStr for BndModel {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s).map(Parsed::into_value)
    }
}

impl Display for BndModel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.elements.iter().try_for_each(|element| match element {
            Element::Node(node) => writeln!(f, "{node}"),
            Element::Comment(comment) => writeln!(f, "{comment}"),
        })
    }
}

/// A node of a network, with its attributes.
///
/// The attributes `logic`, `rate_up` and `rate_down` define how the state of the node changes. A
/// node can have any other attributes, and the expressions of the node can use them as `@name`.
///
/// ```
/// use biodivine_lib_io_core::parse_expression;
/// use biodivine_lib_io_maboss::{Attribute, NodeDecl, dialect};
///
/// let logic = parse_expression(dialect(), "B AND NOT C").expect("valid").into_value();
/// let mut node = NodeDecl::new("A").expect("valid");
/// node.set_attribute(Attribute::with_expression("logic", logic).expect("valid"));
/// node.set_attribute(Attribute::with_text("description", "A node").expect("valid"));
/// assert_eq!(
///     node.to_string(),
///     "node A {\n  logic = B & !C;\n  description = \"A node\";\n}"
/// );
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct NodeDecl {
    name: String,
    items: Vec<NodeItem>,
}

/// One item in the declaration of a node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum NodeItem {
    /// An attribute.
    Attribute(Attribute),
    /// A comment.
    Comment(Comment),
}

impl NodeDecl {
    /// Creates a node without attributes.
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::InvalidName`] when the name is not valid.
    pub fn new(name: &str) -> Result<Self, ModelError> {
        Ok(Self {
            name: FileKind::Network.check_name(name)?,
            items: Vec::new(),
        })
    }

    /// The name of the node.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The attributes and comments, in the order of the file.
    pub fn items(&self) -> &[NodeItem] {
        &self.items
    }

    /// The attributes, in the order of the file.
    pub fn attributes(&self) -> impl DoubleEndedIterator<Item = &Attribute> {
        self.items.iter().filter_map(|item| match item {
            NodeItem::Attribute(attribute) => Some(attribute),
            NodeItem::Comment(_) => None,
        })
    }

    /// The expression of the attribute with the given name. When there are several, it is the last
    /// one, as in MaBoSS.
    pub fn expression(&self, name: &str) -> Option<&Expression> {
        let mut attributes = self.attributes().rev().filter(|a| a.name == name);
        attributes.find_map(|attribute| attribute.value.as_expression())
    }

    /// The text of the attribute with the given name. When there are several, it is the last one.
    pub fn text(&self, name: &str) -> Option<&str> {
        let mut attributes = self.attributes().rev().filter(|a| a.name == name);
        attributes.find_map(|attribute| attribute.value.as_text())
    }

    /// Adds an attribute or a comment at the end.
    pub fn add_item(&mut self, item: NodeItem) {
        self.items.push(item);
    }

    /// Replaces all attributes that have the same name as `attribute`. The new one is in the place
    /// of the first of them, or at the end when there is none.
    pub fn set_attribute(&mut self, attribute: Attribute) {
        let has_name = |item: &NodeItem| match item {
            NodeItem::Attribute(other) => other.name == attribute.name,
            NodeItem::Comment(_) => false,
        };
        let index = self.items.iter().position(has_name);
        self.items.retain(|item| !has_name(item));
        let index = index.unwrap_or(self.items.len());
        self.items.insert(index, NodeItem::Attribute(attribute));
    }

    /// Removes the item at the given index of [`NodeDecl::items`], and returns it. Returns `None`
    /// when there is no such item.
    pub fn remove_item(&mut self, index: usize) -> Option<NodeItem> {
        (index < self.items.len()).then(|| self.items.remove(index))
    }
}

impl Display for NodeDecl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "node {} {{", self.name)?;
        for item in &self.items {
            match item {
                NodeItem::Attribute(attribute) => writeln!(f, "  {attribute}")?,
                NodeItem::Comment(comment) => writeln!(f, "  {comment}")?,
            }
        }
        f.write_str("}")
    }
}

/// An attribute of a [`NodeDecl`]: a name with an expression or a text.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Attribute {
    name: String,
    value: AttributeValue,
}

/// The value of an [`Attribute`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum AttributeValue {
    /// An expression, as in `rate_up = @logic ? $u : 0;`.
    Expression(Expression),
    /// A text, as in `description = "An input";`. The value is the text without the quotes, and
    /// with the escape sequences replaced.
    Text(String),
}

impl Attribute {
    /// Creates an attribute whose value is an expression.
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::InvalidName`] or [`ModelError::InvalidExpression`] when the attribute
    /// could not be written to a `.bnd` file and read again.
    pub fn with_expression(name: &str, expression: Expression) -> Result<Self, ModelError> {
        let expression = FileKind::Network.check_expression(expression)?;
        Ok(Self {
            name: FileKind::Network.check_name(name)?,
            value: AttributeValue::Expression(expression),
        })
    }

    /// Creates an attribute whose value is a text.
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::InvalidName`] when the name is not valid.
    pub fn with_text(name: &str, text: impl Into<String>) -> Result<Self, ModelError> {
        Ok(Self {
            name: FileKind::Network.check_name(name)?,
            value: AttributeValue::Text(text.into()),
        })
    }

    /// The name of the attribute.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The value of the attribute.
    pub fn value(&self) -> &AttributeValue {
        &self.value
    }
}

impl AttributeValue {
    /// The expression, if the value is one.
    pub fn as_expression(&self) -> Option<&Expression> {
        match self {
            AttributeValue::Expression(expression) => Some(expression),
            AttributeValue::Text(_) => None,
        }
    }

    /// The text, if the value is one.
    pub fn as_text(&self) -> Option<&str> {
        match self {
            AttributeValue::Expression(_) => None,
            AttributeValue::Text(text) => Some(text),
        }
    }
}

impl Display for Attribute {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.value {
            AttributeValue::Expression(expression) => {
                let expression = dialect().print_expression(expression);
                write!(f, "{} = {expression};", self.name)
            }
            AttributeValue::Text(text) => {
                let text = text.replace('\\', "\\\\").replace('"', "\\\"");
                write!(f, "{} = \"{}\";", self.name, text.replace('\n', "\\n"))
            }
        }
    }
}
