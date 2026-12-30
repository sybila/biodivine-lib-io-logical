use crate::annotation::Annotation;
use crate::error::ModelError;
use crate::expression::is_valid_id;
use crate::variable::{check_word, level};
use crate::xml::XmlElement;
use std::collections::BTreeSet;
use std::fmt::{self, Display};

/// The effect of a regulator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Sign {
    /// The regulator increases the level of its target.
    Positive,
    /// The regulator decreases the level of its target.
    Negative,
    /// The regulator can increase and decrease the level of its target.
    Dual,
    /// The effect is not known.
    Unknown,
}

impl Sign {
    /// The sign as it is written in a file, for example `positive`.
    pub fn as_str(&self) -> &'static str {
        match self {
            Sign::Positive => "positive",
            Sign::Negative => "negative",
            Sign::Dual => "dual",
            Sign::Unknown => "unknown",
        }
    }

    pub(crate) fn parse(text: &str) -> Option<Self> {
        let all = [Sign::Positive, Sign::Negative, Sign::Dual, Sign::Unknown];
        all.into_iter().find(|sign| sign.as_str() == text.trim())
    }
}

impl Display for Sign {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// An edge of a model: a regulation of one variable by another one, or by itself.
///
/// An edge is *active* from the level [`Edge::min_level`] of its source. There can be several edges
/// between the same variables, for example with different signs for different levels. Then each of
/// them ends where the next one begins.
///
/// ```
/// use biodivine_lib_io_ginsim::{Edge, Sign};
///
/// let mut edge = Edge::new("A", "B").expect("valid");
/// edge.set_min_level(Some(2));
/// edge.set_sign(Some(Sign::Negative));
/// assert_eq!(edge.id(), Some("A:B"));
/// assert_eq!((edge.source(), edge.target()), ("A", "B"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Edge {
    pub(crate) element: XmlElement,
}

impl Edge {
    /// Creates an edge between two variables, with the identifier `source:target`. It has no levels
    /// and no sign.
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::InvalidId`] when one of the texts cannot be the identifier of a
    /// variable.
    pub fn new(source: impl Into<String>, target: impl Into<String>) -> Result<Self, ModelError> {
        let (source, target) = (source.into(), target.into());
        for id in [&source, &target] {
            if !is_valid_id(id) {
                return Err(ModelError::InvalidId { id: id.clone() });
            }
        }
        let element = XmlElement::new("edge")
            .with_attribute("id", format!("{source}:{target}"))
            .with_attribute("from", source)
            .with_attribute("to", target);
        Ok(Self { element })
    }

    /// The identifier, which [parameters](crate::Parameter) use. It should be unique, but this is
    /// only checked when a parameter refers to it.
    pub fn id(&self) -> Option<&str> {
        self.element.attribute("id")
    }

    /// Sets the identifier. When there are several edges between the same variables, their
    /// identifiers usually are `source:target:1`, `source:target:2`, and so on.
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::InvalidText`] when the text is empty or contains whitespace.
    pub fn set_id(&mut self, id: impl Into<String>) -> Result<(), ModelError> {
        self.element.set_attribute("id", Some(check_word(id)?));
        Ok(())
    }

    /// The identifier of the regulator.
    pub fn source(&self) -> &str {
        self.element.attribute("from").unwrap_or_default()
    }

    /// The identifier of the regulated variable.
    pub fn target(&self) -> &str {
        self.element.attribute("to").unwrap_or_default()
    }

    /// The lowest level of the source for which the edge is active (the *threshold*). An edge
    /// without it is active from level 1.
    ///
    /// When the edge has [effects](Edge::effects), it begins at their levels instead.
    pub fn min_level(&self) -> Option<u32> {
        level(&self.element, "minvalue")
    }

    /// Sets or removes the lowest active level.
    pub fn set_min_level(&mut self, level: Option<u32>) {
        self.element.set_attribute("minvalue", level);
    }

    /// The highest level of the source for which the edge is active. This is only information for the
    /// reader: GINsim writes it when there is a next edge, but it does not use it.
    pub fn max_level(&self) -> Option<u32> {
        level(&self.element, "maxvalue")
    }

    /// Sets or removes the highest active level.
    pub fn set_max_level(&mut self, level: Option<u32>) {
        self.element.set_attribute("maxvalue", level);
    }

    /// The levels at which the edge begins. There can be several ones only when it has effects.
    pub(crate) fn active_from(&self) -> BTreeSet<u32> {
        let mut levels: BTreeSet<u32> = self.effects().map(|(level, _)| level).collect();
        if levels.is_empty() {
            levels.insert(self.min_level().unwrap_or(1));
        }
        levels
    }

    /// The sign, if it is given. Some edges have [`Edge::effects`] instead.
    pub fn sign(&self) -> Option<Sign> {
        self.element.attribute("sign").and_then(Sign::parse)
    }

    /// Sets or removes the sign. This also removes the [effects](Edge::effects).
    pub fn set_sign(&mut self, sign: Option<Sign>) {
        self.element.set_attribute("sign", sign);
        self.element.set_attribute("effects", None::<&str>);
    }

    /// The signs for different levels of the source, in the order of the file. An edge has either a
    /// sign or effects.
    pub fn effects(&self) -> impl Iterator<Item = (u32, Sign)> {
        let effects = self.element.attribute("effects").unwrap_or_default();
        effects.split_whitespace().filter_map(parse_effect)
    }

    /// The links and the comment.
    pub fn annotation(&self) -> Annotation {
        Annotation::read(&self.element)
    }

    /// Replaces the links and the comment.
    pub fn set_annotation(&mut self, annotation: Annotation) {
        annotation.write(&mut self.element, &["edgevisualsetting"]);
    }

    /// The whole content of the edge in the file. Use it to read the content without methods of its
    /// own, such as the points and the style of the line.
    pub fn element(&self) -> &XmlElement {
        &self.element
    }

    /// The elements in this edge that the format does not define. They are kept when the model is
    /// written.
    pub fn unknown_elements(&self) -> impl Iterator<Item = &XmlElement> {
        self.element.unknown_elements().into_iter()
    }
}

/// Parses one effect, for example `1:positive`.
pub(crate) fn parse_effect(text: &str) -> Option<(u32, Sign)> {
    let (level, sign) = text.split_once(':')?;
    Some((level.parse().ok()?, Sign::parse(sign)?))
}
