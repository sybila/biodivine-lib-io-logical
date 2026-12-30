use crate::annotation::check_text;
use crate::error::ModelError;
use crate::variable::check_word;
use crate::xml::XmlElement;

/// A named set of initial states: the levels that some of the variables can have.
///
/// A variable can have several levels. The set then contains the states for all of them. A
/// variable that is not mentioned can have any level.
///
/// ```
/// use biodivine_lib_io_ginsim::InitialState;
///
/// let state = InitialState::new("start", [("A", vec![0]), ("B", vec![1, 2])]).expect("valid");
/// assert_eq!(state.name(), "start");
/// assert_eq!(state.levels().last(), Some(("B", [1, 2].as_slice())));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct InitialState {
    name: String,
    levels: Vec<(String, Vec<u32>)>,
}

impl InitialState {
    /// Creates a set of states from its name and the levels of the variables. The name can be
    /// empty.
    ///
    /// # Errors
    ///
    /// - [`ModelError::InvalidText`] when an XML file cannot contain the name, or when the
    ///   identifier of a variable is empty or contains whitespace or `;`;
    /// - [`ModelError::Empty`] when a variable has no levels.
    pub fn new<T: Into<String>>(
        name: impl Into<String>,
        levels: impl IntoIterator<Item = (T, Vec<u32>)>,
    ) -> Result<Self, ModelError> {
        let check = |(variable, levels): (T, Vec<u32>)| {
            let variable = check_word(variable)?;
            if variable.contains(';') {
                let reason = "`;` separates the levels";
                return Err(ModelError::InvalidText {
                    text: variable,
                    reason,
                });
            }
            if levels.is_empty() {
                return Err(ModelError::Empty("the list of levels of a variable"));
            }
            Ok((variable, levels))
        };
        Ok(Self {
            name: check_text(name)?,
            levels: levels.into_iter().map(check).collect::<Result<_, _>>()?,
        })
    }

    /// The name, or an empty text when there is none.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The identifiers of the variables and their possible levels, in the order of the file.
    pub fn levels(&self) -> impl Iterator<Item = (&str, &[u32])> {
        let levels = self.levels.iter();
        levels.map(|(variable, levels)| (variable.as_str(), levels.as_slice()))
    }

    /// Reads an element. The parts of its value that are not valid are ignored.
    pub(crate) fn read(element: &XmlElement) -> Self {
        let value = element.attribute("value").unwrap_or_default();
        Self {
            name: element.attribute("name").unwrap_or_default().to_owned(),
            levels: value.split_whitespace().filter_map(parse_levels).collect(),
        }
    }

    pub(crate) fn write(self, element_name: &str) -> XmlElement {
        let mut value = String::new();
        for (variable, levels) in self.levels {
            if !value.is_empty() {
                value.push(' ');
            }
            value.push_str(&variable);
            for level in levels {
                value.push_str(&format!(";{level}"));
            }
        }
        XmlElement::new(element_name)
            .with_attribute("name", self.name)
            .with_attribute("value", value)
    }
}

/// Parses a variable and its levels, for example `A;1;2`.
pub(crate) fn parse_levels(text: &str) -> Option<(String, Vec<u32>)> {
    let (variable, levels) = text.split_once(';')?;
    let levels: Result<_, _> = levels.split(';').map(str::parse).collect();
    let levels = levels.ok()?;
    (!variable.is_empty()).then(|| (variable.to_owned(), levels))
}
