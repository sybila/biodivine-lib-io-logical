//! Validation of a logical model: the problems a model can have that its constructors do not
//! refuse, reported together with the variable each problem is about.
//!
//! [`LogicalModel::validate`] reports, for every variable of the model:
//!
//! - levels that do not fit under the variable's maximum level (`level-out-of-range`);
//! - names in conditions and regulations that no variable defines (`unknown-variable`);
//! - terms that can hold in the same state while selecting different levels
//!   (`conflicting-terms`);
//! - terms that never select their level, because an earlier term always wins first, or because
//!   their condition never holds (`unreachable-term`);
//! - the analyses that the model cannot decide, because a condition contains a call of an
//!   uninterpreted function (`not-decidable`) or because the states an analysis ranges over are
//!   more than [`AnalysisOptions::state_space_limit`] allows (`state-space-too-large`).
//!
//! A condition with a call of an uninterpreted function is never guessed at: the analyses that
//! involve it are skipped and reported as [`not-decidable`](ValidationIssue::CODE_NOT_DECIDABLE),
//! never silently performed or silently dropped. A single-term update function neither conflicts
//! with anything nor is shadowed by an earlier term, so a call in it suppresses no analysis and
//! is not reported.
//!
//! # How the analyses work
//!
//! *Conflicting terms* and *unreachable terms* are decided by enumerating the states over which
//! the conditions of the two terms range — the valuations of exactly the variables those
//! conditions mention — which is exact and complete whenever that many states is within the
//! limit. The enumeration, the evaluation and the inspection of conditions all walk the trees
//! over explicit stacks, so a condition with a chain of a hundred thousand operators is as safe
//! as a shallow one.
//!
//! # Deterministic order
//!
//! The issues come in a fixed order: variables in model order; within a variable, the initial
//! level, then the term levels, then the default level, then the unknown names (per term, in
//! order of first mention), then the undecidable analyses (per term with a call), then the
//! conflicting term pairs (in pair order), then the unreachable terms (in term order); finally
//! the regulations in model order. Validating the same model twice gives the same report.
//!
//! ```
//! use biodivine_lib_io_logical::{
//!     ComparisonOperator, Condition, Level, LogicalModel, Term, UpdateFunction, Variable,
//!     ValidationIssue, VariableName,
//! };
//!
//! let a = VariableName::new("a").unwrap();
//! let b = VariableName::new("b").unwrap();
//! let mut model = LogicalModel::new();
//! model.add_variable(Variable::new(a.clone())).unwrap();
//! model.add_variable(Variable::new(b.clone())).unwrap();
//! // Two terms that can hold at once but select different levels.
//! model
//!     .set_update_function(
//!         &b,
//!         UpdateFunction::Specified {
//!             terms: vec![
//!                 Term::new(
//!                     Level::new(1),
//!                     Condition::comparison(a.clone(), ComparisonOperator::GreaterOrEqual, Level::new(1)),
//!                 ),
//!                 Term::new(
//!                     Level::new(0),
//!                     Condition::call("f", vec![Condition::comparison(a, ComparisonOperator::Equal, Level::new(0))]),
//!                 ),
//!             ],
//!             default_level: Level::new(0),
//!         },
//!     )
//!     .unwrap();
//!
//! let report = model.validate();
//! let codes: Vec<&str> = report.issues().iter().map(ValidationIssue::code).collect();
//! // The second term's condition has a call, so the analysis is reported, not guessed at.
//! assert_eq!(codes, vec![ValidationIssue::CODE_NOT_DECIDABLE]);
//! assert_eq!(report.issues()[0].variable(), Some(&b));
//! ```

use std::fmt;

use crate::analysis::{NotDecidableCause, QueryVerdict, inspect, satisfiability};
use crate::condition::Condition;
use crate::logical_model::LogicalModel;
use crate::name::VariableName;
use crate::regulation::Regulation;
use crate::update::UpdateFunction;
use crate::variable::Variable;

/// The number of states one satisfiability query may enumerate by default. The limit bounds the
/// *number of states*, not the work per state; raising it is the caller's choice once the model
/// is known to be small enough for the answer to arrive in reasonable time.
const DEFAULT_STATE_SPACE_LIMIT: u64 = 1 << 20;

