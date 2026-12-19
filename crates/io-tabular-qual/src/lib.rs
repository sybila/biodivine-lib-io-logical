//! Reading and writing the TabularQual format: a tabular format for Boolean and multi-valued
//! regulatory networks, distributed as a set of CSV files (or as an XLSX workbook, which the
//! `xlsx` feature adds).
//!
//! A model is a set of numbered **sheets**: **Species** and **Transitions** are required, **Model**
//! and **Interactions** are optional (specification §2.1). In the CSV form every sheet is one
//! file, `<prefix>_<Sheet>.csv`; the specification is file-format independent (§2). This crate
//! reads and writes the CSV form:
//!
//! ```text
//! Model:        key,value rows — the metadata of the model (§2.2.1);
//! Species:      one row per species: id, name, compartment, type, constant,
//!               initial and maximum level, annotated identifiers, notes (§2.2.2);
//! Transitions:  one row per rule: target, level, the rule itself, annotated
//!               identifiers, notes (§2.2.4);
//! Interactions: one row per annotated relation: target, source, sign (§2.2.3).
//! ```
//!
//! Every other sheet — the template's README and Appendix, or anything else — is kept as ignored
//! content and written back unchanged, and so are unknown columns and unknown fields. Nothing is
//! dropped silently.
//!
//! # The rules
//!
//! The `Rule` column of the Transitions sheet holds a Boolean or multi-valued expression:
//!
//! ```text
//! Rule       = Or;
//! Or         = Xor { "|" Xor };
//! Xor        = And { "^" And };
//! And        = Not { "&" Not };
//! Not        = "!" Not | Comparison;
//! Comparison = Name [ (">=" | ">" | "<=" | "<" | "=" | "==" | "!=") Level ]
//!            | Name ":" Level;              (* `A:2` reads `A >= 2` *)
//! Name       = Ident | QuotedName;          (* `Ident` is an SBML SId *)
//! Level      = Integer;
//! Primary    = Name | Level | "TRUE" | "FALSE" | "(" Rule ")";
//! ```
//!
//! with the precedence of the specification: comparisons bind tightest and form atomic terms,
//! then `!`, then `&`, then `^`, then `|`; every binary operator groups to the left. So in this
//! format `a & b ^ c` is `(a & b) ^ c`, and `!A >= 2` is `!(A >= 2)`. A species whose name is not
//! SId-shaped is written in double quotes and may hold spaces and other characters; the quotes
//! are part of the notation, and the name inside them is kept exactly.
//!
//! Several rows with the same target define one update function; the model orders their terms by
//! **descending level**, which is what the specification intends (§2.2.4 and its examples), while
//! the sheet keeps the order of the file.
//!
//! # The expression trees
//!
//! A rule is a [`biodivine_lib_io_core::Expression`]: the shared tree of the workspace, whose
//! printing, comparison, cloning and drop are iterative, so a chain of a hundred thousand
//! operators is safe. The lexer, the parser and the printer of this crate are hand-written: the
//! shared expression layer of `biodivine-lib-io-core` has no notion of a quoted identifier or of
//! the `:` threshold shorthand, and its printer writes identifiers as they stand, which would
//! emit a name with spaces unquoted. The operator table of the format is exposed as data by
//! [`dialect`], and the parser and the printer implement exactly it.
//!
//! # The XLSX workbook form (the `xlsx` feature)
//!
//! The specification is file-format independent (§2), and the format also travels as an XLSX
//! workbook: one worksheet per sheet, in workbook order, the four sheets of the format named
//! `Model`, `Species`, `Transitions` and `Interactions` (the CSV file names without their
//! prefix), and every other worksheet kept as ignored content.
//! `TabularQualModel::read_workbook_bytes` and `TabularQualModel::read_workbook_path` read
//! workbooks (with `calamine`); `TabularQualModel::write_workbook` and
//! `TabularQualModel::write_workbook_path` write them (with `rust_xlsxwriter`).
//!
//! A worksheet is not text, so the workbook form fixes the canonical text of a cell — a string
//! cell is its string, a whole number its integer digits, a boolean `True` or `False` (the
//! spelling of the controlled vocabulary), a date its ISO text or its serial number, an error
//! cell its error text — and converts the worksheet to the CSV text of its sheet with that
//! encoding, quoting as the CSV format requires (the `xlsx` module documents the encoding at the
//! implementation). The result goes through the same machinery as a
//! CSV file, so a workbook and its CSV version give equal models and the diagnostics are the
//! ones the CSV form produces. Two normalisations are inherent to the workbook form: a row ends
//! at its last non-empty cell (trailing empty cells are not stored by spreadsheet applications
//! and cannot be told apart from absent cells), and an empty row holds no record, as an empty
//! line does in the CSV form.
//!
//! # What this crate supports
//!
//! - the four sheets of the specification, their columns (including the repeated ones,
//!   `Relation1`, `Identifier2`, `Notes3`, …) and their controlled vocabulary
//!   ([`SpeciesType`], [`Sign`], the qualifier lists);
//! - unknown sheets, columns, fields and rows: kept as ignored content, written back unchanged,
//!   and reported (the template's README and Appendix are named by the specification and are not
//!   reported);
//! - rules by species id and by species name, quoted when the name is not SId-shaped; the
//!   threshold shorthand `A:2`; the keywords `TRUE` and `FALSE`; constant levels;
//! - the CSV directory or file-prefix form of the format, and the text form of a whole model
//!   that [`TabularQualModel::parse`] reads and [`core::fmt::Display`] writes;
//! - the XLSX workbook form, under the `xlsx` feature (above);
//! - interoperation with the reference implementation of TabularQual (`tabularqual` 0.1.7):
//!   the comparison suite lives in `biodivine-lib-io-logical`
//!   (`tests/tabular_qual_reference.rs`) and runs the reference through
//!   `test-inputs/reference_spreadsheet.py`; every difference the comparison observed, with
//!   its deciding source, is explained in `docs/tabular-qual-differences.md`.
//!
//! # What this crate does not support
//!
//! - the conversion to and from other model formats: that is the business of
//!   `biodivine-lib-io-logical`, whose `tabular-qual` feature brings this crate in.
//!
//! # Example
//!
//! ```
//! use biodivine_lib_io_tabular_qual::TabularQualModel;
//!
//! let model = TabularQualModel::parse(
//!     "=== Species.csv\nSpecies_ID,Name,MaxLevel\nCI,CI,3\nCro,Cro,3\n\n\
//!      === Transitions.csv\nTransitions_ID,Target,Level,Rule\n\
//!      tr_Cro_3,Cro,3,!CI\n\
//!      tr_Cro_2,Cro,2,!CI:2\n\
//!      tr_Cro_1,Cro,1,!CI:3\n",
//! )
//! .expect("valid")
//! .into_value();
//!
//! // The three rows of Cro are one update function, terms by descending level.
//! let cro = model
//!     .transitions_sheet()
//!     .expect("the Transitions sheet")
//!     .update_functions()
//!     .find(|f| f.target() == "Cro")
//!     .expect("Cro");
//! let levels: Vec<_> = cro.terms().iter().map(|t| t.level().value()).collect();
//! assert_eq!(levels, [3, 2, 1]);
//!
//! // `!CI:3` is the threshold shorthand: Cro is 1 when CI is below 3.
//! let printed = model.to_string();
//! assert!(printed.contains("!CI >= 3"));
//!
//! // Printing and parsing are inverse.
//! let again = TabularQualModel::parse(&printed).expect("still valid").into_value();
//! assert_eq!(again, model);
//! ```
//!
//! # Diagnostic codes
//!
//! The codes of the errors and warnings a parse can produce are listed in
//! [`TabularQualModel`]; the rule grammar adds the codes of its own problems, which are listed
//! there as well. Every code is stable, unique in this crate, and comes with the position of the
//! cell or line it holds. Reading a workbook adds the codes `invalid-workbook` (the bytes are not
//! an XLSX workbook) and `invalid-worksheet` (a worksheet cannot be read); writing one reports
//! its problems as the `WriteError` type, not as diagnostics.
//!
//! The parser, the printer and the internal sheets are private; only the items below are public.

