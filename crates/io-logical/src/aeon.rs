//! Conversion between the `.aeon` format and the common [`LogicalModel`].
//!
//! The `.aeon` format writes regulations (`source -sign target`, with an optional `?` marking the
//! regulation non-observable) and update functions (`$target: expression`, a Boolean expression
//! over variables, the constants `true`/`false`/`0`/`1` and calls of uninterpreted function
//! parameters). It is a Boolean format: every variable has the levels `0` and `1`.
//!
//! # What the conversion does
//!
//! [`to_logical`] reads a parsed `AeonModel` into the common model: each variable becomes a
//! Boolean variable, each regulation keeps its sign and its observable mark (translated to
//! *essentiality*: observable is [`Essentiality::Yes`], non-observable [`Essentiality::No`]), and
//! each update function becomes the single term "level 1 when the expression holds, level 0
//! otherwise". The format's comments and `#!` annotations have no place in the common model, so
//! they are dropped and reported.
//!
//! [`from_logical`] writes a common model back as an `AeonModel`. It is the reverse: a Boolean
//! update function becomes an expression, an essential regulation becomes an observable one. A
//! variable that is an *input* and that nothing else mentions has no place in a `.aeon` file
//! (variables are regulation endpoints and function targets), so it is written with the identity
//! function and reported; an input that regulates something is written through the regulation
//! line alone, as the format intends. Names the format cannot express are refused by default and
//! rewritten injectively under [`Renaming::Allow`].
//!
//! # Codes
//!
//! Report entries and errors produced here, in kebab-case:
//!
//! - `multi-level-variable` — a variable, term level, default level or comparison level that a
//!   Boolean format cannot express (an error: it would change the dynamics), unless the options
//!   allow a dynamics change, which applies the multi-valued-to-Boolean encoding instead.
//! - `boolean-encoding` — a multi-valued variable replaced by one Boolean variable per level,
//!   under [`Dynamics::Allow`](crate::Dynamics::Allow); the encoding moves one level at a time
//!   (a report entry).
//! - `regulation-dropped` — a regulation dropped because the Boolean encoding replaced its
//!   endpoints with Boolean bits (a report entry).
//! - `comparison-not-boolean` — a comparison whose truth is not a Boolean function of the
//!   variable (an error).
//! - `call-not-expressible` — an uninterpreted function call the target format has no place for
//!   (an error).
//! - `sign-not-expressible` — a regulation sign the format cannot write (a report entry).
//! - `threshold-dropped` — a regulation threshold the format has no place for (a report entry).
//! - `essentiality-not-expressible` — an unknown essentiality, which the format's two-state
//!   observable mark cannot carry (a report entry).
//! - `comments-dropped`, `annotations-dropped` — model comments and `#!` annotations, which the
//!   common model does not hold (report entries).
//! - `initial-level-dropped`, `position-dropped`, `display-name-dropped`,
//!   `variable-annotations-dropped` — variable metadata the format cannot write (report entries).
//! - `input-as-identity` — an input nothing else mentions, written with the identity function
//!   because the format has no other place for it (report entry).
//! - `renamed` — a name the format cannot express, rewritten injectively (report entry, from
//!   [`LogicalModel::rename_invalid_names`](crate::LogicalModel::rename_invalid_names)).
//! - `invalid-name` — a name the format cannot express, refused because renaming is off (error).
//! - `duplicate-regulation` — the model holds two regulations with the same source and target,
//!   which a `.aeon` file cannot write: one regulation line per ordered pair (error). A common
//!   model can hold several regulations per pair — a GINsim round trip over a model with several
//!   edges between the same nodes produces them — so the conversion refuses instead of dropping
//!   one.

use std::collections::HashSet;

use biodivine_lib_io_aeon as aeon;
use biodivine_lib_io_core::{Expression, Span};

