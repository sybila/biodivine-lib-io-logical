//! The `.bnd` file: [`PyBndModel`] with its nodes and attributes, and the functions that are
//! derived from it ([`PyDerivedNode`]).

use super::PyMaBoSSComment;
use crate::convert::{expression, repr, wrap_all};
use crate::diagnostics::{PyParsed, parsed};
use crate::errors::{at_index, derivation_error, model_error};
use crate::macros::{class, enumeration, items};
use biodivine_lib_io_maboss::{
    Attribute, BndModel, DerivedNode, DynamicsSource, Element, LogicComparison, NodeDecl, NodeItem,
    dialect,
};
use pyo3::prelude::*;
use std::collections::BTreeMap;

class! {
    /// An attribute of a node, such as `rate_up`. Its value is an expression or a text.
    frozen "BndAttribute", PyBndAttribute(Attribute);
    repr |it| repr("BndAttribute", it);
    properties {
        name: &str;
        /// The text without quotes, or `None` when the value is an expression.
        text: Option<&str> = |it| it.value().as_text();
    }

    /// Creates an attribute whose value is an expression.
    #[staticmethod]
    fn with_expression(name: &str, expression: &str) -> PyResult<Self> {
        let expression = self::expression(dialect(), expression)?;
        let attribute = Attribute::with_expression(name, expression);
        Ok(attribute.map_err(model_error)?.into())
    }

    /// Creates an attribute whose value is a text in quotes.
    #[staticmethod]
    fn with_text(name: &str, text: &str) -> PyResult<Self> {
        let attribute = Attribute::with_text(name, text);
        Ok(attribute.map_err(model_error)?.into())
    }

    /// The expression, or `None` when the value is a text.
    #[getter]
    fn expression(&self) -> Option<String> {
        let expression = self.inner.value().as_expression()?;
        Some(dialect().print_expression(expression))
    }

    fn __str__(&self) -> String {
        self.inner.to_string()
    }
}

items! {
    /// An item of a node.
    PyNodeItem(NodeItem) {
        /// An attribute.
        Attribute(PyBndAttribute),
        /// A comment.
        Comment(PyMaBoSSComment),
    }
}

class! {
    /// A node of a network, with its attributes.
    mutable "BndNode", PyBndNode(NodeDecl);
    repr |it| repr("BndNode", it.name());
    properties {
        name: &str;
        attributes: Vec<PyBndAttribute> = |it| wrap_all(it.attributes());
    }

    /// Creates a node without attributes.
    #[new]
    fn new(name: &str) -> PyResult<Self> {
        Ok(NodeDecl::new(name).map_err(model_error)?.into())
    }

    /// The attributes and comments (`BndAttribute` and `MaBoSSComment`), in the order of the file.
    #[getter]
    fn items(&self) -> PyResult<Vec<PyNodeItem>> {
        let items = self.inner.items().iter().cloned();
        items.map(PyNodeItem::try_from).collect()
    }

    /// The expression of the attribute with the given name, or `None`. When there are several, it
    /// is the last one.
    fn expression(&self, name: &str) -> Option<String> {
        let expression = self.inner.expression(name)?;
        Some(dialect().print_expression(expression))
    }

    /// The text of the attribute with the given name, or `None`. When there are several, it is the
    /// last one.
    fn text(&self, name: &str) -> Option<&str> {
        self.inner.text(name)
    }

    /// Adds an attribute or a comment at the end.
    fn add_item(&mut self, item: PyNodeItem) {
        self.inner.add_item(item.into());
    }

    /// Replaces all attributes that have the same name as the given one.
    fn set_attribute(&mut self, attribute: PyBndAttribute) {
        self.inner.set_attribute(attribute.into());
    }

    /// Removes and returns the item of `items` at the given position.
    fn remove_item(&mut self, index: usize) -> PyResult<PyNodeItem> {
        at_index::<_, NodeItem>(self.inner.remove_item(index), index)?.try_into()
    }

    fn __str__(&self) -> String {
        self.inner.to_string()
    }
}

items! {
    /// An item of a network.
    PyBndElement(Element) {
        /// A node.
        Node(PyBndNode),
        /// A comment.
        Comment(PyMaBoSSComment),
    }
}

