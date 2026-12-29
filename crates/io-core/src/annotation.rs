use std::fmt::{self, Display};

/// Why an [`Annotation`] cannot have the given content.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("an annotation cannot have more than one line, or a backtick in its path")]
pub struct InvalidAnnotation;

/// An annotation: a value with a path that says what the value describes.
///
/// Annotations are lines that start with `#!`. They are a part of the `.aeon` format. In other text
/// formats in which `#` starts a comment, they can be written as comments. The path is a list of keys,
/// from the most general one to the most specific one. It can be empty. The meaning of the keys
/// depends on the tool that uses them.
///
/// Each annotation is one line. A longer text is written as several annotations with the same path,
/// one for each line of the text.
///
/// ```
/// use biodivine_lib_io_core::Annotation;
///
/// let position = Annotation::new(["layout", "v_a"], "10,20").expect("valid");
/// assert_eq!(position.to_string(), "#!layout:v_a:10,20");
///
/// // Text that contains special characters is escaped.
/// let note = Annotation::new(["my note"], "see: page 3").expect("valid");
/// assert_eq!(note.to_string(), "#!`my note`:#`see: page 3`#");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Annotation {
    path: Vec<String>,
    value: String,
}

impl Annotation {
    /// Creates an annotation.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidAnnotation`] when a part of the path contains a backtick, or
    /// when any text contains a line end.
    pub fn new(
        path: impl IntoIterator<Item = impl Into<String>>,
        value: impl Into<String>,
    ) -> Result<Self, InvalidAnnotation> {
        let path: Vec<String> = path.into_iter().map(Into::into).collect();
        let value = value.into();
        let is_valid_path = path.iter().all(|key| !key.contains(['\n', '\r', '`']));
        if !is_valid_path || value.contains(['\n', '\r']) {
            return Err(InvalidAnnotation);
        }
        Ok(Self { path, value })
    }

    /// Reads the text of one line after the `#!`. Every text is an annotation: what is not a part of
    /// the path is the value.
    ///
    /// ```
    /// use biodivine_lib_io_core::Annotation;
    ///
    /// let position = Annotation::parse("layout:v_a:10,20");
    /// assert_eq!(position.path(), ["layout", "v_a"]);
    /// assert_eq!(position.value(), "10,20");
    /// ```
    pub fn parse(line: &str) -> Self {
        let mut path = Vec::new();
        let mut rest = line;
        while let Some((key, after)) = split_key(rest) {
            path.push(key.to_owned());
            rest = after;
        }
        let value = rest.trim();
        let escaped = value
            .strip_prefix("#`")
            .and_then(|value| value.strip_suffix("`#"));
        Self {
            path,
            value: escaped.unwrap_or(value).to_owned(),
        }
    }

    /// The keys of the path.
    pub fn path(&self) -> &[String] {
        &self.path
    }

    /// The value. It is empty when the annotation only has a path.
    pub fn value(&self) -> &str {
        &self.value
    }
}

/// Splits off the first key of a path, which is a plain word or a text in backticks, followed by a
/// colon.
fn split_key(text: &str) -> Option<(&str, &str)> {
    let text = text.trim_start();
    let (key, rest) = match text.strip_prefix('`') {
        Some(text) => text.split_once('`')?,
        None => text.split_at(text.find(|c| !is_plain(c)).unwrap_or(text.len())),
    };
    Some((key, rest.trim_start().strip_prefix(':')?))
}

/// Whether a key can contain `c` without being escaped.
fn is_plain(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

impl Display for Annotation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("#!")?;
        for key in &self.path {
            if key.chars().all(is_plain) {
                write!(f, "{key}:")?;
            } else {
                write!(f, "`{key}`:")?;
            }
        }
        let value = &self.value;
        let looks_escaped = value.starts_with("#`") && value.ends_with("`#");
        if value.contains(':') || looks_escaped || value.trim() != value {
            write!(f, "#`{value}`#")
        } else {
            f.write_str(value)
        }
    }
}
