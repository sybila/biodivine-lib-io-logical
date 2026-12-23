use crate::annotation::impl_row;
use crate::cells::Cells;
use crate::transition::write_reference;
use std::fmt::{self, Display};

/// The sign of an [`Interaction`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Sign {
    /// The source increases the level of the target.
    Positive,
    /// The source decreases the level of the target.
    Negative,
    /// The source does both, depending on other species.
    Dual,
    /// The sign is not known.
    Unknown,
}

impl Sign {
    /// The letter case is ignored, as in other tools.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        match text.to_ascii_lowercase().as_str() {
            "positive" => Some(Sign::Positive),
            "negative" => Some(Sign::Negative),
            "dual" => Some(Sign::Dual),
            "unknown" => Some(Sign::Unknown),
            _ => None,
        }
    }
}

impl Display for Sign {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Sign::Positive => "positive",
            Sign::Negative => "negative",
            Sign::Dual => "dual",
            Sign::Unknown => "unknown",
        })
    }
}

/// One row of the sheet *Interactions*: the source is a regulator of the target.
///
/// The interactions describe the model for its readers. They have no effect on the update
/// functions, and this crate does not check that they agree with the rules.
///
/// ```
/// use biodivine_lib_io_tabular_qual::{Interaction, Sign};
///
/// let mut interaction = Interaction::new("A", "B");
/// interaction.set_sign(Some(Sign::Negative));
/// interaction.add_annotation("isDescribedBy", "pubmed:16873462");
/// assert_eq!(interaction.source(), "A");
/// assert_eq!(interaction.target(), "B");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Interaction {
    pub(crate) cells: Cells,
}

impl Interaction {
    /// Creates an interaction. Both arguments are ids or names of species, without quotes.
    pub fn new(source: &str, target: &str) -> Self {
        let mut cells = Cells::default();
        cells.set("Source", source);
        cells.set("Target", target);
        Self { cells }
    }

    /// The id or the name of the regulator, without quotes.
    pub fn source(&self) -> &str {
        self.cells.get("Source").unwrap_or_default()
    }

    /// The id or the name of the regulated species, without quotes.
    pub fn target(&self) -> &str {
        self.cells.get("Target").unwrap_or_default()
    }

    /// The value in the column `Sign`. It is `None` when the cell is empty, or when it has an
    /// unknown value.
    pub fn sign(&self) -> Option<Sign> {
        Sign::parse(self.cells.get("Sign")?)
    }

    /// Sets the value in the column `Sign`.
    pub fn set_sign(&mut self, sign: Option<Sign>) {
        let text = sign.map(|sign| sign.to_string());
        self.cells.set("Sign", &text.unwrap_or_default());
    }

    fn text_of(&self, column: &str) -> String {
        match column {
            "Source" => write_reference(self.source()),
            "Target" => write_reference(self.target()),
            _ => self.cells.get(column).unwrap_or_default().to_owned(),
        }
    }
}

impl_row!(Interaction, INTERACTIONS, "isDescribedBy");