/// The limits of the model analyses. Options structs grow through `with_*` methods; the default
/// is the built-in limit.
///
/// ```
/// use biodivine_lib_io_logical::AnalysisOptions;
///
/// let options = AnalysisOptions::new().with_state_space_limit(4096);
/// assert_eq!(options.state_space_limit(), 4096);
/// assert_eq!(AnalysisOptions::default().state_space_limit(), 1 << 20);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct AnalysisOptions {
    state_space_limit: u64,
}

impl Default for AnalysisOptions {
    fn default() -> Self {
        AnalysisOptions {
            state_space_limit: DEFAULT_STATE_SPACE_LIMIT,
        }
    }
}

impl AnalysisOptions {
    /// The default options.
    pub fn new() -> Self {
        AnalysisOptions::default()
    }

    /// How many states one satisfiability query may enumerate. An analysis whose variables range
    /// over more states than this is reported as not decided
    /// ([`state-space-too-large`](ValidationIssue::CODE_STATE_SPACE_TOO_LARGE)) instead of being
    /// guessed at.
    pub fn state_space_limit(&self) -> u64 {
        self.state_space_limit
    }

    /// Sets how many states one satisfiability query may enumerate.
    pub fn with_state_space_limit(mut self, state_space_limit: u64) -> Self {
        self.state_space_limit = state_space_limit;
        self
    }
}

/// One problem that validation found: a stable kebab-case code saying which kind of problem it
/// is, the variable it is about (when it is about one), and a message saying what is wrong.
///
/// The codes are listed in the documentation of this crate. Users receive issues; they do not
/// build them.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ValidationIssue {
    code: &'static str,
    variable: Option<VariableName>,
    message: String,
}

impl ValidationIssue {
    /// A level does not fit under the maximum level of its variable: an initial level, a term
    /// level, a default level or a regulation threshold.
    pub const CODE_LEVEL_OUT_OF_RANGE: &'static str = "level-out-of-range";
    /// A condition or a regulation refers to a name that no variable of the model defines.
    pub const CODE_UNKNOWN_VARIABLE: &'static str = "unknown-variable";
    /// Two terms of one update function can hold in the same state while selecting different
    /// levels. The first matching term wins, so the later level is never selected when the
    /// earlier term holds — but the overlap is nearly always a mistake.
    pub const CODE_CONFLICTING_TERMS: &'static str = "conflicting-terms";
    /// A term never selects its level: whenever its condition holds, an earlier term's condition
    /// holds too, or its condition never holds at all.
    pub const CODE_UNREACHABLE_TERM: &'static str = "unreachable-term";
    /// An analysis was skipped because a condition contains a call of an uninterpreted function,
    /// whose meaning the model does not know. The analysis is reported as not decided, never
    /// performed on an assumed meaning of the call.
    pub const CODE_NOT_DECIDABLE: &'static str = "not-decidable";
    /// An analysis was skipped because the states it ranges over are more than
    /// [`AnalysisOptions::state_space_limit`] allows. Raise the limit to decide it.
    pub const CODE_STATE_SPACE_TOO_LARGE: &'static str = "state-space-too-large";

    /// The stable kebab-case code of the issue.
    pub fn code(&self) -> &'static str {
        self.code
    }

    /// The variable the issue is about, if it is about one.
    pub fn variable(&self) -> Option<&VariableName> {
        self.variable.as_ref()
    }

    /// What is wrong, in one or two sentences.
    pub fn message(&self) -> &str {
        &self.message
    }

    fn new(code: &'static str, variable: Option<&Variable>, message: impl Into<String>) -> Self {
        ValidationIssue {
            code,
            variable: variable.map(|v| v.identifier().clone()),
            message: message.into(),
        }
    }
}

impl fmt::Display for ValidationIssue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.variable {
            Some(variable) => write!(f, "[{}] {variable:?}: {}", self.code, self.message),
            None => write!(f, "[{}] {}", self.code, self.message),
        }
    }
}

/// Every problem that validation found, in a fixed order: variables in model order, and within
/// a variable the order documented on [`LogicalModel::validate`]. An empty report means the model
/// has no problem validation can see.
///
/// ```
/// use biodivine_lib_io_logical::{LogicalModel, ValidationReport};
///
/// let report = LogicalModel::new().validate();
/// assert!(report.is_empty());
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct ValidationReport {
    issues: Vec<ValidationIssue>,
}

