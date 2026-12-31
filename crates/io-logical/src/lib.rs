//! A common model of Boolean and multi-valued networks, with conversions to and from file formats.
//!
//! Many tools for biological networks use their own file format, but the content is similar: there
//! are variables with a few levels, and each has an update function that gives its next level. A
//! [`LogicalModel`] describes such a network without the details of a particular format. This crate
//! converts it to the models of the formats and back, so every pair of formats can be converted.
//!
//! # Example: converting a file
//!
//! This example converts a `.bnet` file to the BooleanNet format.
//!
//! ```
//! use biodivine_lib_io_bnet::BnetModel;
//! use biodivine_lib_io_logical::{ConversionOptions, bnet, booleannet};
//!
//! let file = "targets, factors\n# A toggle.\na, !b\nb, !a\n";
//! let file: BnetModel = file.parse().expect("valid");
//!
//! let model = bnet::to_logical(&file).expect("the model is not probabilistic");
//! // The report says what is different. Here, it is only the comment.
//! assert_eq!(model.report()[0].code(), "comments-dropped");
//!
//! let options = ConversionOptions::default();
//! let result = booleannet::from_logical(model.value(), &options).expect("the model is Boolean");
//! assert_eq!(result.value().to_string(), "a* = not b\nb* = not a\n");
//! ```
//!
//! # Example: creating a model
//!
//! This example creates a model of two genes that inhibit each other. The gene `a` has the levels
//! 0, 1 and 2, and it needs its highest level to inhibit `b`.
//!
//! ```
//! use biodivine_lib_io_logical::{
//!     LogicalModel, Term, UpdateFunction, Variable, condition, variable_name,
//! };
//!
//! let mut model = LogicalModel::new();
//!
//! let mut variable = Variable::new(variable_name!("a"));
//! variable.set_max_level(2).expect("valid");
//! let function = UpdateFunction::new(vec![Term::new(2, condition!(!"b"))], 0);
//! variable.set_update_function(Some(function)).expect("valid");
//! model.add_variable(variable).expect("a new name");
//!
//! let mut variable = Variable::new(variable_name!("b"));
//! let function = UpdateFunction::boolean(condition!("a" < 2));
//! variable.set_update_function(Some(function)).expect("valid");
//! model.add_variable(variable).expect("a new name");
//!
//! // The model has no problems, and it can be turned into a Boolean one.
//! assert_eq!(model.validate(), Ok(vec![]));
//! let encoded = model.boolean_encoding();
//! let names: Vec<&str> = encoded.variables().iter().map(|it| it.name().as_str()).collect();
//! assert_eq!(names, ["a_b1", "a_b2", "b"]);
//! ```
//!
//! # What to read next
//!
//! Conversions:
//!
//! - The modules [`aeon`], [`bma`], [`bnet`], [`booleannet`], [`ginsim`], [`maboss`], [`sbml`] and
//!   [`tabular_qual`] convert models of one format. Each has the functions `to_logical` and
//!   `from_logical`, and describes how the format is translated.
//! - [`ConversionOptions`] say which changes of the model are allowed ([`Renaming`], [`Dynamics`]).
//! - [`Conversion`] is a converted model with a report, which is a list of [`ReportEntry`]s.
//!   [`ConversionError`] contains the reasons why a model cannot be converted.
//! - [`ModelFormat`] recognizes the format of a file.
//!
//! The parts of a model:
//!
//! - [`LogicalModel`] is the whole network. It has methods to add, find, change, rename and remove
//!   its parts.
//! - [`Variable`] has a [`VariableName`], a range of [`Level`]s, and an [`UpdateFunction`].
//! - [`UpdateFunction`] is a list of [`Term`]s. Each has a [`Condition`] on the levels of
//!   variables. A condition compares a [`LevelExpression`], usually a variable, with a fixed level.
//! - [`Regulation`] says that one variable influences another one, with a [`Sign`] and an
//!   [`Essentiality`].
//! - [`FunctionSymbol`] declares an uninterpreted function: a function that conditions can use, but
//!   whose values the model does not know. It is identified by a [`FunctionName`].
//! - [`Annotations`] are links to databases ([`Annotation`]), notes, and any other values
//!   ([`Property`]). The model, variables, regulations and function symbols have them.
//! - [`ModelHistory`] says who created the model, and when. The authors are [`Person`]s.
//!
//! The macros [`condition!`], [`variable_name!`] and [`function_name!`] make models that are written in
//! code shorter.
//!
//! Operations on models:
//!
//! - [`LogicalModel::validate`] finds problems, such as an update function that uses a missing
//!   variable, or a regulation with an incorrect sign. Each one is a [`ValidationIssue`], which has
//!   the list of their codes.
//! - [`LogicalModel::boolean_encoding`] replaces multi-valued variables by Boolean ones.
//! - [`LogicalModel::make_terms_disjoint`] changes update functions so that at most one term holds
//!   in each state.
//! - [`LogicalModel::DEFAULT_ANALYSIS_LIMIT`] explains how the time of these two operations is limited.
//!   Both have a variant with another limit.
//! - [`LogicalModel::turn_unknown_functions_into_symbols`] gives variables without an update function
//!   a new uninterpreted function of their regulators.
//! - [`LogicalModel::turn_unknown_constants_into_inputs`] and
//!   [`LogicalModel::turn_inputs_into_unknown_constants`] change if the level of a variable that
//!   nothing regulates is a part of the state, or a part of what is not known about the model.
//!
//! # The meaning of a model
//!
//! A *state* gives a level to each variable. The update function of a variable then selects the
//! level that the variable tends to: the level of the first term whose condition holds, or the
//! default level when there is none. The model does not say in which order the variables are
//! updated, or if a variable reaches the selected level in a single step, because each tool has its
//! own rules for this.
//!
//! A variable without an update function is *partially specified*: it has some function of its
//! regulators, but it is not known which one. This has the same meaning for all variables, so these
//! terms follow from it:
//!
//! - A *constant* has an update function that always selects the same level.
//! - An *unknown constant* has no update function and no regulators. It tends to some level, but it is
//!   not known to which one.
//! - An *input* has an update function that always selects its current level. The level is given by the
//!   initial state, and never changes.
//!
//! Conditions can also use *uninterpreted functions* ([`LevelExpression::Call`]), of which only the
//! name and the arguments are known. The model has a list of them, and a variable that uses one is
//! also partially specified. Use [`Variable::is_fully_specified`] and
//! [`LogicalModel::is_fully_specified`] to find out if something is not known, and
//! [`Variable::is_input`] to recognize inputs.

