mod regulations;
mod terms;

use self::regulations::{can_be_met, validate_regulations};
use self::terms::validate_terms;
use crate::logical_model::declarations::Declarations;
use crate::logical_model::state_set::{Interrupted, StateSetManager};
use crate::{
    Essentiality, FunctionName, Level, LevelExpression, LogicalModel, Regulation, Sign,
    UpdateFunction, Variable, VariableName,
};
use biodivine_lib_io_core::Severity;
use cancel_this::Cancellable;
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
/// | `argument-level-too-high` | error | the level of an argument can be higher than the declaration of the function allows |
/// | `conflicting-terms` | warning | two terms with different levels hold in the same state |
/// | `unreachable-term` | warning | a term is never used |
/// | `incorrect-sign` | warning | an update function does not agree with the sign of a regulation |
/// | `incorrect-essentiality` | warning | an update function does not agree with the essentiality of a regulation |
/// | `not-decidable` | info | whether two terms with different levels hold in the same state depends on an uninterpreted function |
/// | `regulations-not-decidable` | info | it is not known if some uninterpreted functions agree with all regulations of a variable |
/// | `analysis-too-large` | warning | an update function is too large to find all of its problems |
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
        function: FunctionName,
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
        function: FunctionName,
        /// The number of arguments in the declaration.
        expected: usize,
        /// The number of arguments in the update function.
        found: usize,
    },
    /// The level of an argument can be higher than the declaration of the function allows.
    #[error(
        "the update function of `{variable}` uses the function `{function}` with a level up to {found} \
         as argument {}, but the declaration allows only {maximum}",
        .argument + 1
    )]
    ArgumentLevelTooHigh {
        /// The variable with the update function.
        variable: VariableName,
        /// The name of the uninterpreted function.
        function: FunctionName,
        /// The position of the argument.
        argument: usize,
        /// The highest level that the argument can have.
        found: Level,
        /// The highest level in the declaration.
        maximum: Level,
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
    /// The update function does not have the effect that the sign of a regulation describes.
    #[error(
        "the regulation of `{target}` by `{source_name}` is {}, but its effect in the update \
         function is {}",
        display_sign(.expected), display_sign(.found)
    )]
    IncorrectSign {
        /// The source of the regulation.
        source_name: VariableName,
        /// The target of the regulation.
        target: VariableName,
        /// The sign of the regulation.
        expected: Sign,
        /// The sign that agrees with the update function.
        found: Sign,
    },
    /// The update function depends on the source of an inessential regulation, or it does not depend on
    /// the source of an essential one.
    #[error(
        "the regulation of `{target}` by `{source_name}` is {}",
        if *.is_essential {
            "essential, but it has no effect in the update function"
        } else {
            "inessential, but it has an effect in the update function"
        }
    )]
    IncorrectEssentiality {
        /// The source of the regulation.
        source_name: VariableName,
        /// The target of the regulation.
        target: VariableName,
        /// Whether the regulation is [essential](crate::Essentiality::Essential). Otherwise, it is
        /// [inessential](crate::Essentiality::Inessential).
        is_essential: bool,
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
    /// The update function uses uninterpreted functions, and none were found that meet the requirements
    /// of all regulations of the variable. The regulations do not contradict the update function in an
    /// obvious way, so more complex functions could still meet them.
    #[error(
        "it is not known if the uninterpreted functions of `{variable}` can agree with all of its \
         regulations"
    )]
    RegulationsNotDecidable {
        /// The variable with the update function.
        variable: VariableName,
    },
    /// The analysis of an update function was stopped by its limit, so some problems of this variable
    /// can be missing.
    #[error("the update function of `{variable}` is too large to find all of its problems")]
    AnalysisTooLarge {
        /// The variable with the update function.
        variable: VariableName,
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
            ValidationIssue::ArgumentLevelTooHigh { .. } => "argument-level-too-high",
            ValidationIssue::ConflictingTerms { .. } => "conflicting-terms",
            ValidationIssue::UnreachableTerm { .. } => "unreachable-term",
            ValidationIssue::IncorrectSign { .. } => "incorrect-sign",
            ValidationIssue::IncorrectEssentiality { .. } => "incorrect-essentiality",
            ValidationIssue::NotDecidable { .. } => "not-decidable",
            ValidationIssue::RegulationsNotDecidable { .. } => "regulations-not-decidable",
            ValidationIssue::AnalysisTooLarge { .. } => "analysis-too-large",
        }
    }

    /// How serious this problem is. A model with an error has no clear meaning. A warning means that
    /// the model is probably not what the author intended. An info means that it is not known if
    /// there is a problem.
    pub fn severity(&self) -> Severity {
        match self {
            ValidationIssue::DuplicateVariable { .. }
            | ValidationIssue::UnknownVariableInFunction { .. }
            | ValidationIssue::UnknownVariableInRegulation { .. }
            | ValidationIssue::UnknownFunction { .. }
            | ValidationIssue::WrongArgumentCount { .. }
            | ValidationIssue::ArgumentLevelTooHigh { .. } => Severity::Error,
            ValidationIssue::ConflictingTerms { .. }
            | ValidationIssue::UnreachableTerm { .. }
            | ValidationIssue::IncorrectSign { .. }
            | ValidationIssue::IncorrectEssentiality { .. }
            | ValidationIssue::AnalysisTooLarge { .. } => Severity::Warning,
            ValidationIssue::NotDecidable { .. }
            | ValidationIssue::RegulationsNotDecidable { .. } => Severity::Info,
        }
    }

    /// The variable that has this problem. For a regulation, it is the target.
    pub fn variable(&self) -> &VariableName {
        match self {
            ValidationIssue::DuplicateVariable { variable }
            | ValidationIssue::UnknownVariableInFunction { variable, .. }
            | ValidationIssue::UnknownFunction { variable, .. }
            | ValidationIssue::WrongArgumentCount { variable, .. }
            | ValidationIssue::ArgumentLevelTooHigh { variable, .. }
            | ValidationIssue::ConflictingTerms { variable, .. }
            | ValidationIssue::UnreachableTerm { variable, .. }
            | ValidationIssue::NotDecidable { variable, .. }
            | ValidationIssue::RegulationsNotDecidable { variable }
            | ValidationIssue::AnalysisTooLarge { variable } => variable,
            ValidationIssue::UnknownVariableInRegulation { target, .. }
            | ValidationIssue::IncorrectSign { target, .. }
            | ValidationIssue::IncorrectEssentiality { target, .. } => target,
        }
    }
}