class! {
    /// The content of a `.bnd` file. `str(model)` gives the text of the file.
    mutable "BndModel", PyBndModel(BndModel);
    repr |it| format!("BndModel(nodes={})", it.nodes().count());
    properties {
        nodes: Vec<PyBndNode> = |it| wrap_all(it.nodes());
    }

    /// Creates a network without nodes.
    #[new]
    fn new() -> Self {
        BndModel::new().into()
    }

    /// Reads the text of a `.bnd` file.
    #[staticmethod]
    fn parse(py: Python<'_>, input: &str) -> PyResult<PyParsed> {
        parsed::<_, Self>(py.detach(|| BndModel::parse(input)))
    }

    /// The nodes and comments (`BndNode` and `MaBoSSComment`), in the order of the file.
    #[getter]
    fn elements(&self) -> PyResult<Vec<PyBndElement>> {
        let elements = self.inner.elements().iter().cloned();
        elements.map(PyBndElement::try_from).collect()
    }

    /// The first node with the given name, or `None`.
    fn find_node(&self, name: &str) -> Option<PyBndNode> {
        self.inner.find_node(name).cloned().map(Into::into)
    }

    /// Replaces the first node that has the same name as the given one.
    fn set_node(&mut self, node: PyBndNode) -> PyResult<()> {
        let old = self.inner.node_mut(node.inner.name());
        let name = node.inner.name().to_owned();
        let error = || model_error(format!("the network has no node `{name}`"));
        *old.ok_or_else(error)? = node.into();
        Ok(())
    }

    /// Adds a node or a comment at the end.
    fn add_element(&mut self, element: PyBndElement) {
        self.inner.add_element(element.into());
    }

    /// Removes and returns the item of `elements` at the given position.
    fn remove_element(&mut self, index: usize) -> PyResult<PyBndElement> {
        at_index::<_, Element>(self.inner.remove_element(index), index)?.try_into()
    }

    /// Computes the Boolean function of each node. The dictionary gives the values of the
    /// parameters, see `RunConfigModel.parameter_values`.
    ///
    /// This can take several seconds. Other threads can run during the computation.
    fn derive_functions(
        &self,
        py: Python<'_>,
        parameters: BTreeMap<String, f64>,
    ) -> PyResult<Vec<PyDerivedNode>> {
        let nodes = py.detach(|| self.inner.derive_functions(&parameters));
        Ok(wrap_all(&nodes.map_err(derivation_error)?))
    }

    fn __str__(&self, py: Python<'_>) -> String {
        py.detach(|| self.inner.to_string())
    }
}

enumeration! {
    /// The attributes that define the function of a node.
    non_exhaustive "DynamicsSource", PyDynamicsSource(DynamicsSource) {
        /// The attributes `rate_up` and `rate_down`.
        Rates,
        /// The attribute `logic`.
        Logic,
        /// The node has none of the attributes, so it never changes.
        Neither,
    }
}

enumeration! {
    /// The result of comparing the attribute `logic` of a node with its function.
    non_exhaustive "LogicComparison", PyLogicComparison(LogicComparison) {
        /// The node has no attribute `logic`.
        Absent,
        /// Both functions are equal.
        Agrees,
        /// The functions are different. MaBoSS only uses the rates.
        Disagrees,
        /// The functions were not compared.
        NotDecided,
    }
}

class! {
    /// The Boolean function of a node.
    mutable "DerivedNode", PyDerivedNode(DerivedNode);
    repr |it| repr("DerivedNode", it.name());
    properties {
        name: &str;
        /// The attributes that define the function.
        source: PyResult<PyDynamicsSource> = |it| it.source().try_into();
        /// The expression as a text.
        function: String = |it| dialect().print_expression(it.function());
        /// Whether the attribute `logic` is the same function.
        logic_comparison: PyResult<PyLogicComparison> = |it| it.logic_comparison().try_into();
    }
}

/// Adds the content of this file to the Python module.
pub(super) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<PyBndModel>()?;
    module.add_class::<PyBndNode>()?;
    module.add_class::<PyBndAttribute>()?;
    module.add_class::<PyDerivedNode>()?;
    module.add_class::<PyDynamicsSource>()?;
    module.add_class::<PyLogicComparison>()
}
