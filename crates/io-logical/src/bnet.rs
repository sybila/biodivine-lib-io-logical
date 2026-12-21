//! Conversion between the `.bnet` truth-table format and the common [`LogicalModel`].
//!
//! A `.bnet` file is a header (`targets, factors`) and one line per target: `target, function`,
//! optionally `, probability` for a probabilistic network. The function is a Boolean expression
//! over the other variables with the operators `!`, `&`, `|` and `=>`, the constants `0` and `1`,
//! and the defined functions `all`, `any`, `maj`, `sumgt` and `sumlt`.
//!
//! # What the conversion does
//!
//! [`to_logical`] reads a parsed `BnetModel` into the common model. A probabilistic network —
//! one rule with a probability, or a target with more than one rule — has no counterpart in the
//! common model, which holds a single Boolean function per variable, so it is the error
//! `probabilistic-model` (or `repeated-target`). Otherwise every target becomes a Boolean variable
//! with the rule's function, and a name that a function references but no rule targets is an input
//! (its level never changes on its own).
//!
//! [`from_logical`] writes a common model back as a `BnetModel`. Every variable gets a rule, so
//! an input that nothing references is still written, as the identity function `x, x` — the
//! format's way of saying a variable never changes; dropping such an input would lose a
//! variable of the model. Probabilities are never written, because the common model holds none. Names the
//! format cannot write are refused by default and rewritten injectively under
//! [`Renaming::Allow`], which is what keeps the rewriting of `β`, `a{1}`
//! and a name that collides with `_1` valid and collision-free.
//!
//! # Codes
//!
//! Report entries and errors produced here, in kebab-case:
//!
//! - `probabilistic-model` — a rule carries a probability (an error).
//! - `repeated-target` — a target has more than one rule (an error).
//! - `multi-level-variable` — a level above `1`, which a Boolean format cannot express (an
//!   error), unless the options allow a dynamics change, which applies the multi-valued-to-
//!   Boolean encoding instead.
//! - `boolean-encoding` — a multi-valued variable replaced by one Boolean variable per level,
//!   under [`Dynamics::Allow`](crate::Dynamics::Allow); the encoding moves one level at a time
//!   (a report entry).
//! - `regulation-dropped` — a regulation dropped because the Boolean encoding replaced its
//!   endpoints with Boolean bits (a report entry).
//! - `update-function-missing` — a variable the model leaves without an update function while
//!   something regulates it; a `.bnet` file needs one rule per variable (an error).
//! - `function-not-expressible` — a function call the common model cannot hold, such as `maj` or
//!   a `sumgt` whose threshold is a number (an error).
//! - `call-not-expressible` — an uninterpreted function call, which `.bnet` has no place for (an
//!   error).
//! - `comparison-not-boolean` — a comparison that is not a Boolean function of the variable (an
//!   error).
//! - `operator-expanded` — `=>` or a defined function expanded into the Boolean structure it
//!   means (a report entry).
//! - `regulation-not-expressible` — a regulation, which the format has no syntax for (a report
//!   entry).
//! - `comments-dropped` — a comment, which the common model does not hold (a report entry).
//! - `initial-level-dropped`, `position-dropped`, `display-name-dropped`,
//!   `variable-annotations-dropped` — variable metadata the format cannot write (report entries).
//! - `renamed` — a name rewritten injectively (report entry).
//! - `invalid-name` — a name the format cannot express, refused because renaming is off (error).

use std::collections::HashSet;

use biodivine_lib_io_bnet as bnet;
use biodivine_lib_io_core::Expression;

use crate::condition::{ComparisonOperator, Condition};
use crate::conversion::{Conversion, ConversionOptions, ConversionReport, Renaming, ReportEntry};
use crate::error::ConversionError;
use crate::expression_walk::{
    ConditionBuilder, NodeHandler, build_condition, collect_identifiers, walk,
};
use crate::logical_model::LogicalModel;
use crate::name::{Level, VariableName};
use crate::update::{Term, UpdateFunction};
use crate::variable::Variable;

/// Whether `text` is a name the `.bnet` format accepts: an ASCII letter or underscore first, then
/// ASCII letters, digits and underscores. This is the grammar of `boolnet-loadNetwork.Rd`.
fn is_valid_name(text: &str) -> bool {
    let mut chars = text.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// The first replacement candidate for a name the format cannot write: every character outside
/// the grammar becomes `_`, and the result is made to start with a letter or underscore. This is
/// what makes the result valid rather than a bare `_` prefix.
fn propose_name(text: &str) -> String {
    let mut cleaned: String = text
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() || cleaned.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        cleaned.insert(0, '_');
    }
    cleaned
}