impl ValidationReport {
    /// The issues, in the order they were found.
    pub fn issues(&self) -> &[ValidationIssue] {
        &self.issues
    }

    /// Whether validation found nothing.
    pub fn is_empty(&self) -> bool {
        self.issues.is_empty()
    }
}

impl fmt::Display for ValidationReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for issue in &self.issues {
            writeln!(f, "{issue}")?;
        }
        Ok(())
    }
}

impl LogicalModel {
    /// Validates the model with the default [`AnalysisOptions`].
    ///
    /// The report holds every problem validation can see, in a fixed deterministic order; the
    /// codes are [`level-out-of-range`](ValidationIssue::CODE_LEVEL_OUT_OF_RANGE),
    /// [`unknown-variable`](ValidationIssue::CODE_UNKNOWN_VARIABLE),
    /// [`conflicting-terms`](ValidationIssue::CODE_CONFLICTING_TERMS),
    /// [`unreachable-term`](ValidationIssue::CODE_UNREACHABLE_TERM),
    /// [`not-decidable`](ValidationIssue::CODE_NOT_DECIDABLE) and
    /// [`state-space-too-large`](ValidationIssue::CODE_STATE_SPACE_TOO_LARGE).
    ///
    /// A model built through the public API cannot hold a level above a maximum level or a
    /// regulation with an unknown endpoint — the setters refuse those — but validation reports
    /// them anyway, so that the report is total for every model value.
    ///
    /// ```
    /// use biodivine_lib_io_logical::{
    ///     ComparisonOperator, Condition, Level, LogicalModel, Term, UpdateFunction, Variable,
    ///     ValidationIssue, VariableName,
    /// };
    ///
    /// let a = VariableName::new("a").unwrap();
    /// let mut model = LogicalModel::new();
    /// model.add_variable(Variable::new(a.clone())).unwrap();
    /// // `a` depends on itself: the term is fine, and no other term conflicts with it.
    /// model
    ///     .set_update_function(
    ///         &a,
    ///         UpdateFunction::Specified {
    ///             terms: vec![Term::new(
    ///                 Level::new(1),
    ///                 Condition::comparison(a.clone(), ComparisonOperator::GreaterOrEqual, Level::new(1)),
    ///             )],
    ///             default_level: Level::new(0),
    ///         },
    ///     )
    ///     .unwrap();
    /// assert!(model.validate().is_empty());
    /// ```
    pub fn validate(&self) -> ValidationReport {
        self.validate_with_options(&AnalysisOptions::new())
    }

    /// Validates the model, with the state-space limit of `options`. See [`validate`](Self::validate).
    ///
    /// ```
    /// use biodivine_lib_io_logical::{
    ///     AnalysisOptions, ComparisonOperator, Condition, Level, LogicalModel, Term,
    ///     UpdateFunction, Variable, ValidationIssue, VariableName,
    /// };
    ///
    /// let a = VariableName::new("a").unwrap();
    /// let b = VariableName::new("b").unwrap();
    /// let mut model = LogicalModel::new();
    /// model.add_variable(Variable::new(a.clone())).unwrap();
    /// model.add_variable(Variable::new(b.clone())).unwrap();
    /// model
    ///     .set_update_function(
    ///         &b,
    ///         UpdateFunction::Specified {
    ///             terms: vec![
    ///                 Term::new(
    ///                     Level::new(1),
    ///                     Condition::comparison(a.clone(), ComparisonOperator::GreaterOrEqual, Level::new(1)),
    ///                 ),
    ///                 Term::new(
    ///                     Level::new(0),
    ///                     Condition::comparison(b.clone(), ComparisonOperator::GreaterOrEqual, Level::new(1)),
    ///                 ),
    ///             ],
    ///             default_level: Level::new(0),
    ///         },
    ///     )
    ///     .unwrap();
    ///
    /// // The two terms overlap at `a = 1, b = 1`; with a limit below the four states of `a`
    /// // and `b`, the analysis is reported as not decided instead.
    /// let strict = AnalysisOptions::new().with_state_space_limit(3);
    /// let report = model.validate_with_options(&strict);
    /// assert_eq!(report.issues()[0].code(), ValidationIssue::CODE_STATE_SPACE_TOO_LARGE);
    /// ```
    pub fn validate_with_options(&self, options: &AnalysisOptions) -> ValidationReport {
        let mut issues = Vec::new();
        for variable in self.variables() {
            validate_variable(self, variable, options.state_space_limit, &mut issues);
        }
        for regulation in self.regulations() {
            validate_regulation(self, regulation, &mut issues);
        }
        ValidationReport { issues }
    }
}

