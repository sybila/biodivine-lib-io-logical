use crate::search::{Satisfiability, Search, State};
use crate::{Condition, Level, LogicalModel, Variable, VariableName};
use biodivine_lib_io_core::Severity;
use cancel_this::{Cancellable, is_cancelled};
use std::collections::{HashMap, HashSet};

/// A problem that [`LogicalModel::validate`] found.
///
/// The variants hold the data of the problem. [`ValidationIssue::code`] identifies its kind, and
/// [`ValidationIssue::severity`] says how serious it is:
///
/// | code | severity | problem |
/// | --- | --- | --- |
/// | `duplicate-variable` | error | two variables have the same name |
/// | `unknown-variable` | error | an update function or a regulation uses a variable that does not exist |
/// | `unknown-function` | error | an update function uses an uninterpreted function that is not declared |
/// | `wrong-argument-count` | error | an uninterpreted function has another number of arguments than its declaration |
/// | `threshold-too-high` | error | the source of a regulation does not have the level of the threshold |
/// | `conflicting-terms` | warning | two terms with different levels hold in the same state |
/// | `unreachable-term` | warning | a term is never used |
/// | `not-decidable` | warning | whether a term is conflicting or unreachable depends on an uninterpreted function |
/// | `analysis-too-large` | warning | whether a term is conflicting or unreachable is too difficult to decide |
///
/// Terms are identified by their position in [`UpdateFunction::terms`], starting at zero. The
/// messages count them from one.
///
/// [`UpdateFunction::terms`]: crate::UpdateFunction::terms
#[derive(Debug, Clone, PartialEq, Eq, Hash, thiserror::Error)]
#[non_exhaustive]
pub enum ValidationIssue {
    /// Two variables have the same name.
    #[error("there is more than one variable `{variable}`")]
    DuplicateVariable {
        /// The name that is not unique.
        variable: VariableName,
    },
    /// An update function uses a variable that does not exist.
    #[error("the update function of `{variable}` uses `{unknown}`, which is not in the model")]
    UnknownVariableInFunction {
        /// The variable with the update function.
        variable: VariableName,
        /// The name that is not in the model.
        unknown: VariableName,
    },
    /// An update function uses an uninterpreted function that is not declared.
    #[error(
        "the update function of `{variable}` uses the function `{function}`, which is not declared"
    )]
    UnknownFunction {
        /// The variable with the update function.
        variable: VariableName,
        /// The name of the uninterpreted function.
        function: String,
    },
    /// An uninterpreted function is used with another number of arguments than its declaration has.
    #[error(
        "the update function of `{variable}` uses the function `{function}` with the wrong number \
         of arguments ({found} instead of {expected})"
    )]
    WrongArgumentCount {
        /// The variable with the update function.
        variable: VariableName,
        /// The name of the uninterpreted function.
        function: String,
        /// The number of arguments in the declaration.
        expected: usize,
        /// The number of arguments in the update function.
        found: usize,
    },
    /// The source or the target of a regulation does not exist.
    #[error(
        "the regulation of `{target}` by `{source_name}` uses a variable that is not in the model"
    )]
    UnknownVariableInRegulation {
        /// The source of the regulation.
        source_name: VariableName,
        /// The target of the regulation.
        target: VariableName,
    },
    /// The threshold of a regulation is higher than the maximum level of its source.
    #[error(
        "the regulation of `{target}` by `{source_name}` has the threshold {threshold}, but the \
         maximum level of `{source_name}` is {maximum}"
    )]
    ThresholdTooHigh {
        /// The source of the regulation.
        source_name: VariableName,
        /// The target of the regulation.
        target: VariableName,
        /// The threshold of the regulation.
        threshold: Level,
        /// The maximum level of the source.
        maximum: Level,
    },
    /// Two terms with different levels hold in the same state. The first one is used.
    #[error(
        "terms {} and {} of `{variable}` have different levels, but both hold{}",
        .first + 1, .second + 1, display_state(.state)
    )]
    ConflictingTerms {
        /// The variable with the update function.
        variable: VariableName,
        /// The position of the first term.
        first: usize,
        /// The position of the second term.
        second: usize,
        /// The levels of variables for which both terms hold. The levels of the variables that are
        /// not listed have no effect.
        state: Vec<(VariableName, Level)>,
    },
    /// A term is never used, because its condition holds only when an earlier one does, or never.
    #[error("term {} of `{variable}` is never used", .term + 1)]
    UnreachableTerm {
        /// The variable with the update function.
        variable: VariableName,
        /// The position of the term.
        term: usize,
    },
    /// The term could not be compared with the others, because the result depends on an
    /// uninterpreted function.
    #[error(
        "whether term {} of `{variable}` is compatible with the others depends on an \
         uninterpreted function",
        .term + 1
    )]
    NotDecidable {
        /// The variable with the update function.
        variable: VariableName,
        /// The position of the term.
        term: usize,
    },
    /// The term could not be compared with the others, because the conditions are too large.
    #[error(
        "whether term {} of `{variable}` is compatible with the others is too difficult to decide",
        .term + 1
    )]
    AnalysisTooLarge {
        /// The variable with the update function.
        variable: VariableName,
        /// The position of the term.
        term: usize,
    },
}