/// Reads a `.bnet` function into a [`Condition`].
///
/// Every identifier is a variable; the constants are the literals `0` and `1`. `=>` has no
/// counterpart in the common condition and is expanded into `!left | right`, which is reported.
/// `all` and `any` are expanded into the conjunction and disjunction they mean; `maj`, `sumgt` and
/// `sumlt` count, which the common condition cannot hold, and are errors.
struct BnetToLogical {
    target: Option<VariableName>,
    report: Vec<ReportEntry>,
}

impl NodeHandler for BnetToLogical {
    fn identifier(&mut self, name: &str) -> Result<Condition, ReportEntry> {
        Ok(Condition::comparison(
            VariableName::new(name)
                .map_err(|error| ReportEntry::new("invalid-name", None, error.to_string()))?,
            ComparisonOperator::GreaterOrEqual,
            Level::new(1),
        ))
    }

    fn literal(&mut self, text: &str) -> Result<Condition, ReportEntry> {
        match text {
            "0" => Ok(Condition::False),
            "1" => Ok(Condition::True),
            other => Err(ReportEntry::new(
                "comparison-not-boolean",
                self.target.clone(),
                format!("the constant `{other}` is not part of the .bnet grammar"),
            )),
        }
    }

    fn prefix(&mut self, operator: &str, operand: Condition) -> Result<Condition, ReportEntry> {
        if operator == "!" {
            Ok(!operand)
        } else {
            Err(ReportEntry::new(
                "comparison-not-boolean",
                self.target.clone(),
                format!("the .bnet prefix operator `{operator}` is not understood"),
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
            "=>" => {
                self.report.push(ReportEntry::new(
                    "operator-expanded",
                    self.target.clone(),
                    "the operator `=>` (implication) has no counterpart in the common model and \
                     was expanded into the Boolean structure it means",
                ));
                Ok(Condition::Or(vec![!left, right]))
            }
            other => Err(ReportEntry::new(
                "comparison-not-boolean",
                self.target.clone(),
                format!("the .bnet infix operator `{other}` is not understood"),
            )),
        }
    }

    fn call(&mut self, name: &str, arguments: Vec<Condition>) -> Result<Condition, ReportEntry> {
        match name {
            "all" => {
                self.report.push(ReportEntry::new(
                    "operator-expanded",
                    self.target.clone(),
                    "the function `all` was expanded into the conjunction it means",
                ));
                Ok(Condition::and(arguments))
            }
            "any" => {
                self.report.push(ReportEntry::new(
                    "operator-expanded",
                    self.target.clone(),
                    "the function `any` was expanded into the disjunction it means",
                ));
                Ok(Condition::or(arguments))
            }
            other => Err(ReportEntry::new(
                "function-not-expressible",
                self.target.clone(),
                format!(
                    "the function `{other}` counts or takes a majority, which the common \
                     condition cannot hold"
                ),
            )),
        }
    }
}

/// Writes a [`Condition`] back as a `.bnet` function.
///
/// The constants are the literals `0` and `1`; a comparison of a Boolean variable is `false`,
/// `true`, the variable or its negation, whichever it is. `&` and `|` are left-associative in the
/// format, so the fold is to the left. An uninterpreted call has no `.bnet` counterpart.
struct BnetBuilder;

impl BnetBuilder {
    fn identifier(&self, name: &str) -> Expression {
        Expression::identifier(name, biodivine_lib_io_core::Span::new(0, name.len()))
    }

    fn fold(&self, parts: Vec<Expression>, operator: &str) -> Expression {
        // Left-fold: `.bnet` groups `&` and `|` to the left, and a left-nested chain prints
        // without parentheses.
        let mut iter = parts.into_iter();
        let mut result = iter
            .next()
            .unwrap_or_else(|| Expression::literal("0", biodivine_lib_io_core::Span::new(0, 1)));
        for part in iter {
            result = Expression::infix(result, operator, part);
        }
        result
    }
}

impl ConditionBuilder for BnetBuilder {
    fn build_true(&mut self) -> Result<Expression, ReportEntry> {
        Ok(Expression::literal(
            "1",
            biodivine_lib_io_core::Span::new(0, 1),
        ))
    }

    fn build_false(&mut self) -> Result<Expression, ReportEntry> {
        Ok(Expression::literal(
            "0",
            biodivine_lib_io_core::Span::new(0, 1),
        ))
    }

    fn build_comparison(
        &mut self,
        variable: &VariableName,
        operator: ComparisonOperator,
        level: Level,
    ) -> Result<Expression, ReportEntry> {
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
            (false, false) => self.build_false()?,
            (true, true) => self.build_true()?,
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
        _arguments: Vec<Expression>,
    ) -> Result<Expression, ReportEntry> {
        Err(ReportEntry::new(
            "call-not-expressible",
            None,
            format!(
                "the uninterpreted function `{name}` has no counterpart in the .bnet format, \
                 which knows only all, any, maj, sumgt and sumlt"
            ),
        ))
    }
}

/// The condition under which a Boolean update function selects level 1 (the first matching term
/// wins, or the default when no term matches).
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
        alternatives.push(Condition::Not(Box::new(Condition::Or(earlier))));
    }
    Condition::Or(alternatives)
}