use crate::condition::{ComparisonOperator, Condition};
use crate::conversion::{Conversion, ConversionOptions, ConversionReport, Renaming, ReportEntry};
use crate::error::ConversionError;
use crate::expression_walk::{ConditionBuilder, NodeHandler, build_condition, walk};
use crate::logical_model::LogicalModel;
use crate::name::{Level, VariableName};
use crate::regulation::{Essentiality, Regulation, Sign};
use crate::update::{Term, UpdateFunction};
use crate::variable::Variable;

/// The constant spellings of the format, which are never variable or function names.
const CONSTANTS: [&str; 6] = ["true", "false", "0", "1", "True", "False"];

/// Whether `text` is a name the `.aeon` format accepts: non-empty, every character a letter, a
/// digit, `_`, `{` or `}`, and not one of the constant spellings. This mirrors the format's own
/// one name rule.
fn is_valid_name(text: &str) -> bool {
    !text.is_empty()
        && !CONSTANTS.contains(&text)
        && text
            .chars()
            .all(|c| c.is_alphanumeric() || c == '_' || c == '{' || c == '}')
}

/// The first replacement candidate for a name the format cannot express: every character the
/// format cannot write becomes `_`, and the result is made non-empty and non-constant.
fn propose_name(text: &str) -> String {
    let cleaned: String = text
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '_' || c == '{' || c == '}' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() || CONSTANTS.contains(&cleaned.as_str()) {
        format!("_{cleaned}")
    } else {
        cleaned
    }
}

/// A [`VariableName`] of the common model from a `.aeon` name. `.aeon` names are never empty, so
/// this cannot fail; the `Result` keeps the code panic-free.
fn to_logical_name(name: &aeon::VariableName) -> Result<VariableName, ReportEntry> {
    VariableName::new(name.as_str()).map_err(|_| {
        ReportEntry::new(
            "invalid-name",
            None,
            format!("the name `{name}` is empty and cannot become a variable"),
        )
    })
}

/// A `.aeon` name from a common variable name, or an error entry when the format cannot write it
/// and renaming is off.
fn to_aeon_name(name: &VariableName) -> Result<aeon::VariableName, ReportEntry> {
    aeon::VariableName::new(name.as_str()).map_err(|_| {
        ReportEntry::new(
            "invalid-name",
            Some(name.clone()),
            format!(
                "the name `{name}` cannot be written in the .aeon format; enable renaming to \
                 rewrite it"
            ),
        )
    })
}

/// Reads an `.aeon` update-function expression into a [`Condition`].
///
/// An identifier is one of three things: a constant spelling (`true`, `0`, `True` and the like),
/// a variable of the model, or the name of an uninterpreted function parameter used without
/// arguments. The operator symbols are the format's own; `^`, `=>` and `<=>` have no direct
/// counterpart in the common condition and are expanded into the Boolean structure they mean,
/// which is reported.
struct AeonToLogical<'a> {
    variables: &'a HashSet<String>,
    /// The variable whose function is being read, named in the report entries of rewrites.
    target: Option<VariableName>,
    report: Vec<ReportEntry>,
}