/// Validates one variable; the issue order is the one documented on the module.
fn validate_variable(
    model: &LogicalModel,
    variable: &Variable,
    state_space_limit: u64,
    issues: &mut Vec<ValidationIssue>,
) {
    let maximum = variable.max_level();

    // 1. The initial level.
    if let Some(initial) = variable
        .initial_level()
        .filter(|initial| *initial > maximum)
    {
        issues.push(ValidationIssue::new(
            ValidationIssue::CODE_LEVEL_OUT_OF_RANGE,
            Some(variable),
            format!(
                "the initial level {initial} exceeds the maximum level {maximum} of the variable"
            ),
        ));
    }

    let UpdateFunction::Specified {
        terms,
        default_level,
    } = variable.update_function()
    else {
        return;
    };

    // 2. The term levels and the default level.
    for (index, term) in terms.iter().enumerate() {
        if term.level() > maximum {
            issues.push(ValidationIssue::new(
                ValidationIssue::CODE_LEVEL_OUT_OF_RANGE,
                Some(variable),
                format!(
                    "term {} selects the level {}, which exceeds the maximum level {maximum} of the variable",
                    index + 1,
                    term.level()
                ),
            ));
        }
    }
    if *default_level > maximum {
        issues.push(ValidationIssue::new(
            ValidationIssue::CODE_LEVEL_OUT_OF_RANGE,
            Some(variable),
            format!(
                "the default level {default_level} exceeds the maximum level {maximum} of the variable"
            ),
        ));
    }

    // 3. The names the conditions refer to.
    let inspections: Vec<_> = terms
        .iter()
        .map(|term| inspect(model, term.condition()))
        .collect();
    for (index, inspection) in inspections.iter().enumerate() {
        for unknown in &inspection.unknown {
            issues.push(ValidationIssue::new(
                ValidationIssue::CODE_UNKNOWN_VARIABLE,
                Some(variable),
                format!(
                    "term {} refers to the name {unknown:?}, which no variable of the model defines",
                    index + 1
                ),
            ));
        }
    }

    // 4. The analyses that a call makes undecidable. One issue per term with a call, only when
    // there is an analysis to skip: a single term neither conflicts nor is shadowed. Every
    // analysis that involves the term — its conflicts with the other terms, its own shadowing,
    // and the shadowing of later terms, whose query negates this condition — is skipped for the
    // same reason, and this issue covers them all.
    if terms.len() >= 2 {
        for (index, inspection) in inspections.iter().enumerate() {
            if inspection.has_call {
                issues.push(ValidationIssue::new(
                    ValidationIssue::CODE_NOT_DECIDABLE,
                    Some(variable),
                    format!(
                        "the condition of term {} contains a call of an uninterpreted function; the conflict and shadowing analyses that involve term {} cannot be decided from the model and are not performed",
                        index + 1,
                        index + 1
                    ),
                ));
            }
        }
    }

    // 5. Conflicting terms: pairs that can hold in the same state while selecting different
    // levels. Pairs with equal levels select the same level whichever term wins, and are not a
    // conflict.
    for (i, first) in terms.iter().enumerate() {
        for (j, second) in terms.iter().enumerate().skip(i + 1) {
            if first.level() == second.level() {
                continue;
            }
            match satisfiability(
                model,
                &[first.condition(), second.condition()],
                state_space_limit,
            ) {
                QueryVerdict::Satisfiable(witness) => issues.push(ValidationIssue::new(
                    ValidationIssue::CODE_CONFLICTING_TERMS,
                    Some(variable),
                    format!(
                        "terms {} and {} can hold in the same state ({}) but select the levels {} and {}; the first matching term wins",
                        i + 1,
                        j + 1,
                        format_witness(&witness),
                        first.level(),
                        second.level()
                    ),
                )),
                QueryVerdict::Unsatisfiable => {}
                // A call or an unknown name in either condition: reported above (steps 3 and 4),
                // never guessed at.
                QueryVerdict::NotDecidable(
                    NotDecidableCause::Call | NotDecidableCause::UnknownName(_),
                ) => {}
                QueryVerdict::NotDecidable(NotDecidableCause::StateSpaceTooLarge) => {
                    issues.push(ValidationIssue::new(
                        ValidationIssue::CODE_STATE_SPACE_TOO_LARGE,
                        Some(variable),
                        format!(
                            "whether terms {} and {} can hold in the same state ranges over more than {state_space_limit} combinations of the variables the conditions mention; raise `AnalysisOptions::state_space_limit` to decide it",
                            i + 1,
                            j + 1
                        ),
                    ));
                }
            }
        }
    }

    // 6. Unreachable terms: a term whose condition never holds, or whose condition only holds
    // where an earlier term's condition holds too.
    for (index, term) in terms.iter().enumerate() {
        let alone = satisfiability(model, &[term.condition()], state_space_limit);
        match alone {
            QueryVerdict::Unsatisfiable => {
                let message = if matches!(term.condition(), Condition::False) {
                    format!(
                        "the condition of term {} is always false, so the term never selects its level",
                        index + 1
                    )
                } else {
                    format!(
                        "the condition of term {} never holds, so the term never selects its level",
                        index + 1
                    )
                };
                issues.push(ValidationIssue::new(
                    ValidationIssue::CODE_UNREACHABLE_TERM,
                    Some(variable),
                    message,
                ));
                continue;
            }
            QueryVerdict::Satisfiable(_) => {}
            QueryVerdict::NotDecidable(
                NotDecidableCause::Call | NotDecidableCause::UnknownName(_),
            ) => {
                // Reported in steps 3 and 4; the shadowing query below would be undecidable for
                // the same reason, and is skipped.
                continue;
            }
            QueryVerdict::NotDecidable(NotDecidableCause::StateSpaceTooLarge) => {
                // The shadowing query ranges over at least the same states, so one report here
                // covers the term.
                issues.push(ValidationIssue::new(
                    ValidationIssue::CODE_STATE_SPACE_TOO_LARGE,
                    Some(variable),
                    format!(
                        "whether the condition of term {} can hold ranges over more than {state_space_limit} combinations of the variables the condition mentions; raise `AnalysisOptions::state_space_limit` to decide it",
                        index + 1
                    ),
                ));
                continue;
            }
        }
        if index == 0 {
            continue;
        }
        // The shadowing query: the term's condition together with the negation of every earlier
        // condition. Unsatisfiable means an earlier term always wins first.
        let negations: Vec<Condition> = terms[..index]
            .iter()
            .map(|earlier| !earlier.condition().clone())
            .collect();
        let mut query: Vec<&Condition> = vec![term.condition()];
        query.extend(negations.iter());
        match satisfiability(model, &query, state_space_limit) {
            QueryVerdict::Unsatisfiable => issues.push(ValidationIssue::new(
                ValidationIssue::CODE_UNREACHABLE_TERM,
                Some(variable),
                format!(
                    "term {} never selects its level: whenever its condition holds, the condition of an earlier term holds too",
                    index + 1
                ),
            )),
            QueryVerdict::Satisfiable(_) => {}
            QueryVerdict::NotDecidable(
                NotDecidableCause::Call | NotDecidableCause::UnknownName(_),
            ) => {}
            QueryVerdict::NotDecidable(NotDecidableCause::StateSpaceTooLarge) => {
                issues.push(ValidationIssue::new(
                    ValidationIssue::CODE_STATE_SPACE_TOO_LARGE,
                    Some(variable),
                    format!(
                        "whether term {} is shadowed by an earlier term ranges over more than {state_space_limit} combinations of the variables the conditions mention; raise `AnalysisOptions::state_space_limit` to decide it",
                        index + 1
                    ),
                ));
            }
        }
    }
}

