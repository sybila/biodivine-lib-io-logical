//! Conversions between [`LogicalModel`] and SBML with the package for qualitative models
//! (SBML-qual), which is supported by the crate `biodivine-lib-sbml`.
//!
//! # Example
//!
//! This example writes a model to an SBML document, and then reads it again.
//!
//! ```
//! use biodivine_lib_io_bnet::BnetModel;
//! use biodivine_lib_io_logical::{ConversionOptions, bnet, sbml};
//! use biodivine_lib_sbml::Sbml;
//!
//! let file: BnetModel = "targets, factors\na, a\nb, a & !b\n".parse().expect("valid");
//! let model = bnet::to_logical(&file).expect("not probabilistic").into_value();
//!
//! let options = ConversionOptions::default();
//! let written = sbml::from_logical(&model, &options).expect("the names are valid");
//! let text = written.value().to_xml_string().expect("the document can be written");
//! assert!(text.contains(r#"<qual:output qual:qualitativeSpecies="b""#));
//!
//! let document = Sbml::read_str(&text).expect("valid");
//! let result = sbml::to_logical(&document).expect("the document has no errors");
//! assert_eq!(result.value().variables(), model.variables());
//! ```
//!
//! # From SBML
//!
//! - A qualitative species is a variable. Its `id` is the name of the variable, and its `name` is
//!   the display name. When it is not the output of a transition, it never changes, so it is an
//!   input: its update function keeps its level.
//! - A transition gives the update function of its output, and each of its inputs is a regulation.
//!   When it has several outputs, all of them have the same function and regulations. A species
//!   can be the output of only one transition. A transition without a list of terms gives only
//!   regulations.
//! - The terms keep their order, and the first one that holds is used. The format does not allow
//!   that terms with different results hold at the same time, so this is reported.
//! - A formula can have the operators `and`, `or`, `not`, `xor`, `implies`, `eq`, `neq`, `lt`,
//!   `leq`, `gt` and `geq`, and the constants `true` and `false`. A comparison has a species and a
//!   number. In place of the number, it can have the `id` of an input or an output, which stands
//!   for the `thresholdLevel` or `outputLevel`. The operators `eq` and `neq` can also have two
//!   formulas.
//! - The common model has one regulation for all inputs of a transition with the same species. It has
//!   no thresholds, because they follow from the update function. If they do not, this is reported.
//! - The attribute `essential` of an input, which AEON adds to the format, gives the
//!   [`Essentiality`](crate::Essentiality). The value `false` is read as
//!   [`Essentiality::Unrestricted`](crate::Essentiality::Unrestricted), because AEON uses it for
//!   regulations that do not have to be essential.
//! - The links and notes of the model, the species and the inputs are annotations of the model, its
//!   variables and its regulations. The ones of a transition, its outputs and its terms are added to
//!   the variables that the transition changes.
//! - The people and dates in the annotation of the model are its [`ModelHistory`]. The dates of other
//!   elements are properties with the path `created` or `modified`.
//! - The `id` of the model is a [`Property`] with the path `id`. A note `Version: 1` of the model is a
//!   property with the path `version`.
//!
//! # To SBML
//!
//! - The document has Level 3 Version 1, and one compartment for all species.
//! - An input is a `constant` species without a transition. Every other variable has a transition.
//!   A regulation of an input by itself is not included, because an input always keeps its level.
//! - A variable without regulators and without an update function is written as an input, because the
//!   format cannot express that its function is not known. See
//!   [`LogicalModel::turn_unknown_constants_into_inputs`].
//! - The conditions of terms are changed if several of them can hold at the same time. See
//!   [`LogicalModel::make_terms_disjoint`].
//! - Each regulation is an input of a transition, so their order can change. Every variable that an
//!   update function uses has to be an input. The missing ones are added.
//! - A renamed variable keeps its original name as the display name if it has none.
//! - The links of variables have the qualifiers of biology (`bqbiol`). The links of the model have
//!   the qualifiers of models (`bqmodel`) where they exist, even if the original link had the
//!   qualifier of biology with the same name. Each note is a paragraph.
//! - The properties described above are written back. The format has no place for others.
//!
//! # Codes
//!
//! | code | kind | meaning |
//! | --- | --- | --- |
//! | `analysis-too-large` | report | it is too difficult to decide if several terms hold at the same time |
//! | `annotations-dropped` | report | the format has no place for a property, or a transition has a date, but its variable already has one |
//! | `annotations-moved` | report | annotations of transitions, outputs and terms are added to variables |
//! | `attributes-dropped` | report | the common model has nothing for an attribute |
//! | `characters-removed` | report | a text has characters that XML does not allow |
//! | `comments-dropped` | report | the common model has no comments |
//! | `conflicting-terms` | report | terms with different results hold at the same time |
//! | `default-level-assumed` | report | a transition has no default term |
//! | `elements-dropped` | report | the common model has nothing for an element, such as a compartment or a layout |
//! | `essentiality-dropped` | report | the format does not say if a regulation is essential |
//! | `formatting-dropped` | report | notes have more than plain paragraphs |
//! | `functions-dropped` | report | the format cannot declare an uninterpreted function that is not used |
//! | `history-dropped` | report | only the model can have creators and contributors |
//! | `maximum-level-assumed` | report | a species has no maximum level |
//! | `operators-replaced` | report | a formula has operators that the common model does not have |
//! | `qualifier-changed` | report | the format does not have the qualifier of a link |
//! | `regulations-added` | report | an update function uses variables without a regulation |
//! | `regulations-merged` | report | a transition has several inputs with the same species |
//! | `renamed` | report | the format does not allow a name |
//! | `terms-changed` | report | conditions are changed so that only one term holds in each state |
//! | `thresholds-dropped` | report | the threshold of an input is not a level that the update function uses |
//! | `transition-dropped` | report | a transition has no output |
//! | `transition-without-terms` | report | a variable is regulated, but has no update function. The format requires one, so some tools cannot read this |
//! | `unknown-constant-as-input` | report | an unknown constant is written as an input, because the format has no unknown functions |
//! | `cancelled` | error | the conversion was stopped by the [`cancel_this`] crate |
//! | `effect-not-supported` | error | a transition consumes or produces its species, as in a Petri net |
//! | `formula-not-supported` | error | the common model cannot express a formula |
//! | `function-not-expressible` | error | the format cannot express an update function |
//! | `function-too-large` | error | an update function is too large for the changes described above |
//! | `invalid-document` | error | a part of the document is missing, repeated or not valid |
//! | `invalid-name` | error | the format does not allow a name, and [`Renaming::Allow`] is not set |
//! | `repeated-target` | error | several transitions change a species |
//!
//! The errors of [`ValidationIssue`](crate::ValidationIssue) are also possible.
//!
//! [`ModelHistory`]: crate::ModelHistory
//! [`Property`]: crate::Property
//! [`Renaming::Allow`]: crate::Renaming::Allow

