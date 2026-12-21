//! Writing a [`BnetModel`] back as a `.bnet` file.

use std::fmt;
use std::sync::OnceLock;

use biodivine_lib_io_core::Dialect;

use crate::dialect::dialect as format_dialect;
use crate::model::{BnetModel, Element};

/// The dialect, built once: building it validates the operator data, which is fixed.
fn dialect() -> &'static Dialect {
    static DIALECT: OnceLock<Dialect> = OnceLock::new();
    DIALECT.get_or_init(|| format_dialect().clone())
}

impl fmt::Display for BnetModel {
    /// Writes the file: the header line, then every rule and comment in the order the model
    /// holds them. Line ends are plain `\n`; the spacing is the canonical `target, function`
    /// with single spaces after the commas.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "{}", self.header.render())?;
        for element in &self.elements {
            match element {
                Element::Rule(rule) => {
                    write!(
                        f,
                        "{}, {}",
                        rule.target(),
                        dialect().print_expression(rule.function())
                    )?;
                    if let Some(probability) = rule.probability_text() {
                        write!(f, ", {probability}")?;
                    }
                    writeln!(f)?;
                }
                Element::Comment(text) => writeln!(f, "#{text}")?,
            }
        }
        Ok(())
    }
}

impl std::str::FromStr for BnetModel {
    type Err = biodivine_lib_io_core::ParseError;

    /// Parses a `.bnet` file. The warnings of a parse that succeeded with complaints are
    /// dropped here; use [`BnetModel::parse`] to see them.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Ok(BnetModel::parse(s)?.into_value())
    }
}