/// Validates one regulation: its endpoints and its threshold.
fn validate_regulation(
    model: &LogicalModel,
    regulation: &Regulation,
    issues: &mut Vec<ValidationIssue>,
) {
    let source = model.find_variable(regulation.source());
    let target = model.find_variable(regulation.target());
    if source.is_none() || target.is_none() {
        let unknown = if source.is_none() {
            regulation.source()
        } else {
            regulation.target()
        };
        issues.push(ValidationIssue {
            code: ValidationIssue::CODE_UNKNOWN_VARIABLE,
            variable: target.cloned().map(|v| v.identifier().clone()),
            message: format!(
                "the regulation from {source_name:?} to {target_name:?} refers to the name {unknown:?}, which no variable of the model defines",
                source_name = regulation.source(),
                target_name = regulation.target(),
            ),
        });
        return;
    }
    if let Some(threshold) = regulation
        .threshold()
        .filter(|threshold| *threshold > source.expect("checked above").max_level())
    {
        issues.push(ValidationIssue {
            code: ValidationIssue::CODE_LEVEL_OUT_OF_RANGE,
            variable: Some(regulation.source().clone()),
            message: format!(
                "the threshold {threshold} of the regulation exceeds the maximum level {} of the source variable",
                source.expect("checked above").max_level()
            ),
        });
    }
}

