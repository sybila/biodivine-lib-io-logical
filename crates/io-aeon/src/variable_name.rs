use crate::ModelError;
use crate::dialect::{dialect, is_constant};
use std::fmt::{self, Display};
use std::str::FromStr;

/// The name of a variable.
///
/// A name consists of letters and numbers (of any alphabet), `_`, `{` and `}`. It can start with
/// any of them. The constants `true`, `false`, `0`, `1`, `True` and `False` are not names.
///
/// ```
/// use biodivine_lib_io_aeon::VariableName;
///
/// let name = VariableName::new("Gene_1").expect("a valid name");
/// assert_eq!(name.as_str(), "Gene_1");
/// assert!(VariableName::new("Gene 1").is_err());
/// assert!(VariableName::new("1").is_err());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct VariableName(String);

impl VariableName {
    /// Creates a name from its text.
    ///
    /// # Errors
    ///
    /// - [`ModelError::InvalidName`] when the text is empty or has other characters;
    /// - [`ModelError::ConstantName`] when the text is a constant.
    pub fn new(name: impl Into<String>) -> Result<Self, ModelError> {
        let name = name.into();
        if !dialect().identifier().matches(&name) {
            Err(ModelError::InvalidName { name })
        } else if is_constant(&name) {
            Err(ModelError::ConstantName { name })
        } else {
            Ok(Self(name))
        }
    }

    /// The name as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Display for VariableName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for VariableName {
    type Err = ModelError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::new(s)
    }
}