impl NodeHandler for AeonToLogical<'_> {
    fn identifier(&mut self, name: &str) -> Result<Condition, ReportEntry> {
        match name {
            // In `.aeon` the spellings `true`, `1` and `True` are the constant true, and
            // `false`, `0` and `False` the constant false.
            "true" | "1" | "True" => Ok(Condition::True),
            "false" | "0" | "False" => Ok(Condition::False),
            _ if self.variables.contains(name) => Ok(Condition::comparison(
                VariableName::new(name)
                    .map_err(|error| ReportEntry::new("invalid-name", None, error.to_string()))?,
                ComparisonOperator::GreaterOrEqual,
                Level::new(1),
            )),
            // A bare identifier that is neither a constant nor a variable is a function parameter
            // used without arguments: an uninterpreted call with no arguments.
            _ => Ok(Condition::call(name, Vec::new())),
        }
    }

    fn literal(&mut self, text: &str) -> Result<Condition, ReportEntry> {
        // The .aeon dialect has no numeric literals, so this is unreachable for parsed input; it
        // reads a stray literal the way the constant identifiers are read.
        match text {
            "0" | "false" => Ok(Condition::False),
            _ => Ok(Condition::True),
        }
    }

    fn prefix(&mut self, operator: &str, operand: Condition) -> Result<Condition, ReportEntry> {
        if operator == "!" {
            Ok(!operand)
        } else {
            Err(ReportEntry::new(
                "comparison-not-boolean",
                self.target.clone(),
                format!("the .aeon prefix operator `{operator}` is not understood"),
            ))
        }
    }

    fn infix(
        &mut self,
        operator: &str,
        left: Condition,
        right: Condition,
    ) -> Result<Condition, ReportEntry> {
        match operator {
            "&" => Ok(Condition::And(vec![left, right])),
            "|" => Ok(Condition::Or(vec![left, right])),
            // `^`, `=>` and `<=>` have no counterpart in the common condition; the expansions
            // below keep the meaning exactly and are reported.
            "^" => {
                self.report.push(self.rewrite("the operator `^` (xor)"));
                Ok(Condition::Or(vec![
                    Condition::And(vec![left.clone(), !right.clone()]),
                    Condition::And(vec![!left.clone(), right]),
                ]))
            }
            "=>" => {
                self.report
                    .push(self.rewrite("the operator `=>` (implication)"));
                Ok(Condition::Or(vec![!left, right]))
            }
            "<=>" => {
                self.report
                    .push(self.rewrite("the operator `<=>` (equivalence)"));
                Ok(Condition::Or(vec![
                    Condition::And(vec![left.clone(), right.clone()]),
                    Condition::And(vec![!left, !right]),
                ]))
            }
            other => Err(ReportEntry::new(
                "comparison-not-boolean",
                self.target.clone(),
                format!("the .aeon infix operator `{other}` is not understood"),
            )),
        }
    }

    fn call(&mut self, name: &str, arguments: Vec<Condition>) -> Result<Condition, ReportEntry> {
        Ok(Condition::call(name, arguments))
    }
}

impl AeonToLogical<'_> {
    fn rewrite(&self, what: &str) -> ReportEntry {
        ReportEntry::new(
            "operator-expanded",
            self.target.clone(),
            format!(
                "{what} has no counterpart in the common model and was expanded into the \
                     Boolean structure it means"
            ),
        )
    }
}

/// Writes a [`Condition`] back as a `.aeon` expression.
///
/// Every variable of a Boolean model is at level `0` or `1`, so a comparison is a Boolean
/// function of the variable and is written as `false`, `true`, the variable, or its negation,
/// whichever it is. The Boolean structure uses the format's operators; an uninterpreted call is
/// written as a call.
struct AeonBuilder;

impl AeonBuilder {
    fn identifier(&self, name: &str) -> Expression {
        Expression::identifier(name, Span::new(0, name.len()))
    }

    fn fold(&self, parts: Vec<Expression>, operator: &str) -> Expression {
        // Right-fold: `.aeon` groups its binary operators to the right, and a right-nested chain
        // prints without parentheses.
        let mut iter = parts.into_iter().rev();
        let mut result = iter.next().unwrap_or_else(|| self.identifier("false"));
        for part in iter {
            result = Expression::infix(part, operator, result);
        }
        result
    }
}

impl ConditionBuilder for AeonBuilder {
    fn build_true(&mut self) -> Result<Expression, ReportEntry> {
        Ok(self.identifier("true"))
    }

    fn build_false(&mut self) -> Result<Expression, ReportEntry> {
        Ok(self.identifier("false"))
    }

