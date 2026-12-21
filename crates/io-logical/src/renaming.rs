//! Injective rewriting of names a target cannot express.

use std::collections::HashMap;

use crate::conversion::{ConversionReport, ReportEntry};
use crate::error::RenamingError;
use crate::logical_model::LogicalModel;
use crate::name::VariableName;
use crate::update::UpdateFunction;

/// The largest number of candidates tried for one replacement name before giving up. Suffixes
/// `_2`, `_3`, … make the search finite for every reasonable validity rule; the limit only
/// guards against rules that no suffix can satisfy.
const MAX_ATTEMPTS: usize = 10_000;

/// One old-to-new pair of the name rewriting, in the order of the variables.
///
/// ```
/// use biodivine_lib_io_logical::{LogicalModel, Variable, VariableName};
///
/// let mut model = LogicalModel::new();
/// model
///     .add_variable(Variable::new(VariableName::new("a b").unwrap()))
///     .unwrap();
/// let rewriting = model
///     .rename_invalid_names(
///         |name| name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'),
///         |name| name.replace(' ', "_"),
///     )
///     .unwrap();
/// let change = &rewriting.mapping()[0];
/// assert_eq!(change.source().as_str(), "a b");
/// assert_eq!(change.target().as_str(), "a_b");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct NameChange {
    source: VariableName,
    target: VariableName,
}

impl NameChange {
    /// The name before the rewriting: the source of the change.
    pub fn source(&self) -> &VariableName {
        &self.source
    }

    /// The name after the rewriting.
    pub fn target(&self) -> &VariableName {
        &self.target
    }
}

/// The result of rewriting the invalid names of a model: the rewritten model, the whole
/// old-to-new mapping as data, and a report that records the same mapping as entries.
///
/// The rewriting is **injective**: no two variables receive the same name, and no rewritten
/// name collides with a name that was kept. The mapping is returned even when nothing had to be
/// rewritten (then it is empty).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct NameRewriting {
    model: LogicalModel,
    mapping: Vec<NameChange>,
    report: ConversionReport,
}

impl NameRewriting {
    /// The model with every invalid name rewritten.
    pub fn model(&self) -> &LogicalModel {
        &self.model
    }

    /// The old-to-new mapping, in the order of the variables; only the names that changed
    /// appear, in the order of the variables they belonged to.
    pub fn mapping(&self) -> &[NameChange] {
        &self.mapping
    }

    /// A report with one `renamed` entry per changed name.
    pub fn report(&self) -> &ConversionReport {
        &self.report
    }
}

/// Turns text into a [`VariableName`], reporting an empty result as a renaming failure. The
/// rewriting only ever proposes non-empty candidates, so this never fails in practice; it is
/// written this way so that no code path can panic.
fn to_name(text: String) -> Result<VariableName, RenamingError> {
    VariableName::new(text.clone()).map_err(|_| RenamingError::ProposedNameInvalid {
        name: text,
        proposed: String::new(),
    })
}