/// Describes a state at the end of a sentence.
fn display_state(state: &[(VariableName, Level)]) -> String {
    if state.is_empty() {
        return " in every state".to_owned();
    }
    let levels = state
        .iter()
        .map(|(name, level)| format!("`{name}` = {level}"));
    format!(" when {}", levels.collect::<Vec<_>>().join(", "))
}

fn display_sign(sign: &Sign) -> &'static str {
    match sign {
        Sign::Positive => "positive",
        Sign::Negative => "negative",
        Sign::Dual => "dual",
        Sign::Unrestricted => "unrestricted",
    }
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
    /// The problems of the update functions are first, in the order of the variables. This includes the
    /// regulations that do not agree with the function of their target. The other problems of the
    /// regulations follow.
    ///
    /// When an update function uses uninterpreted functions, a regulation is a problem only if it does
    /// not agree with the update function for any choice of them. Each regulation is compared
    /// alone, and the results of different calls are treated as independent, so some of these problems
    /// are not found. An issue with [`Severity::Info`] says when this is possible.
    ///
    /// # Example
    ///
    /// ```
    /// use biodivine_lib_io_logical::{
    ///     LogicalModel, UpdateFunction, Variable, condition, variable_name,
    /// };
    ///
    /// let mut variable = Variable::new(variable_name!("a"));
    /// let function = UpdateFunction::boolean(condition!("b"));
    /// variable.set_update_function(Some(function)).expect("valid");
    /// let mut model = LogicalModel::new();
    /// model.add_variable(variable).expect("a new name");
    ///
    /// let issues = model.validate().expect("not cancelled");
    /// assert_eq!(issues[0].code(), "unknown-variable");
    /// ```
    ///
    /// # Limits
    ///
    /// To compare the terms and regulations of an update function in all states is a hard problem in
    /// general. The analysis of a function therefore stops after
    /// [`LogicalModel::DEFAULT_ANALYSIS_LIMIT`] steps, and an issue says so. Each function has its own
    /// limit, so all other functions are still checked. Use [`LogicalModel::validate_with_limit`] for
    /// another limit.
    ///
    /// # Errors
    ///
    /// The result is an error only when a trigger of the [`cancel_this`] crate stops the check.
    pub fn validate(&self) -> Cancellable<Vec<ValidationIssue>> {
        self.validate_with_limit(Self::DEFAULT_ANALYSIS_LIMIT)
    }

    /// The same as [`LogicalModel::validate`], but the analysis of each update function can take at
    /// most `max_steps`. See [`LogicalModel::DEFAULT_ANALYSIS_LIMIT`] for the meaning of a step.
    ///
    /// # Errors
    ///
    /// The result is an error only when a trigger of the [`cancel_this`] crate stops the check.
    pub fn validate_with_limit(&self, max_steps: usize) -> Cancellable<Vec<ValidationIssue>> {
        let declarations = Declarations::new(self);
        let mut regulations: HashMap<&VariableName, Vec<&Regulation>> = HashMap::new();
        for regulation in self.regulations().iter().filter(|it| has_requirement(it)) {
            let same_target = regulations.entry(regulation.target()).or_default();
            same_target.push(regulation);
        }
        let mut issues = Vec::new();
        let mut seen = HashSet::new();
        for variable in self.variables() {
            if !seen.insert(variable.name()) {
                let variable = variable.name().clone();
                issues.push(ValidationIssue::DuplicateVariable { variable });
            }
            let mut unknown = Vec::new();
            visit_expressions(variable, &mut |expression| {
                if let LevelExpression::Variable(name) = expression
                    && declarations.level_of_variable(name).is_none()
                {
                    unknown.push(name);
                }
            });
            let mut reported = HashSet::new();
            unknown.retain(|name| reported.insert(*name));
            issues.extend(unknown.into_iter().map(|unknown| {
                ValidationIssue::UnknownVariableInFunction {
                    variable: variable.name().clone(),
                    unknown: unknown.clone(),
                }
            }));
            let count = issues.len();
            validate_calls(variable, &declarations, &mut issues);
            let calls_are_valid = issues.len() == count;
            // When a variable is unknown, the result of the analysis would only be confusing.
            if reported.is_empty()
                && let Some(function) = variable.update_function()
            {
                let regulations = regulations.get(variable.name());
                let regulations = regulations.map_or([].as_slice(), Vec::as_slice);
                let result = validate_function(
                    variable.name(),
                    function,
                    regulations,
                    calls_are_valid,
                    StateSetManager::new(&declarations, max_steps),
                    &declarations,
                    &mut issues,
                );
                match result {
                    Err(Interrupted::Cancelled(cancelled)) => return Err(cancelled),
                    Err(Interrupted::TooLarge) => {
                        let variable = variable.name().clone();
                        issues.push(ValidationIssue::AnalysisTooLarge { variable });
                    }
                    Ok(()) => {}
                }
            }
        }
        for regulation in self.regulations() {
            let is_unknown = |name| declarations.level_of_variable(name).is_none();
            if is_unknown(regulation.source()) || is_unknown(regulation.target()) {
                issues.push(ValidationIssue::UnknownVariableInRegulation {
                    source_name: regulation.source().clone(),
                    target: regulation.target().clone(),
                });
            }
        }
        Ok(issues)
    }
}

