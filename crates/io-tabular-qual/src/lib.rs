//! Reading and writing logical models in the TabularQual format.
//!
//! [TabularQual](https://github.com/sys-bio/TabularQual) describes a Boolean or multi-valued model
//! with spreadsheets. It has the same content as an SBML model with the package *qual*, but people
//! can edit it in Excel. A model has a sheet with its species, and a sheet with their rules:
//!
//! | Species_ID | Name | MaxLevel |
//! | --- | --- | --- |
//! | `RELA` | Transcription factor p65 | 2 |
//! | `IkBa` | IκBα (inhibitor) | 1 |
//!
//! | Target | Level | Rule |
//! | --- | --- | --- |
//! | `RELA` | 2 | `!IkBa` |
//! | `RELA` | 1 | `!IkBa \| RELA >= 2` |
//! | `IkBa` | 1 | `RELA:2` |
//!
//! # Example
//!
//! This example reads the two sheets from CSV files, and prints the rules for each species.
//!
//! ```
//! use biodivine_lib_io_tabular_qual::{TabularQualModel, dialect};
//!
//! let files = [
//!     ("Toy_Species.csv", "Species_ID,MaxLevel\nRELA,2\nIkBa,1\n"),
//!     ("Toy_Transitions.csv", "Target,Level,Rule\nRELA,1,!IkBa | RELA >= 2\nRELA,2,!IkBa\nIkBa,1,RELA:2\n"),
//! ];
//! let model = TabularQualModel::read_parts(files).expect("valid").into_value();
//!
//! let mut lines = Vec::new();
//! for function in model.update_functions() {
//!     for term in function.terms() {
//!         let rule = dialect().print_expression(term.rule());
//!         lines.push(format!("{} = {} if {rule}", term.target(), term.level()));
//!     }
//! }
//! assert_eq!(lines, [
//!     "RELA = 2 if !IkBa",
//!     "RELA = 1 if !IkBa | RELA >= 2",
//!     "IkBa = 1 if RELA >= 2",
//! ]);
//! ```
//!
//! # What to read next
//!
//! - [`TabularQualModel`] is the content of all sheets. It has methods to read and write CSV files
//!   and Excel workbooks, and to change the model.
//! - [`Species`], [`Transition`] and [`Interaction`] are the rows of the sheets, and
//!   [`Annotation`] is a link from a row to an external database. The small types [`SpeciesType`]
//!   and [`Sign`] are values of cells.
//! - [`UpdateFunction`] contains all transitions of one species.
//! - [`ModelInfo`] is the information about the model as a whole, for example its authors.
//! - [`OtherSheet`] is a sheet that is not a part of the format.
//! - [`dialect`] gives the rules for the expressions of the format. Use it to parse or print a
//!   single rule.
//! - [`ModelError`] says why a change of a model was rejected. [`ParseError`] contains the problems
//!   of a file. [`ReadError`] and [`WriteError`] also include the problems of the file system.
#![cfg_attr(
    feature = "xlsx",
    doc = "- [`WorkbookOptions`] has the limits for reading Excel workbooks."
)]
//! - The document [`docs/tabular-qual.md`](https://github.com/sybila/biodivine-lib-io-logical/blob/main/crates/io-tabular-qual/docs/tabular-qual.md)
//!   describes where the specification is not clear, or where other tools behave differently.
//!
//! The types for expressions and diagnostics come from the crate `biodivine-lib-io-core`, which is
//! shared by the libraries for all formats. This crate exports the ones that appear in its API.
//!
//! # Features of the crate
//!
//! CSV files are always supported. The feature `xlsx`, which is off by default, adds Excel
//! workbooks. It needs several additional dependencies.
//!
//! # The format
//!
//! | sheet | required | content | required columns |
//! | --- | --- | --- | --- |
//! | *Model* | no | information about the model, one field in each row, without a header | |
//! | *Species* | yes | the variables of the model | `Species_ID` or `Name` |
//! | *Transitions* | yes | the rules | `Target` and `Rule` |
//! | *Interactions* | no | known relations between species | `Target` and `Source` |
//!
//! In a directory, each sheet is a file `<Sheet>.csv` or `<prefix>_<Sheet>.csv`. In a workbook, it
//! is a worksheet. The columns can have any order, and empty rows are ignored. The columns
//! `Relation`, `Identifier` and `Notes` can be repeated with numbers, for example `Notes1` and
//! `Notes2`.
//!
//! Rules have this grammar:
//!
//! ```text
//! Rule     = Name | Name Operator Level | "TRUE" | "FALSE" | Level
//!          | "!" Rule
//!          | "(" Rule ")"
//!          | Rule "&" Rule
//!          | Rule "^" Rule
//!          | Rule "|" Rule
//! Operator = ">=" | ">" | "<=" | "<" | "=" | "==" | "!=" | ":"
//! ```
//!
//! - The operators in the order from the tightest one: comparisons, `!`, `&`, `^` (exclusive or),
//!   `|`. This means that `!A >= 2` is the negation of `A >= 2`.
//! - A name alone means that the level is at least 1, and `A:2` is the same as `A >= 2`.
//! - A number alone is a constant: `0` is false, and every other number is true.
//! - A name is the id of a species, or else its name. It must be in double quotes when it has other
//!   characters than letters, digits and `_`, for example `"NF-kB (active)"`.
//!
//! The rows with the same target are one update function: the species has the highest level whose
//! rule holds, or the level 0 when no rule holds.
//!
//! ## One text with all sheets
//!
//! [`TabularQualModel::parse`] and the [`Display`](std::fmt::Display) implementation of the model
//! use a text with all CSV files, for example for tests or for the clipboard. This text is not a
//! part of the format, and other tools do not know it. Each file begins with a line with its name:
//!
//! ```text
//! === Species.csv
//! Species_ID,MaxLevel
//! RELA,2
//!
//! === Transitions.csv
//! Target,Rule
//! RELA,TRUE
//! ```
//!
//! ## What is kept
//!
//! A model that is written and read again is equal to the original one. Columns, fields and sheets
//! that are not a part of the format are kept too. The files are written in a standard form, and
//! these properties of the original files are not kept:
//!
//! - the order of the sheets and columns, and columns without any text;
//! - whitespace around the text of a cell, and empty rows;
//! - redundant parentheses in rules, and the forms `A:2` and `A == 2`;
//! - texts in columns without a name, which are reported with a warning;
//! - the formatting of a workbook.
//!
//! # Diagnostic codes
//!
//! The result contains the problems of all sheets. The parser uses these codes:
//!
//! | code | severity | meaning |
//! | --- | --- | --- |
//! | `missing-sheet` | error | there is no sheet *Species* or *Transitions* |
//! | `duplicate-sheet` | error | there are two sheets with the same meaning or name |
//! | `invalid-sheet-name` | error | a sheet or a file has a name that cannot be used |
//! | `missing-sheet-name` | error | one text with all sheets does not begin with a name of a file |
//! | `invalid-csv` | error | a closing quote is missing |
//! | `invalid-workbook` | error | the file is not an Excel workbook |
//! | `workbook-too-large` | error | the workbook is above the limit |
//! | `missing-column` | error | a required column is missing |
//! | `duplicate-column` | error | there are two columns with the same name |
//! | `missing-identifier` | error | a species has neither an id nor a name |
//! | `duplicate-identifier` | error | two species have the same id |
//! | `missing-species` | error | a target or a source is empty |
//! | `unknown-species` | error | a target, a source or a name in a rule is not a species |
//! | `invalid-level` | error | a level is not a non-negative integer |
//! | `missing-rule` | error | a transition has no rule |
//! | `invalid-comparison` | error | a comparison is not between a species and a level |
//! | `invalid-constant` | error | a number in a rule is too large |
//! | `unknown-sheet` | warning | a sheet is not a part of the format, and it is not a sheet of the official template |
//! | `unknown-column` | warning | a column is not a part of the format |
//! | `unknown-field` | warning | a field of the sheet *Model* is not a part of the format |
//! | `unknown-value` | warning | a type, a constant, a sign or a relation is not a value of the format |
//! | `unnamed-column` | warning | a text is ignored, because its column has no name |
//! | `duplicate-field` | warning | a field of the sheet *Model* is repeated, and only the last one is used |
//! | `duplicate-name` | warning | several species have the same name |
//! | `invalid-identifier` | warning | an id is not valid in SBML |
//! | `shared-identifier` | warning | transitions with different targets have the same id |
//! | `initial-level-above-maximum` | warning | the initial level of a species is above its maximum |
//!
//! Problems in the syntax of a rule have the codes that are listed in the documentation of
//! `biodivine-lib-io-core`.

mod annotation;
mod cells;
mod csv;
mod dialect;
mod error;
mod index;
mod info;
mod interaction;
mod model;
mod other_sheet;
mod parser;
mod rule;
mod species;
#[cfg(test)]
mod tests;
mod transition;
#[cfg(feature = "xlsx")]
mod workbook;

pub use crate::annotation::Annotation;
pub use crate::dialect::dialect;
pub use crate::error::{ModelError, ReadError, WriteError};
pub use crate::info::ModelInfo;
pub use crate::interaction::{Interaction, Sign};
pub use crate::model::TabularQualModel;
pub use crate::other_sheet::OtherSheet;
pub use crate::species::{Species, SpeciesType};
pub use crate::transition::{Transition, UpdateFunction};
#[cfg(feature = "xlsx")]
pub use crate::workbook::WorkbookOptions;
pub use biodivine_lib_io_core::{
    Diagnostic, Dialect, Expression, ParseError, Parsed, Position, Severity, Span,
};
