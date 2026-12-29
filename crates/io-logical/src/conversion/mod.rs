//! What the conversions of all formats have in common: the options and results, which are public,
//! and the internal helpers.

pub(crate) mod annotations;
pub(crate) mod boolean;
pub(crate) mod levels;
pub(crate) mod log;
pub(crate) mod names;
mod options;
pub(crate) mod regulations;
mod result;

pub use options::{ConversionOptions, Dynamics, Renaming};
pub use result::{Conversion, ConversionError, ReportEntry};