/// Finds the problems of an update function whose variables are all in the model, and of the
/// regulations of its variable. `regulations` are the ones that have a requirement.
fn validate_function(
    variable: &VariableName,
    function: &UpdateFunction,
    regulations: &[&Regulation],
    calls_are_valid: bool,
    mut manager: StateSetManager<'_>,
    declarations: &Declarations<'_>,
    issues: &mut Vec<ValidationIssue>,
) -> Result<(), Interrupted> {
    let used_states = validate_terms(variable, function, &mut manager, issues)?;
    if regulations.is_empty() {
        return Ok(());
    }
    let count = issues.len();
    validate_regulations(regulations, function, &used_states, &mut manager, issues)?;
    if !manager.has_unknown() || !calls_are_valid || issues.len() > count {
        return Ok(());
    }
    // No problem was found, but some are difficult to find when a function is not known.
    let steps = manager.remaining_steps();
    let mut manager = StateSetManager::new(declarations, steps);
    match can_be_met(regulations, function, &mut manager) {
        Err(Interrupted::Cancelled(cancelled)) => return Err(cancelled.into()),
        Ok(true) => {}
        Ok(false) | Err(Interrupted::TooLarge) => {
            let variable = variable.clone();
            issues.push(ValidationIssue::RegulationsNotDecidable { variable });
        }
    }
    Ok(())
}

/// Whether the regulation says something about the update function of its target.
fn has_requirement(regulation: &Regulation) -> bool {
    regulation.sign() != Sign::Unrestricted
        || regulation.essentiality() != Essentiality::Unrestricted
}

/// Calls `visit` for all level expressions in the update function, including the arguments of
/// uninterpreted functions.
fn visit_expressions<'a>(variable: &'a Variable, visit: &mut dyn FnMut(&'a LevelExpression)) {
    let terms = variable.update_function().map(UpdateFunction::terms);
    for term in terms.into_iter().flatten() {
        term.condition().visit(visit);
    }
}

/// Finds calls of uninterpreted functions that do not agree with the declarations. Each problem is
/// reported once for each variable.
fn validate_calls(
    variable: &Variable,
    declarations: &Declarations<'_>,
    issues: &mut Vec<ValidationIssue>,
) {
    let mut reported = HashSet::new();
    let mut report = |issue: ValidationIssue| {
        if reported.insert(issue.clone()) {
            issues.push(issue);
        }
    };
    visit_expressions(variable, &mut |expression| {
        let LevelExpression::Call {
            function,
            arguments,
        } = expression
        else {
            return;
        };
        let (variable, function) = (variable.name().clone(), function.clone());
        let Some(symbol) = declarations.function(&function) else {
            report(ValidationIssue::UnknownFunction { variable, function });
            return;
        };
        if arguments.len() != symbol.arity() {
            report(ValidationIssue::WrongArgumentCount {
                variable,
                function,
                expected: symbol.arity(),
                found: arguments.len(),
            });
            return;
        }
        let maximums = symbol.argument_levels().iter();
        for (argument, (expression, maximum)) in arguments.iter().zip(maximums).enumerate() {
            if let Some(found) = declarations.highest_level(expression)
                && found > *maximum
            {
                report(ValidationIssue::ArgumentLevelTooHigh {
                    variable: variable.clone(),
                    function: function.clone(),
                    argument,
                    found,
                    maximum: *maximum,
                });
            }
        }
    });
}