impl LogicalModel {
    /// Rewrites every identifier for which `is_valid` returns `false`, so that the result is a
    /// model whose every identifier is valid and no two identifiers are equal.
    ///
    /// `propose` maps an invalid name to the first replacement candidate to try — a format's
    /// own cleaning rule, for example stripping the characters it cannot write. When the
    /// candidate is taken (by a kept name or by an earlier replacement), the candidates
    /// `<candidate>_2`, `<candidate>_3`, … are tried until one is valid and unused; if none is
    /// found within 10,000 tries, the result is [`RenamingError::NoValidName`]. If `propose`
    /// itself returns a name that `is_valid` rejects, the result is
    /// [`RenamingError::ProposedNameInvalid`].
    ///
    /// The rewrite also updates every reference the model holds by name: the comparisons inside
    /// update functions and the endpoints of regulations. The old-to-new mapping is returned as
    /// data and recorded in the report.
    ///
    /// ```
    /// use biodivine_lib_io_logical::{
    ///     ComparisonOperator, Condition, Level, LogicalModel, Term, UpdateFunction, Variable,
    ///     VariableName,
    /// };
    ///
    /// // Names with a space are invalid; underscores are fine.
    /// let is_valid = |name: &str| name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    /// let propose = |name: &str| name.replace(' ', "_");
    ///
    /// let a = VariableName::new("a b").unwrap();
    /// let c = VariableName::new("c").unwrap();
    /// let mut model = LogicalModel::new();
    /// model.add_variable(Variable::new(a.clone())).unwrap();
    /// let mut c_variable = Variable::new(c.clone());
    /// c_variable.set_max_level(Level::new(1)).unwrap();
    /// model.add_variable(c_variable).unwrap();
    /// model
    ///     .set_update_function(
    ///         &c,
    ///         UpdateFunction::Specified {
    ///             terms: vec![Term::new(
    ///                 Level::new(1),
    ///                 Condition::comparison(
    ///                     a,
    ///                     ComparisonOperator::GreaterOrEqual,
    ///                     Level::new(1),
    ///                 ),
    ///             )],
    ///             default_level: Level::new(0),
    ///         },
    ///     )
    ///     .unwrap();
    ///
    /// let rewriting = model.rename_invalid_names(is_valid, propose).unwrap();
    /// let renamed = rewriting.model();
    /// assert!(renamed
    ///     .find_variable(&VariableName::new("a_b").unwrap())
    ///     .is_some());
    /// // The reference inside the update function was rewritten too.
    /// let c = renamed.find_variable(&c).unwrap();
    /// let terms = c.update_function().terms().unwrap();
    /// assert!(matches!(
    ///     &terms[0].condition(),
    ///     Condition::Comparison { variable, .. } if variable.as_str() == "a_b"
    /// ));
    /// assert_eq!(rewriting.mapping().len(), 1);
    /// assert_eq!(rewriting.report().entries().len(), 1);
    /// ```
    pub fn rename_invalid_names(
        &self,
        is_valid: impl Fn(&str) -> bool,
        propose: impl Fn(&str) -> String,
    ) -> Result<NameRewriting, RenamingError> {
        // Pass 1: the names that stay. Generated names must not collide with any of them.
        let mut used: HashMap<String, ()> = HashMap::new();
        for variable in self.variables() {
            if is_valid(variable.identifier().as_str()) {
                used.insert(variable.identifier().as_str().to_owned(), ());
            }
        }

        // Pass 2: one replacement per invalid name, in the order of the variables. Candidates
        // are strings here; they become names once the whole mapping is known to be sound.
        let mut ordered: Vec<(String, String)> = Vec::new();
        for variable in self.variables() {
            let name = variable.identifier();
            if is_valid(name.as_str()) {
                continue;
            }
            let base = propose(name.as_str());
            if !is_valid(&base) {
                return Err(RenamingError::ProposedNameInvalid {
                    name: name.as_str().to_owned(),
                    proposed: base,
                });
            }
            let mut chosen = None;
            for attempt in 1..=MAX_ATTEMPTS {
                let candidate = if attempt == 1 {
                    base.clone()
                } else {
                    format!("{base}_{attempt}")
                };
                if !candidate.is_empty() && is_valid(&candidate) && !used.contains_key(&candidate) {
                    chosen = Some(candidate);
                    break;
                }
            }
            let Some(candidate) = chosen else {
                return Err(RenamingError::NoValidName {
                    name: name.as_str().to_owned(),
                    attempts: MAX_ATTEMPTS,
                });
            };
            used.insert(candidate.clone(), ());
            ordered.push((name.as_str().to_owned(), candidate));
        }

        // The mapping, as names.
        let mapping: Vec<NameChange> = ordered
            .iter()
            .map(|(from, to)| {
                Ok(NameChange {
                    source: to_name(from.clone())?,
                    target: to_name(to.clone())?,
                })
            })
            .collect::<Result<_, RenamingError>>()?;
        let replacements: HashMap<String, VariableName> = mapping
            .iter()
            .map(|change| (change.source.to_string(), change.target.clone()))
            .collect();

        // The rewrite itself: identifiers, condition references and regulation endpoints.
        let mut model = self.clone();
        let mut rename = |name: &VariableName| replacements.get(name.as_str()).cloned();
        for variable in model.variables_mut() {
            if let Some(new) = rename(variable.identifier()) {
                variable.set_identifier(new);
            }
            if let UpdateFunction::Specified { terms, .. } = &mut variable.update_function_mut() {
                for term in terms.iter_mut() {
                    let rewritten = term.condition().clone().rewrite_variable_names(&mut rename);
                    term.set_condition(rewritten);
                }
            }
        }
        for regulation in model.regulations_mut() {
            if let Some(new) = rename(regulation.source()) {
                regulation.set_source(new);
            }
            if let Some(new) = rename(regulation.target()) {
                regulation.set_target(new);
            }
        }

        // The report records the mapping.
        let entries = mapping
            .iter()
            .map(|change| {
                ReportEntry::new(
                    "renamed",
                    Some(change.source.clone()),
                    format!(
                        "the name `{}` cannot be expressed in the target and was renamed to `{}`",
                        change.source, change.target
                    ),
                )
            })
            .collect();

        Ok(NameRewriting {
            model,
            mapping,
            report: ConversionReport::new(entries),
        })
    }
}
