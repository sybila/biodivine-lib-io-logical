use crate::error::ModelError;
use crate::xml::{XmlElement, XmlNode, is_xml_text};

/// The links and the comment of a model, a [`Variable`](crate::Variable) or an
/// [`Edge`](crate::Edge).
///
/// A link is a URL, or a short form such as `pubmed:18508746`.
///
/// ```
/// use biodivine_lib_io_ginsim::{Annotation, Variable};
///
/// let annotation = Annotation::new()
///     .with_link("pubmed:18508746")
///     .and_then(|annotation| annotation.with_comment("Active during mitosis."))
///     .expect("valid");
/// let mut variable = Variable::new("A").expect("valid");
/// variable.set_annotation(annotation.clone());
/// assert_eq!(variable.annotation(), annotation);
/// assert_eq!(annotation.links(), ["pubmed:18508746"]);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct Annotation {
    links: Vec<String>,
    comment: String,
}

impl Annotation {
    /// Creates an annotation without links and without a comment.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a link.
    ///
    /// # Errors
    ///
    /// - [`ModelError::InvalidText`] when an XML file cannot contain the text;
    /// - [`ModelError::Empty`] when the text is empty.
    pub fn with_link(mut self, link: impl Into<String>) -> Result<Self, ModelError> {
        let link = check_text(link)?;
        if link.is_empty() {
            return Err(ModelError::Empty("a link"));
        }
        self.links.push(link);
        Ok(self)
    }

    /// Sets the comment. An empty text removes it.
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::InvalidText`] when an XML file cannot contain the text.
    pub fn with_comment(mut self, comment: impl Into<String>) -> Result<Self, ModelError> {
        self.comment = check_text(comment)?;
        Ok(self)
    }

    /// The links, in the order of the file.
    pub fn links(&self) -> &[String] {
        &self.links
    }

    /// The comment, or an empty text when there is none.
    pub fn comment(&self) -> &str {
        &self.comment
    }

    /// Whether there are no links and no comment.
    pub fn is_empty(&self) -> bool {
        self.links.is_empty() && self.comment.is_empty()
    }

    /// Reads the annotation of the element `parent`.
    pub(crate) fn read(parent: &XmlElement) -> Self {
        let mut annotation = Self::new();
        let mut comments = Vec::new();
        for part in annotation_parts(parent) {
            if part.name() == "linklist" {
                let links = part.child_elements().filter(|link| link.name() == "link");
                let links = links.filter_map(link_target).map(str::to_owned);
                annotation.links.extend(links);
            } else if part.name() == "comment" {
                comments.push(part.text());
            }
        }
        annotation.comment = comments.join("\n");
        annotation
    }

    /// Replaces the annotation of the element `parent`. Parts that are not links or comments are
    /// kept after them. A new annotation is placed before the first element in `followers`.
    pub(crate) fn write(self, parent: &mut XmlElement, followers: &[&str]) {
        let mut element = XmlElement::new("annotation");
        let mut old_parts = Vec::new();
        for old in parent.child_elements().filter(|e| e.name() == "annotation") {
            for (name, value) in old.attributes() {
                element.set_attribute(name, Some(value));
            }
            old_parts.extend(old.children().iter().cloned());
        }
        if !self.links.is_empty() {
            let mut list = XmlElement::new("linklist");
            for link in self.links {
                list.push(XmlElement::new("link").with_attribute("xlink:href", link));
            }
            element.push(list);
        }
        if !self.comment.is_empty() {
            let mut comment = XmlElement::new("comment");
            comment.push(XmlNode::Text(self.comment));
            element.push(comment);
        }
        for part in old_parts {
            let is_replaced = matches!(&part, XmlNode::Element(part)
                if part.name() == "linklist" || part.name() == "comment");
            if !is_replaced {
                element.push(part);
            }
        }
        let element = (!element.is_empty()).then_some(element);
        parent.replace_children("annotation", followers, element);
    }
}

/// The number of links without the attribute for the target. [`Annotation::read`] also ignores links
/// with an empty target, but nothing is lost then.
pub(crate) fn count_invalid_links(parent: &XmlElement) -> usize {
    let lists = annotation_parts(parent).filter(|part| part.name() == "linklist");
    let links = lists.flat_map(XmlElement::child_elements);
    links
        .filter(|link| link.name() == "link" && link_attribute(link).is_none())
        .count()
}

fn annotation_parts(parent: &XmlElement) -> impl Iterator<Item = &XmlElement> {
    let annotations = parent.child_elements().filter(|e| e.name() == "annotation");
    annotations.flat_map(XmlElement::child_elements)
}

fn link_target(link: &XmlElement) -> Option<&str> {
    link_attribute(link).filter(|target| !target.is_empty())
}

fn link_attribute(link: &XmlElement) -> Option<&str> {
    link.attribute("xlink:href").or(link.attribute("href"))
}

/// Checks that an XML file can contain the text.
pub(crate) fn check_text(text: impl Into<String>) -> Result<String, ModelError> {
    let text = text.into();
    if is_xml_text(&text) {
        return Ok(text);
    }
    let reason = "XML files cannot contain control characters";
    Err(ModelError::InvalidText { text, reason })
}