mod annotation;
mod formula;
mod read;
mod write;

use crate::conversion::levels::remove_input_functions;
use crate::conversion::log::Log;
use crate::conversion::names::{keep_as_display_names, rename_variables};
use crate::{Conversion, ConversionError, ConversionOptions, LogicalModel};
use biodivine_lib_sbml::core::SId;
use biodivine_lib_sbml::xml::XmlElement;
use biodivine_lib_sbml::{Sbml, URL_MATHML};

/// Converts an SBML document to the common model. See the [module](self) for the details.
///
/// The search for terms that hold at the same time can take several seconds for large functions. It
/// can be stopped by a trigger of the [`cancel_this`] crate.
///
/// # Errors
///
/// Returns a [`ConversionError`] when the document has errors, or when it uses something that the
/// common model cannot express.
pub fn to_logical(document: &Sbml) -> Result<Conversion<LogicalModel>, ConversionError> {
    read::Reader::new().read(document.root())
}

/// Converts the common model to an SBML document. See the [module](self) for the details.
///
/// The search for terms that hold at the same time can take several seconds for large functions. It
/// can be stopped by a trigger of the [`cancel_this`] crate.
///
/// # Errors
///
/// Returns a [`ConversionError`] when the format cannot express the model, and the options do not
/// allow the necessary changes.
pub fn from_logical(
    model: &LogicalModel,
    options: &ConversionOptions,
) -> Result<Conversion<Sbml>, ConversionError> {
    let mut log = Log::default();
    log.check_structure(model)?;
    let mut model = model.clone();
    let is_valid = |name: &str| SId::try_from(name).is_ok();
    keep_as_display_names(&mut model, is_valid);
    rename_variables(&mut model, options.renaming(), is_valid, &mut log);
    remove_input_functions(&mut model, &mut log);
    log.check()?;
    write::make_terms_disjoint(&mut model, &mut log)?;
    write::Writer::new(log).write(&model)
}

/// The path of the property with the identifier of the model.
const ID: &str = "id";
/// The path of the property with the version of the model.
const VERSION: &str = "version";
/// The start of the note with the version of the model.
const VERSION_NOTE: &str = "Version: ";
/// The paths of the properties with the dates of an element.
const CREATED: &str = "created";
const MODIFIED: &str = "modified";

/// The local name of an element of SBML or MathML, and the full name of every other element.
fn element_name(element: &XmlElement) -> String {
    let url = element.namespace_url();
    if url.is_empty() || url == URL_MATHML || url.starts_with("http://www.sbml.org/sbml/level") {
        element.tag_name()
    } else {
        element.full_name()
    }
}
