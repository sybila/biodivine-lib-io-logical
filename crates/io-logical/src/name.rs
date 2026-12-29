use crate::ModelError;
use std::fmt::{self, Display};
use std::str::FromStr;

/// The name that identifies a variable in a model.
///
/// It can be any text that is not empty. Each file format has its own rules for names, which
/// matter only when a model is converted to that format.
///
/// ```
/// use biodivine_lib_io_logical::VariableName;
///
/// let name = VariableName::new("NF-κB (active)").expect("not empty");
/// assert_eq!(name.as_str(), "NF-κB (active)");
/// assert!(VariableName::new("").is_err());
/// ```
///
/// The macro [`variable_name!`](crate::variable_name!) creates a name from a literal.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct VariableName(String);

/// The name that identifies an uninterpreted function in a model.
///
/// It can be any text that is not empty, as for a [`VariableName`]. The names of functions and
/// variables are independent, so both can have the same text.
///
/// ```
/// use biodivine_lib_io_logical::FunctionName;
///
/// let name = FunctionName::new("f").expect("not empty");
/// assert_eq!(name.as_str(), "f");
/// assert!(FunctionName::new("").is_err());
/// ```
///
/// The macro [`function_name!`](crate::function_name!) creates a name from a literal.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FunctionName(String);

/// Implements everything that all types of names have in common.
macro_rules! implement_name {
    ($name:ident) => {
        impl $name {
            /// Creates a name from its text.
            ///
            /// # Errors
            ///
            /// Returns [`ModelError::EmptyName`] when the text is empty.
            pub fn new(name: impl Into<String>) -> Result<Self, ModelError> {
                let name = name.into();
                if name.is_empty() {
                    return Err(ModelError::EmptyName);
                }
                Ok(Self(name))
            }

            /// The name as text.
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }

        impl FromStr for $name {
            type Err = ModelError;

            fn from_str(s: &str) -> Result<Self, Self::Err> {
                Self::new(s)
            }
        }
    };
}

implement_name!(VariableName);
implement_name!(FunctionName);
