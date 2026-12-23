use biodivine_lib_xml_dom::{Document, Element};
use std::collections::BTreeMap;

/// The elements of a document can contain each other at most this many times. The elements of the
/// format need fewer than ten levels.
pub(crate) const MAX_DEPTH: usize = 100;

/// An element of an XML document, with everything inside it.
///
/// [`Variable::element`] and [`Edge::element`] return it, to give access to the content that has
/// no method of its own, such as the colors of a node. It is also used for content that the format
/// does not define.
///
/// Names are written with their prefix, for example `xlink:href`. Declarations of namespaces are
/// attributes with the name `xmlns` or `xmlns:prefix`.
///
/// ```
/// use biodivine_lib_io_ginsim::GinsimModel;
///
/// let file = r##"<gxl><graph id="g" class="regulatory">
///     <node id="A"><nodevisualsetting>
///         <rect x="1" y="2" backgroundColor="#ff0000"/>
///     </nodevisualsetting></node>
/// </graph></gxl>"##;
/// let model: GinsimModel = file.parse().expect("valid");
///
/// let layout = model.variables()[0].element().find_child("nodevisualsetting");
/// let shape = layout.and_then(|layout| layout.find_child("rect")).expect("a rectangle");
/// assert_eq!(shape.attribute("backgroundColor"), Some("#ff0000"));
/// ```
///
/// [`Variable::element`]: crate::Variable::element
/// [`Edge::element`]: crate::Edge::element
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct XmlElement {
    name: String,
    attributes: BTreeMap<String, String>,
    children: Vec<XmlNode>,
}

/// A part of an [`XmlElement`]. Comments and processing instructions of XML are not kept.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum XmlNode {
    /// An element.
    Element(XmlElement),
    /// Text, without any escaping.
    Text(String),
}

impl XmlElement {
    /// The name of the element.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The names and values of all attributes, ordered by name.
    pub fn attributes(&self) -> impl Iterator<Item = (&str, &str)> {
        let attributes = self.attributes.iter();
        attributes.map(|(name, value)| (name.as_str(), value.as_str()))
    }

