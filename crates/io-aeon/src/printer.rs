//! Writing a [`AeonModel`] back as a `.aeon` file.

use std::fmt;
use std::sync::OnceLock;

use biodivine_lib_io_core::Dialect;

use crate::dialect::dialect as format_dialect;
use crate::model::{AeonModel, Element};

/// The dialect, built once: building it validates the operator data, which is fixed.
fn dialect() -> &'static Dialect {
    static DIALECT: OnceLock<Dialect> = OnceLock::new();
    DIALECT.get_or_init(|| format_dialect().clone())
}

/// Prints an expression in the `.aeon` dialect, with the smallest number of parentheses that
/// makes the output parse back to the same expression.
pub(crate) fn expression_text(expression: &biodivine_lib_io_core::Expression) -> String {
    dialect().print_expression(expression)
}

impl fmt::Display for AeonModel {
    /// Writes the file: every regulation, update function, comment and annotation in the order
    /// the model holds them, one per line. Line ends are plain `\n`; the spacing is the
    /// canonical `source -sign target` and `$target: function`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for element in &self.elements {
            match element {
                Element::Regulation(regulation) => writeln!(f, "{regulation}")?,
                Element::UpdateFunction(function) => writeln!(f, "{function}")?,
                Element::Comment(text) => writeln!(f, "#{text}")?,
                Element::Annotation(annotation) => writeln!(f, "{annotation}")?,
            }
        }
        Ok(())
    }
}

impl std::str::FromStr for AeonModel {
    type Err = biodivine_lib_io_core::ParseError;

    /// Parses a `.aeon` file. The warnings of a parse that succeeded with complaints are
    /// dropped here; use [`AeonModel::parse`] to see them.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Ok(AeonModel::parse(s)?.into_value())
    }
}