/// Reads a parsed `.bnet` model into the common model.
///
/// A probabilistic network is the error `probabilistic-model` (or `repeated-target`): the common
/// model holds one Boolean function per variable and cannot carry a probability. Otherwise every
/// target becomes a Boolean variable with its rule's function, and a name a function references
/// but no rule targets becomes an input.
///
/// ```
/// use biodivine_lib_io_bnet::BnetModel;
/// use biodivine_lib_io_logical::bnet;
///
/// let model = BnetModel::parse("targets, factors\nGene1, !Gene2 | Gene3\nGene2, Gene3\nGene3, 0\n")
///     .expect("valid")
///     .into_value();
/// let conversion = bnet::to_logical(&model).expect("a deterministic model converts");
/// assert_eq!(conversion.value().variables().len(), 3);
/// ```
pub fn to_logical(model: &bnet::BnetModel) -> Result<Conversion<LogicalModel>, ConversionError> {
    let mut report: Vec<ReportEntry> = Vec::new();
    let mut errors: Vec<ReportEntry> = Vec::new();
    let mut logical = LogicalModel::new();

    // A probabilistic network has no counterpart: a probability, or a target with several rules.
    if model.rules().any(|rule| rule.probability().is_some()) {
        errors.push(ReportEntry::new(
            "probabilistic-model",
            None,
            "the .bnet model carries probabilities; the common model holds one Boolean function \
             per variable and cannot represent them",
        ));
    }
    let mut seen_targets: HashSet<String> = HashSet::new();
    let mut repeated: Vec<String> = Vec::new();
    for rule in model.rules() {
        if !seen_targets.insert(rule.target().as_str().to_owned()) {
            repeated.push(rule.target().as_str().to_owned());
        }
    }
    if !repeated.is_empty() {
        errors.push(ReportEntry::new(
            "repeated-target",
            None,
            format!(
                "the .bnet model gives several rules to the same target ({}); the common model \
                 holds one function per variable",
                repeated.join(", ")
            ),
        ));
    }
    if !errors.is_empty() {
        return Err(ConversionError::new(errors).expect("errors are not empty"));
    }

    // The variables: the rule targets, in the order of the file — a .bnet file defines its
    // variables by its rules, and the common model keeps the order of its source — then the
    // names that appear only inside functions (a referenced-only name is an input), in the
    // order of their first appearance.
    let mut ordered: Vec<VariableName> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for rule in model.rules() {
        if seen.insert(rule.target().as_str().to_owned())
            && let Ok(identifier) = VariableName::new(rule.target().as_str())
        {
            ordered.push(identifier);
        }
    }
    for rule in model.rules() {
        for name in collect_identifiers(rule.function()) {
            if seen.insert(name.clone())
                && let Ok(identifier) = VariableName::new(name)
            {
                ordered.push(identifier);
            }
        }
    }
    for identifier in &ordered {
        if let Err(error) = logical.add_variable(Variable::new(identifier.clone())) {
            errors.push(ReportEntry::new("invalid-name", None, error.to_string()));
        }
    }

    // One function per target.
    for rule in model.rules() {
        let mut handler = BnetToLogical {
            target: VariableName::new(rule.target().as_str()).ok(),
            report: Vec::new(),
        };
        let (condition, mut function_errors) = walk(rule.function(), &mut handler);
        errors.append(&mut function_errors);
        report.append(&mut handler.report);
        let update = UpdateFunction::Specified {
            terms: vec![Term::new(Level::new(1), condition)],
            default_level: Level::new(0),
        };
        if let Ok(target) = VariableName::new(rule.target().as_str())
            && let Err(error) = logical.set_update_function(&target, update)
        {
            errors.push(ReportEntry::new("invalid-name", None, error.to_string()));
        }
    }

    for comment in model.comments() {
        report.push(ReportEntry::new(
            "comments-dropped",
            None,
            format!("the comment `# {comment}` is not part of the common model"),
        ));
    }

    if !errors.is_empty() {
        return Err(ConversionError::new(errors).expect("errors are not empty"));
    }
    Ok(Conversion::new(logical, ConversionReport::new(report)))
}