pub mod aeon;
mod annotations;
pub mod bma;
pub mod bnet;
pub mod booleannet;
mod condition;
mod conversion;
mod error;
mod function_symbol;
pub mod ginsim;
mod level;
mod level_expression;
mod logical_model;
pub mod maboss;
mod macros;
mod model_format;
mod model_history;
mod name;
mod regulation;
pub mod sbml;
pub mod tabular_qual;
#[cfg(test)]
mod tests;
mod update_function;
mod variable;

pub use crate::annotations::{Annotation, Annotations, Property};
pub use crate::condition::{ComparisonOperator, Condition};
pub use crate::conversion::{
    Conversion, ConversionError, ConversionOptions, Dynamics, Renaming, ReportEntry,
};
pub use crate::error::{LevelKind, ModelError};
pub use crate::function_symbol::FunctionSymbol;
pub use crate::level::Level;
pub use crate::level_expression::LevelExpression;
pub use crate::logical_model::{LogicalModel, ValidationIssue};
pub use crate::model_format::ModelFormat;
pub use crate::model_history::{ModelHistory, Person};
pub use crate::name::{FunctionName, VariableName};
pub use crate::regulation::{Essentiality, Regulation, Sign};
pub use crate::update_function::{Term, UpdateFunction};
pub use crate::variable::Variable;
pub use biodivine_lib_io_core::Severity;