impl ValidationIssue {
    /// A stable identifier of the kind of this problem. Programs can use it instead of the message.
    pub fn code(&self) -> &'static str {
        match self {
            ValidationIssue::DuplicateVariable { .. } => "duplicate-variable",
            ValidationIssue::UnknownVariableInFunction { .. }
            | ValidationIssue::UnknownVariableInRegulation { .. } => "unknown-variable",
            ValidationIssue::UnknownFunction { .. } => "unknown-function",
            ValidationIssue::WrongArgumentCount { .. } => "wrong-argument-count",
            ValidationIssue::ThresholdTooHigh { .. } => "threshold-too-high",
            ValidationIssue::ConflictingTerms { .. } => "conflicting-terms",
            ValidationIssue::UnreachableTerm { .. } => "unreachable-term",
            ValidationIssue::NotDecidable { .. } => "not-decidable",
            ValidationIssue::AnalysisTooLarge { .. } => "analysis-too-large",
        }
    }

    /// How serious this problem is. A model with an error has no clear meaning. A warning means that
    /// the model is probably not what the author intended.
    pub fn severity(&self) -> Severity {
        match self {
            ValidationIssue::DuplicateVariable { .. }
            | ValidationIssue::UnknownVariableInFunction { .. }
            | ValidationIssue::UnknownVariableInRegulation { .. }
            | ValidationIssue::UnknownFunction { .. }
            | ValidationIssue::WrongArgumentCount { .. }
            | ValidationIssue::ThresholdTooHigh { .. } => Severity::Error,
            ValidationIssue::ConflictingTerms { .. }
            | ValidationIssue::UnreachableTerm { .. }
            | ValidationIssue::NotDecidable { .. }
            | ValidationIssue::AnalysisTooLarge { .. } => Severity::Warning,
        }
    }

    /// The variable that has this problem. For a regulation, it is the target.
    pub fn variable(&self) -> &VariableName {
        match self {
            ValidationIssue::DuplicateVariable { variable }
            | ValidationIssue::UnknownVariableInFunction { variable, .. }
            | ValidationIssue::UnknownFunction { variable, .. }
            | ValidationIssue::WrongArgumentCount { variable, .. }
            | ValidationIssue::ConflictingTerms { variable, .. }
            | ValidationIssue::UnreachableTerm { variable, .. }
            | ValidationIssue::NotDecidable { variable, .. }
            | ValidationIssue::AnalysisTooLarge { variable, .. } => variable,
            ValidationIssue::UnknownVariableInRegulation { target, .. }
            | ValidationIssue::ThresholdTooHigh { target, .. } => target,
        }
    }
}

/// Describes a state at the end of a sentence.
fn display_state(state: &State) -> String {
    if state.is_empty() {
        return " in every state".to_owned();
    }
    let levels = state
        .iter()
        .map(|(name, level)| format!("`{name}` = {level}"));
    format!(" when {}", levels.collect::<Vec<_>>().join(", "))
}

impl LogicalModel {
    /// Checks the model, and returns all problems that were found. The list is empty when there are
    /// none.
    ///
    /// The methods of the model prevent many problems, but not all of them. For example, an update
    /// function can use a variable that is not in the model. See [`ValidationIssue`] for the full
    /// list. A model with problems can still be used, but the ones with
    /// [`Severity::Error`] should be fixed.
    ///
    /// The problems of the update functions are first, in the order of the variables. The problems
    /// of the regulations follow.
    ///
    /// # Example
    ///
    /// ```
    /// use biodivine_lib_io_logical::{
    ///     ComparisonOperator, Condition, Level, LogicalModel, UpdateFunction, Variable,
    ///     VariableName,
    /// };
    ///
    /// let [a, b] = ["a", "b"].map(|name| VariableName::new(name).expect("not empty"));
    /// let mut variable = Variable::new(a);
    /// let condition = Condition::comparison(b, ComparisonOperator::Equal, Level::ONE);
    /// variable.set_update_function(Some(UpdateFunction::boolean(condition))).expect("valid");
    /// let mut model = LogicalModel::new();
    /// model.add_variable(variable).expect("a new name");
    ///
    /// let issues = model.validate().expect("not cancelled");
    /// assert_eq!(issues[0].code(), "unknown-variable");
    /// ```
    ///
    /// # Errors
    ///
    /// The check of update functions with many terms can take long. The result is an error only when
    /// a trigger of the [`cancel_this`] crate stops it.
    pub fn validate(&self) -> Cancellable<Vec<ValidationIssue>> {
        let search = Search::new(self);
        let mut max_levels = HashMap::new();
        for variable in self.variables() {
            max_levels.insert(variable.name(), variable.max_level());
        }
        let functions = self.functions().iter();
        let arities: HashMap<&str, usize> = functions.map(|it| (it.name(), it.arity())).collect();
        let mut issues = Vec::new();
        let mut seen = HashSet::new();
        for variable in self.variables() {
            if !seen.insert(variable.name()) {
                let variable = variable.name().clone();
                issues.push(ValidationIssue::DuplicateVariable { variable });
            }
            let mut unknown = Vec::new();
            for term in variable
                .update_function()
                .into_iter()
                .flat_map(|it| it.terms())
            {
                collect_unknown(term.condition(), &max_levels, &mut unknown);
            }
            let mut reported = HashSet::new();
            unknown.retain(|name| reported.insert(*name));
            issues.extend(unknown.into_iter().map(|unknown| {
                ValidationIssue::UnknownVariableInFunction {
                    variable: variable.name().clone(),
                    unknown: unknown.clone(),
                }
            }));
            validate_calls(variable, &arities, &mut issues);
            // When a variable is unknown, the result of the analysis would only be confusing.
            if reported.is_empty() {
                validate_terms(&search, variable, &mut issues)?;
            }
        }
        for regulation in self.regulations() {
            let source_name = regulation.source().clone();
            let target = regulation.target().clone();
            let maximum = max_levels.get(&source_name).copied();
            if maximum.is_none() || !max_levels.contains_key(&target) {
                issues.push(ValidationIssue::UnknownVariableInRegulation {
                    source_name: source_name.clone(),
                    target: target.clone(),
                });
            }
            if let (Some(maximum), Some(threshold)) = (maximum, regulation.threshold())
                && threshold > maximum
            {
                issues.push(ValidationIssue::ThresholdTooHigh {
                    source_name,
                    target,
                    threshold,
                    maximum,
                });
            }
        }
        Ok(issues)
    }
}