/// Writes a common model as a `.bnet` model.
///
/// Every variable gets a rule, so an input that nothing references is still written, as the
/// identity function `x, x`. A level above `1` is the error `multi-level-variable` —
/// unless the options ask for a change of dynamics with
/// [`Dynamics::Allow`](crate::Dynamics::Allow), which applies the multi-valued-to-Boolean
/// encoding: every multi-valued variable becomes one Boolean variable per level, whose joint
/// state moves the variable **one level at a time** (see
/// [`LogicalModel::boolean_encoding`](crate::LogicalModel::boolean_encoding)); the report says
/// so, per encoded variable. Names the format cannot write are refused unless the options allow
/// renaming, which rewrites them injectively. Probabilities are never
/// written.
///
/// ```
/// use biodivine_lib_io_logical::{
///     ConversionOptions, LogicalModel, Variable, VariableName, bnet,
/// };
///
/// let a = VariableName::new("a").unwrap();
/// let x = VariableName::new("x").unwrap();
/// let mut model = LogicalModel::new();
/// model.add_variable(Variable::new(a.clone())).unwrap();
/// model.add_variable(Variable::new(x.clone())).unwrap();
/// let conversion = bnet::from_logical(&model, &ConversionOptions::default()).expect("converts");
/// // `a` is an input nothing references; it is still written, as the identity.
/// assert_eq!(
///     conversion.value().to_string(),
///     "targets, factors\na, a\nx, x\n"
/// );
/// ```
pub fn from_logical(
    model: &LogicalModel,
    options: &ConversionOptions,
) -> Result<Conversion<bnet::BnetModel>, ConversionError> {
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
                            "the name `{}` cannot be written in the .bnet format; enable renaming \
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

    // The .bnet format has no regulation syntax, so every regulation is dropped; each is
    // reported, because the common model holds them and nothing may be lost silently.
    for regulation in working.regulations() {
        report.push(ReportEntry::new(
            "regulation-not-expressible",
            Some(regulation.target().clone()),
            "the .bnet format has no regulations; the regulation is dropped",
        ));
    }

    // Inputs become identity functions, so that every variable gets a rule and an input nothing
    // references is still written, so no variable is lost.
    let mut with_identities = working.clone();
    with_identities.turn_inputs_into_identities();

    let mut output = bnet::BnetModel::new();
    for variable in with_identities.variables() {
        let name = variable.identifier();

        // Variable metadata the format cannot write.
        if variable.initial_level().is_some() {
            report.push(ReportEntry::new(
                "initial-level-dropped",
                Some(name.clone()),
                "the .bnet format has no initial level; it is dropped",
            ));
        }
        if variable.position().is_some() {
            report.push(ReportEntry::new(
                "position-dropped",
                Some(name.clone()),
                "the .bnet format has no variable position; it is dropped",
            ));
        }
        if variable.display_name().is_some() {
            report.push(ReportEntry::new(
                "display-name-dropped",
                Some(name.clone()),
                "the .bnet format has no display name; it is dropped",
            ));
        }
        if !variable.annotations().qualifiers().is_empty()
            || !variable.annotations().notes().is_empty()
        {
            report.push(ReportEntry::new(
                "variable-annotations-dropped",
                Some(name.clone()),
                "the common model's per-variable annotations have no .bnet counterpart; they are \
                 dropped",
            ));
        }

        let condition = match variable.update_function() {
            UpdateFunction::Unknown => {
                // After `turn_inputs_into_identities` the only variables left without a function
                // are partially specified ones — something regulates them but the model gives no
                // update — and a `.bnet` file needs one rule per variable, so dropping it would
                // change which variables exist.
                errors.push(ReportEntry::new(
                    "update-function-missing",
                    Some(name.clone()),
                    "the variable has no update function; the .bnet format needs one rule per \
                     variable",
                ));
                continue;
            }
            UpdateFunction::Specified {
                terms,
                default_level,
            } => selects_level_one(terms, *default_level),
        };
        let mut builder = BnetBuilder;
        let (expression, build_errors) = build_condition(&condition, &mut builder);
        errors.extend(build_errors);

        let target = match bnet::VariableName::new(name.as_str()) {
            Ok(target) => target,
            Err(error) => {
                errors.push(ReportEntry::new("invalid-name", None, error.to_string()));
                continue;
            }
        };
        if let Err(error) = output.add_rule(target, expression, None) {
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
            "the variable `{name}` is not Boolean; a .bnet format variable has the levels 0 and \
             1 only"
        ),
    )
}