    fn build_comparison(
        &mut self,
        variable: &VariableName,
        operator: ComparisonOperator,
        level: Level,
    ) -> Result<Expression, ReportEntry> {
        // The variable is Boolean (level 0 or 1), so the comparison is one of false, true, the
        // variable or its negation; which one is decided by its value at the two levels.
        let at = |value: u32| match operator {
            ComparisonOperator::Less => value < level.value(),
            ComparisonOperator::LessOrEqual => value <= level.value(),
            ComparisonOperator::Equal => value == level.value(),
            ComparisonOperator::GreaterOrEqual => value >= level.value(),
            ComparisonOperator::Greater => value > level.value(),
        };
        let (at_zero, at_one) = (at(0), at(1));
        let name = variable.as_str().to_owned();
        Ok(match (at_zero, at_one) {
            (false, false) | (true, true) => {
                self.identifier(if at_zero { "true" } else { "false" })
            }
            (false, true) => self.identifier(&name),
            (true, false) => Expression::prefix("!", self.identifier(&name)),
        })
    }

    fn build_not(&mut self, operand: Expression) -> Result<Expression, ReportEntry> {
        Ok(Expression::prefix("!", operand))
    }

    fn build_and(&mut self, parts: Vec<Expression>) -> Result<Expression, ReportEntry> {
        Ok(self.fold(parts, "&"))
    }

    fn build_or(&mut self, parts: Vec<Expression>) -> Result<Expression, ReportEntry> {
        Ok(self.fold(parts, "|"))
    }

    fn build_call(
        &mut self,
        name: &str,
        arguments: Vec<Expression>,
    ) -> Result<Expression, ReportEntry> {
        Ok(Expression::call(name, arguments, Span::new(0, name.len())))
    }
}

/// Reads a parsed `.aeon` model into the common model.
///
/// Every variable becomes Boolean, every regulation keeps its sign and observable mark, and every
/// update function becomes the term "level 1 when the expression holds, else level 0". Comments
/// and `#!` annotations are dropped and reported, because the common model holds neither.
///
/// ```
/// use biodivine_lib_io_logical::aeon;
/// use biodivine_lib_io_aeon::AeonModel;
///
/// let model = AeonModel::parse("a -> c\nb -> c\n$c: a & !b\n")
///     .expect("valid")
///     .into_value();
/// let conversion = aeon::to_logical(&model).expect("a Boolean model converts");
/// // `a`, `b` and `c` are variables; `a -> c` and `b -> c` are regulations.
/// assert_eq!(conversion.value().variables().len(), 3);
/// assert_eq!(conversion.value().regulations().len(), 2);
/// // The report is empty: nothing was dropped or rewritten.
/// assert!(conversion.report().is_empty());
/// ```
pub fn to_logical(model: &aeon::AeonModel) -> Result<Conversion<LogicalModel>, ConversionError> {
    let mut report: Vec<ReportEntry> = Vec::new();
    let mut errors: Vec<ReportEntry> = Vec::new();
    let mut logical = LogicalModel::new();

    // The set of variable names, so an identifier in a function is read as a variable or as a
    // function parameter. It is a lookup set only; nothing iterates it.
    let variables: HashSet<String> = model
        .variables()
        .map(|name| name.as_str().to_owned())
        .collect();

    for name in model.variables() {
        match to_logical_name(name) {
            Ok(identifier) => {
                if let Err(error) = logical.add_variable(Variable::new(identifier)) {
                    errors.push(ReportEntry::new("invalid-name", None, error.to_string()));
                }
            }
            Err(error) => errors.push(error),
        }
    }

    for regulation in model.regulations() {
        let (Ok(source), Ok(target)) = (
            to_logical_name(regulation.source()),
            to_logical_name(regulation.target()),
        ) else {
            errors.push(ReportEntry::new(
                "invalid-name",
                None,
                "a regulation endpoint is not a usable name".to_owned(),
            ));
            continue;
        };
        let sign = match regulation.sign() {
            aeon::Sign::Positive => Sign::Positive,
            aeon::Sign::Negative => Sign::Negative,
            aeon::Sign::Unknown => Sign::Unknown,
        };
        let essentiality = if regulation.observable() {
            // An observable regulation is one the source must influence the target: essential.
            // A non-observable one need not: not essential. The format's two marks are the two
            // definite essentialities; `Unknown` is what a model that does not say carries.
            Essentiality::Yes
        } else {
            Essentiality::No
        };
        let regulation = Regulation::new(source, target)
            .with_sign(sign)
            .with_essentiality(essentiality);
        if let Err(error) = logical.add_regulation(regulation) {
            errors.push(ReportEntry::new("invalid-name", None, error.to_string()));
        }
    }

    for function in model.update_functions() {
        let mut handler = AeonToLogical {
            variables: &variables,
            target: VariableName::new(function.target().as_str()).ok(),
            report: Vec::new(),
        };
        let (condition, mut function_errors) = walk(function.function(), &mut handler);
        errors.append(&mut function_errors);
        report.append(&mut handler.report);
        let update = UpdateFunction::Specified {
            terms: vec![Term::new(Level::new(1), condition)],
            default_level: Level::new(0),
        };
        if let Ok(target) = to_logical_name(function.target())
            && let Err(error) = logical.set_update_function(&target, update)
        {
            errors.push(ReportEntry::new("invalid-name", None, error.to_string()));
        }
    }

    // Comments and annotations have no place in the common model.
    for comment in model.comments() {
        report.push(ReportEntry::new(
            "comments-dropped",
            None,
            format!("the comment `# {comment}` is not part of the common model"),
        ));
    }
    for annotation in model.annotations() {
        report.push(ReportEntry::new(
            "annotations-dropped",
            None,
            format!("the annotation `{annotation}` is not part of the common model"),
        ));
    }

    if !errors.is_empty() {
        return Err(ConversionError::new(errors).expect("errors are not empty"));
    }
    Ok(Conversion::new(logical, ConversionReport::new(report)))
}