    /// The value of the attribute with the given name.
    pub fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes.get(name).map(String::as_str)
    }

    /// The elements and texts in this element, in the order of the file.
    pub fn children(&self) -> &[XmlNode] {
        &self.children
    }

    /// The elements in this element, in the order of the file.
    pub fn child_elements(&self) -> impl Iterator<Item = &XmlElement> {
        self.children.iter().filter_map(|child| match child {
            XmlNode::Element(element) => Some(element),
            XmlNode::Text(_) => None,
        })
    }

    /// The first element with the given name in this element.
    pub fn find_child(&self, name: &str) -> Option<&XmlElement> {
        self.child_elements().find(|child| child.name == name)
    }

    /// The text of this element and of all elements inside it.
    pub fn text(&self) -> String {
        let mut text = String::new();
        self.collect_text(&mut text);
        text
    }

    fn collect_text(&self, out: &mut String) {
        for child in &self.children {
            match child {
                XmlNode::Element(element) => element.collect_text(out),
                XmlNode::Text(text) => out.push_str(text),
            }
        }
    }

    pub(crate) fn new(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            attributes: BTreeMap::new(),
            children: Vec::new(),
        }
    }

    pub(crate) fn with_attribute(mut self, name: &str, value: impl ToString) -> Self {
        self.set_attribute(name, Some(value));
        self
    }

    /// Sets the value of an attribute, or removes the attribute.
    pub(crate) fn set_attribute(&mut self, name: &str, value: Option<impl ToString>) {
        match value {
            Some(value) => self.attributes.insert(name.to_owned(), value.to_string()),
            None => self.attributes.remove(name),
        };
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.attributes.is_empty() && self.children.is_empty()
    }

    /// Adds a part to the end. Adjacent texts are joined, because they cannot be told apart when
    /// the element is read from a file.
    pub(crate) fn push(&mut self, node: impl Into<XmlNode>) {
        match (self.children.last_mut(), node.into()) {
            (Some(XmlNode::Text(last)), XmlNode::Text(text)) => last.push_str(&text),
            (_, node) => self.children.push(node),
        }
    }

    pub(crate) fn take_children(&mut self) -> Vec<XmlNode> {
        std::mem::take(&mut self.children)
    }

    pub(crate) fn find_child_mut(&mut self, name: &str) -> Option<&mut XmlElement> {
        self.children.iter_mut().find_map(|child| match child {
            XmlNode::Element(element) if element.name == name => Some(element),
            _ => None,
        })
    }

    /// Replaces all elements with the given name. The new ones are placed before the first element
    /// whose name is in `followers`, which can have `name` itself.
    pub(crate) fn replace_children(
        &mut self,
        name: &str,
        followers: &[&str],
        elements: impl IntoIterator<Item = XmlElement>,
    ) {
        let mut elements = Some(elements);
        for child in self.take_children() {
            if let XmlNode::Element(element) = &child {
                if followers.contains(&element.name.as_str()) {
                    elements
                        .take()
                        .into_iter()
                        .flatten()
                        .for_each(|e| self.push(e));
                }
                if element.name == name {
                    continue;
                }
            }
            self.push(child);
        }
        elements.into_iter().flatten().for_each(|e| self.push(e));
    }

    /// The parts of this element that are not a part of the format, on all levels.
    pub(crate) fn unknown_elements(&self) -> Vec<&XmlElement> {
        let mut unknown = Vec::new();
        self.collect_unknown(&mut unknown);
        unknown
    }

    fn collect_unknown<'a>(&'a self, unknown: &mut Vec<&'a XmlElement>) {
        for child in self.child_elements() {
            if known_children(&self.name).contains(&child.name.as_str()) {
                child.collect_unknown(unknown);
            } else {
                unknown.push(child);
            }
        }
    }

    /// Finds a prefix that is used in this element, but is declared neither here nor in one of the
    /// `parents`.
    pub(crate) fn find_undeclared_prefix<'a>(
        &'a self,
        parents: &mut Vec<&'a XmlElement>,
    ) -> Option<&'a str> {
        parents.push(self);
        let is_declared = |prefix: &str| {
            let name = format!("xmlns:{prefix}");
            // These two are defined by XML.
            let is_builtin = matches!(prefix, "xml" | "xmlns");
            is_builtin || parents.iter().any(|e| e.attributes.contains_key(&name))
        };
        let names = self.attributes.keys().chain([&self.name]);
        let mut prefixes = names.filter_map(|name| Some(name.split_once(':')?.0));
        let own = prefixes.find(|prefix| !is_declared(prefix));
        let undeclared = own.or_else(|| {
            let mut children = self.child_elements();
            children.find_map(|child| child.find_undeclared_prefix(parents))
        });
        parents.pop();
        undeclared
    }

    /// Copies an element of a parsed document. Returns `None` when it is too deep.
    fn copy(element: &Element, depth: usize) -> Option<Self> {
        if depth > MAX_DEPTH {
            return None;
        }
        let mut copy = Self::new(&element.qualified_name().to_string());
        for (prefix, namespace) in element.namespace_declarations() {
            let name = prefix.map_or("xmlns".to_owned(), |prefix| format!("xmlns:{prefix}"));
            let uri = namespace.as_ref().map_or("", |namespace| namespace.uri());
            copy.set_attribute(&name, Some(uri));
        }
        for (name, value) in element.attributes() {
            copy.set_attribute(&name.to_string(), Some(value.as_str()));
        }
        for child in element.children() {
            if let Some(child) = child.as_element() {
                copy.push(Self::copy(&child, depth + 1)?);
            } else if let Some(text) = child.text() {
                copy.push(XmlNode::Text(text.as_str().to_owned()));
            } else if let Some(text) = child.cdata() {
                copy.push(XmlNode::Text(text.as_str().to_owned()));
            }
        }
        if !known_children(&copy.name).is_empty() {
            let is_blank = |text: &str| text.trim_matches([' ', '\t', '\n', '\r']).is_empty();
            copy.children
                .retain(|child| !matches!(child, XmlNode::Text(text) if is_blank(text)));
        }
        Some(copy)
    }

    /// Writes the element. Whitespace is only added where [`XmlElement::copy`] ignores it.
    pub(crate) fn write(&self, out: &mut String, depth: usize) {
        out.push('<');
        out.push_str(&self.name);
        for (name, value) in &self.attributes {
            out.push(' ');
            out.push_str(name);
            out.push_str("=\"");
            escape(value, true, out);
            out.push('"');
        }
        if self.children.is_empty() {
            out.push_str("/>");
            return;
        }
        out.push('>');
        let has_text = self.child_elements().count() < self.children.len();
        let is_indented = !has_text && !known_children(&self.name).is_empty();
        let start_line = |out: &mut String, depth: usize| {
            if is_indented {
                out.push('\n');
                out.push_str(&"  ".repeat(depth));
            }
        };
        for child in &self.children {
            start_line(out, depth + 1);
            match child {
                XmlNode::Element(element) => element.write(out, depth + 1),
                XmlNode::Text(text) => escape(text, false, out),
            }
        }
        start_line(out, depth);
        out.push_str("</");
        out.push_str(&self.name);
        out.push('>');
    }
}

impl From<XmlElement> for XmlNode {
    fn from(element: XmlElement) -> Self {
        XmlNode::Element(element)
    }
}