mod dialect;
mod error;
mod level;
mod model;
mod options;
mod rule;
mod sheets;
mod vocabulary;

#[cfg(feature = "xlsx")]
mod xlsx;

mod bundle;
mod csvutil;

pub use crate::dialect::dialect;

/// Prints one rule of the format, with the smallest number of parentheses that makes the output
/// parse back to the same tree.
///
/// A name that is not SId-shaped is written in double quotes, and the threshold shorthand is
/// written as the comparison it is: `A:2` prints as `A >= 2`.
///
/// ```
/// use biodivine_lib_io_tabular_qual::print_rule;
///
/// let model = biodivine_lib_io_tabular_qual::TabularQualModel::parse(
///     "=== Species.csv\nSpecies_ID,Name\nX,\"my name\"\n\n\
///      === Transitions.csv\nTarget,Level,Rule\nX,1,X:2 & X\n",
/// )
/// .expect("valid")
/// .into_value();
/// let rule = model.transitions_sheet().expect("sheet").entries()[0].rule();
/// assert_eq!(print_rule(rule), "X >= 2 & X");
/// ```
pub fn print_rule(expression: &biodivine_lib_io_core::Expression) -> String {
    rule::print_expression(expression)
}
#[allow(deprecated)]
pub use crate::error::WorkbookError;
pub use crate::error::{ModelError, ReadError, WriteError};
pub use crate::level::Level;
pub use crate::model::{Sheet, TabularQualModel};
pub use crate::options::ReadOptions;
pub use crate::sheets::ignored_sheet::IgnoredSheet;
pub use crate::sheets::interactions_sheet::{Interaction, InteractionsSheet};
pub use crate::sheets::model_sheet::{ModelField, ModelSheet};
pub use crate::sheets::species_sheet::{Annotation, Species, SpeciesSheet};
pub use crate::sheets::transitions_sheet::{Term, Transition, TransitionsSheet, UpdateFunction};
pub use crate::vocabulary::{Sign, SpeciesType, UnknownVocabularyValue};

// Re-export the shared diagnostics types so that a user of this crate does not need to depend
// on the core crate directly to handle a failed parse.
pub use biodivine_lib_io_core::{Diagnostic, ParseError, Parsed, Position, Severity, Span};