/// Formats a witness state as `` `a` = 1, `b` = 0 ``.
fn format_witness(witness: &[(VariableName, u32)]) -> String {
    witness
        .iter()
        .map(|(name, level)| format!("{name:?} = {level}"))
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::condition::ComparisonOperator;
    use crate::name::Level;
    use crate::update::Term;

    /// Builds a variable whose levels deliberately break the invariant, to show that validation
    /// reports what the setters refuse.
    fn broken_variable(
        name: &str,
        max_level: u32,
        initial_level: Option<u32>,
        term_levels: &[u32],
        default_level: u32,
    ) -> Variable {
        let terms = term_levels
            .iter()
            .map(|level| Term::new(Level::new(*level), Condition::True))
            .collect();
        Variable::new_with_broken_levels(
            VariableName::new(name).unwrap(),
            Level::new(max_level),
            initial_level.map(Level::new),
            UpdateFunction::Specified {
                terms,
                default_level: Level::new(default_level),
            },
        )
    }

    #[test]
    fn test_level_out_of_range_names_the_variable() {
        // The setters refuse this variable; validation must still report every level above the
        // maximum, each naming the affected variable.
        let mut model = LogicalModel::new();
        model
            .add_variable(broken_variable("x", 1, Some(2), &[3], 2))
            .unwrap();
        let report = model.validate();
        let codes: Vec<_> = report
            .issues()
            .iter()
            .filter(|issue| issue.code() == ValidationIssue::CODE_LEVEL_OUT_OF_RANGE)
            .collect();
        assert_eq!(codes.len(), 3);
        for issue in codes {
            assert_eq!(issue.variable(), Some(&VariableName::new("x").unwrap()));
        }
        let message = report.issues()[0].message();
        assert!(message.contains("initial level 2"), "{message}");
        assert!(report.issues()[1].message().contains("term 1"), "{message}");
    }

    #[test]
    fn a_model_without_problems_validates_clean() {
        let a = VariableName::new("a").unwrap();
        let mut model = LogicalModel::new();
        model.add_variable(Variable::new(a.clone())).unwrap();
        let report = model.validate();
        assert!(report.is_empty(), "{report}");
        // Validating twice gives the same report.
        assert_eq!(report, model.validate());
    }

    #[test]
    fn validation_is_deterministic_on_a_problem_model() {
        let a = VariableName::new("a").unwrap();
        let b = VariableName::new("b").unwrap();
        let mut model = LogicalModel::new();
        model.add_variable(Variable::new(a.clone())).unwrap();
        model.add_variable(Variable::new(b.clone())).unwrap();
        model
            .set_update_function(
                &b,
                UpdateFunction::Specified {
                    terms: vec![
                        Term::new(
                            Level::new(1),
                            Condition::comparison(
                                a.clone(),
                                ComparisonOperator::GreaterOrEqual,
                                Level::new(1),
                            ),
                        ),
                        Term::new(
                            Level::new(0),
                            Condition::comparison(
                                b.clone(),
                                ComparisonOperator::GreaterOrEqual,
                                Level::new(1),
                            ),
                        ),
                    ],
                    default_level: Level::new(0),
                },
            )
            .unwrap();
        let first = model.validate();
        assert_eq!(first, model.validate());
        assert!(!first.is_empty());
    }
}