/// The elements that the format allows in the element `name`, if it is one that contains only
/// other elements.
fn known_children(name: &str) -> &'static [&'static str] {
    match name {
        "gxl" => &["graph"],
        "graph" => &["node", "edge", "annotation"],
        "node" => &["parameter", "value", "annotation", "nodevisualsetting"],
        "edge" => &["annotation", "edgevisualsetting"],
        "value" => &["exp"],
        "annotation" => &["linklist", "comment"],
        "linklist" => &["link"],
        "nodevisualsetting" => &["rect", "ellipse", "point"],
        "edgevisualsetting" => &["polyline"],
        "initialStates" => &["initialState", "input"],
        _ => &[],
    }
}

/// Escapes the value of an attribute or a text between elements. A parser of XML changes line ends
/// and tabs in attributes, and `\r` everywhere, so they are also escaped.
fn escape(text: &str, is_attribute: bool, out: &mut String) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' if is_attribute => out.push_str("&#9;"),
            '\n' if is_attribute => out.push_str("&#10;"),
            '\r' => out.push_str("&#13;"),
            c => out.push(c),
        }
    }
}

/// Whether the text only has characters that an XML document can contain.
pub(crate) fn is_xml_text(text: &str) -> bool {
    let is_valid = |c: char| match c {
        '\t' | '\n' | '\r' => true,
        '\u{FFFE}' | '\u{FFFF}' => false,
        c => c >= ' ',
    };
    text.chars().all(is_valid)
}

/// Parses a document and returns its root element. The error is a code and a message.
pub(crate) fn parse_document(bytes: &[u8]) -> Result<XmlElement, (&'static str, String)> {
    let too_deep = || {
        let message = format!("more than {MAX_DEPTH} elements of the document contain each other");
        ("document-too-deep", message)
    };
    if is_too_deep(bytes) {
        return Err(too_deep());
    }
    let document = Document::parse_bytes(bytes).map_err(|error| {
        (
            "invalid-xml",
            format!("the document is not valid XML: {error}"),
        )
    })?;
    let root = document.root().expect("a parsed document has a root");
    XmlElement::copy(&root, 0).ok_or_else(too_deep)
}

/// Checks the depth before the document is parsed, because the time that the XML parser needs grows
/// with the square of the depth. The result only has to be exact for valid documents.
fn is_too_deep(document: &[u8]) -> bool {
    let mut depth = 0usize;
    let mut rest = document;
    let skip_after = |rest: &mut &[u8], end: &[u8]| {
        let found = rest.windows(end.len()).position(|window| window == end);
        *rest = &rest[found.map_or(rest.len(), |start| start + end.len())..];
    };
    while depth <= MAX_DEPTH + 1 {
        skip_after(&mut rest, b"<");
        match rest {
            [] => return false,
            [b'!', b'-', b'-', ..] => skip_after(&mut rest, b"-->"),
            [b'!', b'[', ..] => skip_after(&mut rest, b"]]>"),
            [b'?', ..] => skip_after(&mut rest, b"?>"),
            [b'!', ..] => {}
            [b'/', ..] => depth = depth.saturating_sub(1),
            _ => {
                let mut quote = None;
                let end = rest.iter().position(|&byte| {
                    match quote {
                        Some(open) if open == byte => quote = None,
                        None if matches!(byte, b'"' | b'\'') => quote = Some(byte),
                        _ => {}
                    }
                    byte == b'>' && quote.is_none()
                });
                let end = end.unwrap_or(rest.len());
                if !rest[..end].ends_with(b"/") {
                    depth += 1;
                }
                rest = &rest[end..];
            }
        }
    }
    true
}

/// Finds the document type of a valid XML document, which the parser of XML ignores.
///
/// Returns `None` when there is no declaration, and an error when the declaration has another form
/// than `<!DOCTYPE name SYSTEM "identifier">`.
pub(crate) fn find_document_type(text: &str) -> Option<Result<String, ()>> {
    let mut rest = text.trim_start_matches('\u{FEFF}').trim_start();
    loop {
        let end = if rest.starts_with("<!--") {
            "-->"
        } else if rest.starts_with("<?") {
            "?>"
        } else {
            break;
        };
        rest = rest.split_once(end)?.1.trim_start();
    }
    let declaration = rest
        .get(..9)
        .filter(|start| start.eq_ignore_ascii_case("<!DOCTYPE"))
        .map(|_| rest[9..].trim_start())?;
    let identifier = || {
        let (_, rest) = declaration.split_once(char::is_whitespace)?;
        let rest = rest.trim_start().strip_prefix("SYSTEM")?.trim_start();
        let quote = rest.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        let (identifier, rest) = rest[1..].split_once(quote)?;
        let is_simple = rest.trim_start().starts_with('>') && !identifier.contains(['<', '>']);
        is_simple.then(|| identifier.to_owned())
    };
    Some(identifier().ok_or(()))
}
