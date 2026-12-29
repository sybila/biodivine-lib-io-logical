//! The XML content of a GINsim document: [`PyGinsimXmlElement`].

use crate::convert::{repr, text_pairs, wrap_all};
use crate::macros::class;
use biodivine_lib_io_ginsim::{XmlElement, XmlNode};
use pyo3::exceptions::PyNotImplementedError;
use pyo3::prelude::*;

/// A part of an XML element. In Python, it is directly the element or the text.
#[derive(Debug, IntoPyObject)]
pub enum XmlItem {
    /// An element.
    Element(PyGinsimXmlElement),
    /// A text.
    Text(String),
}

class! {
    /// An XML element. It can only be read.
    frozen "GinsimXmlElement", PyGinsimXmlElement(XmlElement);
    repr |it| repr("GinsimXmlElement", it.name());
    properties {
        name: &str;
        /// The names and values of all attributes, ordered by name.
        attributes: Vec<(String, String)> = |it| text_pairs(it.attributes());
        child_elements: Vec<PyGinsimXmlElement> = |it| wrap_all(it.child_elements());
        /// The text of this element and of all elements inside it.
        text: String;
    }

    /// The value of the attribute with the given name, or `None`.
    fn attribute(&self, name: &str) -> Option<&str> {
        self.inner.attribute(name)
    }

    /// The elements and texts (`str`) in this element.
    #[getter]
    fn children(&self) -> PyResult<Vec<XmlItem>> {
        let wrap = |node: &XmlNode| match node {
            XmlNode::Element(element) => Ok(XmlItem::Element(element.clone().into())),
            XmlNode::Text(text) => Ok(XmlItem::Text(text.clone())),
            _ => Err(PyNotImplementedError::new_err(
                "the bindings do not support this kind of XML content",
            )),
        };
        self.inner.children().iter().map(wrap).collect()
    }

    /// The first element with the given name in this element, or `None`.
    fn find_child(&self, name: &str) -> Option<PyGinsimXmlElement> {
        self.inner.find_child(name).cloned().map(Into::into)
    }
}
