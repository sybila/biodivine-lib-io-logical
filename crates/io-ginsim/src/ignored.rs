//! Content the model does not interpret, kept exactly as the document wrote it.
//!
//! A GINsim archive holds more than the model: the GINML document itself carries elements the
//! GINsim software does not use (the GXL core allows `rel`, `attr` and others), and the archive
//! carries files beside the document (the perturbations of the `mutant` file, the simulation
//! parameters, the bibliography). Reading keeps all of it — as bytes for the other entries, and
//! as [`IgnoredElement`] trees for the elements inside the document — so that editing and
//! writing a model back gives the archive it came from, and so that a conversion can report
//! what it did not carry over.

/// An element the model does not interpret, kept as it was written.
///
/// The name is the element name as written (the documents of the format carry no element
/// namespaces; an element that does keep its expanded name here). The attributes are in the
/// document's own order for the ones the XML reader preserves — the reader keeps them sorted by
/// expanded name, which is deterministic — and the children keep their document order.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct IgnoredElement {
    pub(crate) name: String,
    pub(crate) attributes: Vec<(String, String)>,
    pub(crate) children: Vec<IgnoredChild>,
}

impl IgnoredElement {
    /// The element name as written.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The attributes of the element, in the order the reader keeps them.
    pub fn attributes(&self) -> &[(String, String)] {
        &self.attributes
    }

    /// The children of the element, in document order.
    pub fn children(&self) -> &[IgnoredChild] {
        &self.children
    }

    /// The child elements of the element, in document order.
    pub fn child_elements(&self) -> impl Iterator<Item = &IgnoredElement> {
        self.children.iter().filter_map(|child| match child {
            IgnoredChild::Element(element) => Some(element),
            IgnoredChild::Text(_) => None,
        })
    }
}

/// One child of an [`IgnoredElement`]: either another element or a run of text.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum IgnoredChild {
    /// A child element, kept as it was written.
    Element(IgnoredElement),
    /// A run of text between two elements. The reader keeps the text exactly as the document
    /// wrote it, whitespace included; the XML reader reports character references resolved,
    /// which is the one normalisation the tree carries.
    Text(String),
}