/// Finds the names in the condition that are not in the model.
fn collect_unknown<'a>(
    condition: &'a Condition,
    known: &HashMap<&VariableName, Level>,
    unknown: &mut Vec<&'a VariableName>,
) {
    if let Condition::Comparison { variable, .. } = condition
        && !known.contains_key(variable)
    {
        unknown.push(variable);
    }
    for child in condition.children() {
        collect_unknown(child, known, unknown);
    }
}

/// Finds calls of uninterpreted functions that do not agree with the declarations. `arities` has the
/// number of arguments of each declared function.
fn validate_calls(
    variable: &Variable,
    arities: &HashMap<&str, usize>,
    issues: &mut Vec<ValidationIssue>,
) {
    let mut calls = Vec::new();
    for term in variable
        .update_function()
        .into_iter()
        .flat_map(|it| it.terms())
    {
        term.condition().find_calls(&mut calls);
    }
    let mut reported = HashSet::new();
    for (name, found) in calls {
        let (variable, function) = (variable.name().clone(), name.to_owned());
        match arities.get(name) {
            None if reported.insert((name, None)) => {
                issues.push(ValidationIssue::UnknownFunction { variable, function });
            }
            Some(&expected) if expected != found && reported.insert((name, Some(found))) => {
                issues.push(ValidationIssue::WrongArgumentCount {
                    variable,
                    function,
                    expected,
                    found,
                });
            }
            _ => {}
        }
    }
}

/// Finds terms that are in conflict with an earlier one, and terms that are never used.
fn validate_terms(
    search: &Search<'_>,
    variable: &Variable,
    issues: &mut Vec<ValidationIssue>,
) -> Cancellable<()> {
    let Some(function) = variable.update_function() else {
        return Ok(());
    };
    let name = || variable.name().clone();
    let terms = function.terms();
    for (index, term) in terms.iter().enumerate() {
        is_cancelled!()?;
        let mut not_decidable = false;
        let mut too_large = false;

        // The term is used when it holds and the earlier ones do not.
        let mut query = vec![(term.condition(), true)];
        query.extend(terms[..index].iter().map(|it| (it.condition(), false)));
        match search.satisfy(&query)? {
            Satisfiability::Satisfiable(_) => {}
            Satisfiability::Unsatisfiable => {
                issues.push(ValidationIssue::UnreachableTerm {
                    variable: name(),
                    term: index,
                });
            }
            Satisfiability::NotDecidable => not_decidable = true,
            Satisfiability::TooLarge => too_large = true,
        }

        for (first, earlier) in terms[..index].iter().enumerate() {
            if earlier.level() == term.level() {
                continue;
            }
            match search.satisfy(&[(earlier.condition(), true), (term.condition(), true)])? {
                Satisfiability::Satisfiable(state) => {
                    issues.push(ValidationIssue::ConflictingTerms {
                        variable: name(),
                        first,
                        second: index,
                        state,
                    });
                }
                Satisfiability::Unsatisfiable => {}
                Satisfiability::NotDecidable => not_decidable = true,
                Satisfiability::TooLarge => too_large = true,
            }
        }

        // The only term of a function that depends on an uninterpreted function is common, and
        // there is nothing to compare it with.
        if not_decidable && terms.len() > 1 {
            issues.push(ValidationIssue::NotDecidable {
                variable: name(),
                term: index,
            });
        }
        if too_large {
            issues.push(ValidationIssue::AnalysisTooLarge {
                variable: name(),
                term: index,
            });
        }
    }
    Ok(())
}
