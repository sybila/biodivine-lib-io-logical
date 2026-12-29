use crate::ModelError;
use std::fmt::{self, Display};

/// A comment of a `.bnd` or `.cfg` file.
///
/// A comment with one line is written `// text`, and a comment with several lines `/* text */`.
///
/// ```
/// use biodivine_lib_io_maboss::Comment;
///
/// assert_eq!(Comment::new(" An input.").unwrap().to_string(), "// An input.");
/// assert_eq!(Comment::new("\nTwo\nlines\n").unwrap().to_string(), "/*\nTwo\nlines\n*/");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Comment(String);

impl Comment {
    /// Creates a comment from its text, without the marks around it.
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::InvalidComment`] when the text has several lines and contains `*/`.
    pub fn new(text: impl Into<String>) -> Result<Self, ModelError> {
        let text = text.into();
        if text.contains(['\n', '\r']) && text.contains("*/") {
            return Err(ModelError::InvalidComment);
        }
        Ok(Self(text))
    }

    /// The text of the comment, without the marks around it.
    pub fn text(&self) -> &str {
        &self.0
    }
}

impl Display for Comment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0.contains(['\n', '\r']) {
            write!(f, "/*{}*/", self.0)
        } else {
            write!(f, "//{}", self.0)
        }
    }
}