/// The condition under which a Boolean update function selects level 1.
///
/// The first matching term wins, so level 1 is selected exactly when the first term that matches
/// selects level 1, or when no term matches and the default is level 1.
fn selects_level_one(terms: &[Term], default_level: Level) -> Condition {
    let mut alternatives: Vec<Condition> = Vec::new();
    let mut earlier: Vec<Condition> = Vec::new();
    for term in terms {
        if term.level() == Level::new(1) {
            if earlier.is_empty() {
                alternatives.push(term.condition().clone());
            } else {
                alternatives.push(Condition::And(vec![
                    term.condition().clone(),
                    Condition::Not(Box::new(Condition::Or(earlier.clone()))),
                ]));
            }
        }
        earlier.push(term.condition().clone());
    }
    if default_level == Level::new(1) {
        let no_term_matches = Condition::Not(Box::new(Condition::Or(earlier)));
        alternatives.push(no_term_matches);
    }
    Condition::Or(alternatives)
}

/// Writes a common model as an `.aeon` model.
///
/// A variable, term, default or comparison level above `1` is the error
/// [`multi-level-variable`](crate), because a Boolean format cannot express it — unless the
/// options ask for a change of dynamics with [`Dynamics::Allow`](crate::Dynamics::Allow), which
/// applies the multi-valued-to-Boolean encoding: every multi-valued variable becomes one Boolean
/// variable per level, whose joint state moves the variable **one level at a time** (see
/// [`LogicalModel::boolean_encoding`](crate::LogicalModel::boolean_encoding)); the report says
/// so, per encoded variable. Names the format cannot write are refused unless the options allow
/// renaming, which rewrites them injectively and reports the mapping. Inputs are written the way
/// the format intends: an input that regulates something through its regulation line, and an
/// input nothing else mentions with the identity function (reported), since the format has no
/// other place for it.
///
/// ```
/// use biodivine_lib_io_logical::{
///     ConversionOptions, Essentiality, LogicalModel, Regulation, Sign, Variable, VariableName,
///     aeon,
/// };
///
/// let a = VariableName::new("a").unwrap();
/// let b = VariableName::new("b").unwrap();
/// let mut model = LogicalModel::new();
/// model.add_variable(Variable::new(a.clone())).unwrap();
/// model.add_variable(Variable::new(b.clone())).unwrap();
/// model
///     .add_regulation(
///         Regulation::new(a, b)
///             .with_sign(Sign::Positive)
///             .with_essentiality(Essentiality::Yes),
///     )
///     .unwrap();
/// let conversion = aeon::from_logical(&model, &ConversionOptions::default()).expect("converts");
/// // `a` is an input that regulates `b`, so the regulation line is the whole file.
/// assert_eq!(conversion.value().to_string(), "a -> b\n");
/// ```
pub fn from_logical(
    model: &LogicalModel,
    options: &ConversionOptions,
) -> Result<Conversion<aeon::AeonModel>, ConversionError> {
    let mut report: Vec<ReportEntry> = Vec::new();
    let mut errors: Vec<ReportEntry> = Vec::new();

    // A multi-valued model is not Boolean: under Dynamics::Allow the multi-valued-to-Boolean
    // encoding replaces each multi-valued variable with its bits (reported, one level at a
    // time); under the default Dynamics::Forbid every multi-valued variable is the error
    // multi-level-variable.
    let (boolean_model, encoding_report, encoding_errors) =
        crate::encoding::booleanize(model, options.dynamics(), multi_level);
    report.extend(encoding_report);
    errors.extend(encoding_errors);

    // Names the format cannot express: rewrite injectively, or refuse.
    let working = match options.renaming() {
        Renaming::Refuse => {
            for variable in boolean_model.variables() {
                if !is_valid_name(variable.identifier().as_str()) {
                    errors.push(ReportEntry::new(
                        "invalid-name",
                        Some(variable.identifier().clone()),
                        format!(
                            "the name `{}` cannot be written in the .aeon format; enable renaming \
                             to rewrite it",
                            variable.identifier()
                        ),
                    ));
                }
            }
            boolean_model.clone()
        }
        Renaming::Allow => match boolean_model.rename_invalid_names(is_valid_name, propose_name) {
            Ok(rewriting) => {
                report.extend(rewriting.report().entries().iter().cloned());
                rewriting.model().clone()
            }
            Err(error) => {
                errors.push(ReportEntry::new("invalid-name", None, error.to_string()));
                boolean_model.clone()
            }
        },
    };
    if !errors.is_empty() {
        return Err(ConversionError::new(errors).expect("errors are not empty"));
    }

    let mut output = aeon::AeonModel::new();

    // Regulations first, so that their endpoints become variables before the functions are read.
    for regulation in working.regulations() {
        let source = match to_aeon_name(regulation.source()) {
            Ok(name) => name,
            Err(error) => {
                errors.push(error);
                continue;
            }
        };
        let target = match to_aeon_name(regulation.target()) {
            Ok(name) => name,
            Err(error) => {
                errors.push(error);
                continue;
            }
        };
        let sign = match regulation.sign() {
            Sign::Positive => aeon::Sign::Positive,
            Sign::Negative => aeon::Sign::Negative,
            Sign::Dual | Sign::Unknown => {
                if regulation.sign() == Sign::Dual {
                    report.push(ReportEntry::new(
                        "sign-not-expressible",
                        Some(regulation.target().clone()),
                        "the .aeon format has no dual sign; the regulation is written with an \
                         unknown sign",
                    ));
                }
                aeon::Sign::Unknown
            }
        };
        if regulation.threshold().is_some() {
            report.push(ReportEntry::new(
                "threshold-dropped",
                Some(regulation.target().clone()),
                "the .aeon format has no regulation threshold; it is dropped",
            ));
        }
        // The format's observable mark is a two-state translation of essentiality: `Yes` is
        // observable, `No` and `Unknown` are not. `Unknown` is the one value the format cannot
        // carry, so it is reported; `No` is the faithful counterpart of a non-observable mark.
        if regulation.essentiality() == Essentiality::Unknown {
            report.push(ReportEntry::new(
                "essentiality-not-expressible",
                Some(regulation.target().clone()),
                "the .aeon format marks a regulation observable or not, with no third value; an \
                 unknown essentiality is written as non-observable",
            ));
        }
        let observable = matches!(regulation.essentiality(), Essentiality::Yes);
        let regulation = if observable {
            aeon::Regulation::new(source, target, sign)
        } else {
            aeon::Regulation::unobservable(source, target, sign)
        };
        if let Err(error) = output.add_regulation(regulation) {
            let code = match &error {
                aeon::ModelError::DuplicateRegulation { .. } => "duplicate-regulation",
                _ => "invalid-name",
            };
            errors.push(ReportEntry::new(code, None, error.to_string()));
        }
    }

    // Update functions. An input that nothing else mentions gets the identity function, because a
    // `.aeon` file defines its variables only through regulations and functions.
    let involved: HashSet<String> = working
        .regulations()
        .iter()
        .flat_map(|r| {
            [
                r.source().as_str().to_owned(),
                r.target().as_str().to_owned(),
            ]
        })
        .collect();
    for variable in working.variables() {
        let name = variable.identifier();

        // Variable metadata the format cannot write, reported for every variable.
        if variable.initial_level().is_some() {
            report.push(ReportEntry::new(
                "initial-level-dropped",
                Some(name.clone()),
                "the .aeon format has no initial level; it is dropped",
            ));
        }
        if variable.position().is_some() {
            report.push(ReportEntry::new(
                "position-dropped",
                Some(name.clone()),
                "the .aeon format has no variable position; it is dropped",
            ));
        }
        if variable.display_name().is_some() {
            report.push(ReportEntry::new(
                "display-name-dropped",
                Some(name.clone()),
                "the .aeon format has no display name; it is dropped",
            ));
        }
        if !variable.annotations().qualifiers().is_empty()
            || !variable.annotations().notes().is_empty()
        {
            report.push(ReportEntry::new(
                "variable-annotations-dropped",
                Some(name.clone()),
                "the common model's per-variable annotations have no .aeon counterpart; they are \
                 dropped",
            ));
        }

        // The update function, as an expression of the format.
        let expression = match variable.update_function() {
            UpdateFunction::Unknown => {
                // An input: written through its regulation line when it regulates or is regulated,
                // and with the identity function when nothing else mentions it.
                if involved.contains(name.as_str()) {
                    continue;
                }
                report.push(ReportEntry::new(
                    "input-as-identity",
                    Some(name.clone()),
                    "the input has no regulation and no other place in a .aeon file, so it is \
                     written with the identity function",
                ));
                // The identity: the bare variable, which as a Boolean expression means the level
                // is kept (level 1 exactly when it already is 1).
                Expression::identifier(name.as_str(), Span::new(0, name.as_str().len()))
            }
            UpdateFunction::Specified {
                terms,
                default_level,
            } => {
                let condition = selects_level_one(terms, *default_level);
                let mut builder = AeonBuilder;
                let (expression, build_errors) = build_condition(&condition, &mut builder);
                errors.extend(build_errors);
                expression
            }
        };
        let target = match to_aeon_name(name) {
            Ok(target) => target,
            Err(error) => {
                errors.push(error);
                continue;
            }
        };
        let function = aeon::UpdateFunction::new(target, expression);
        if let Err(error) = output.add_update_function(function) {
            errors.push(ReportEntry::new("invalid-name", None, error.to_string()));
        }
    }

    if !errors.is_empty() {
        return Err(ConversionError::new(errors).expect("errors are not empty"));
    }
    Ok(Conversion::new(output, ConversionReport::new(report)))
}

/// The error entry for a level a Boolean format cannot express.
fn multi_level(name: &VariableName) -> ReportEntry {
    ReportEntry::new(
        "multi-level-variable",
        Some(name.clone()),
        format!(
            "the variable `{name}` is not Boolean; a .aeon format variable has the levels 0 and \
             1 only"
        ),
    )
}
