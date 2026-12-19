//! Conversion between the BooleanNet text format and the common [`LogicalModel`].
//!
//! A BooleanNet file holds update rules `name* = expression` with the keyword operators `not`,
//! `and` and `or`, the reserved names `True`, `False` and `Random`, optional rank labels (`5: A*
//! = B`), initial-value statements (`A = B = True`) and `#` comments. Names may contain `+` and
//! `-` (as in `Ca2+c`), which the format keeps as written.
//!
//! # What the conversion does
//!
//! [`to_logical`] reads a parsed `BooleannetModel` into the common model. Every target becomes
//! a Boolean variable with its rule's function; the format writes an input as the identity `x* =
//! x`, which reads back as the identity function (the explicit [`turn_identities_into_inputs`](crate::LogicalModel::turn_identities_into_inputs)
//! turns such functions into inputs). `True` and `False` inside a function are the constants; an
//! initial value `True`/`False` becomes the variable's initial level. Ranks order the update and
//! have no place in the common model, so they are dropped and reported, and so is a `Random`
//! initial value, which has no level.
//!
//! [`from_logical`] writes a common model back as a `BooleannetModel`. Every variable gets a
//! rule, so an input that nothing references is still written, as the identity `x* = x`; dropping
//! such an input would lose a variable of the model. An initial level becomes an initial-value
//! statement. Names the format cannot write are
//! refused by default and rewritten injectively under [`Renaming::Allow`];
//! a name with a `+` is valid here and kept as written, which is what keeps the original name
//! alive for the formats that cannot write it.
//!
//! # Codes
//!
//! Report entries and errors produced here, in kebab-case:
//!
//! - `multi-level-variable` — a level above `1`, which a Boolean format cannot express (an
//!   error), unless the options allow a dynamics change, which applies the multi-valued-to-
//!   Boolean encoding instead.
//! - `boolean-encoding` — a multi-valued variable replaced by one Boolean variable per level,
//!   under [`Dynamics::Allow`](crate::Dynamics::Allow); the encoding moves one level at a time
//!   (a report entry).
//! - `regulation-dropped` — a regulation dropped because the Boolean encoding replaced its
//!   endpoints with Boolean bits (a report entry).
//! - `update-function-missing` — a variable the model leaves without an update function while
//!   something regulates it; BooleanNet needs one rule per variable (an error).
//! - `undefined-constant` — `Random` inside a function, which has no Boolean value (an error).
//! - `comparison-not-boolean` — a comparison that is not a Boolean function of the variable (an
//!   error).
//! - `call-not-expressible` — an uninterpreted function call, which BooleanNet has no place for
//!   (an error).
//! - `initial-value-random-dropped` — a `Random` initial value, which has no level (a report
//!   entry).
//! - `regulation-not-expressible` — a regulation, which the format has no syntax for (a report
//!   entry).
//! - `rank-dropped` — a rule's rank label, which the common model does not hold (a report entry).
//! - `comments-dropped` — a comment (a report entry).
//! - `initial-level-dropped`, `position-dropped`, `display-name-dropped`,
//!   `variable-annotations-dropped` — variable metadata the format cannot write (report entries).
//! - `renamed` — a name rewritten injectively (report entry).
//! - `invalid-name` — a name the format cannot express, refused because renaming is off (error).

use biodivine_lib_io_booleannet as booleannet;
use biodivine_lib_io_core::{Expression, Span};

use crate::condition::{ComparisonOperator, Condition};
use crate::conversion::{Conversion, ConversionOptions, ConversionReport, Renaming, ReportEntry};
use crate::error::ConversionError;
use crate::expression_walk::{ConditionBuilder, NodeHandler, build_condition, walk};
use crate::logical_model::LogicalModel;
use crate::name::{Level, VariableName};
use crate::update::{Term, UpdateFunction};
use crate::variable::Variable;

/// The reserved words of the format, which are never variable names.
const RESERVED: [&str; 6] = ["and", "or", "not", "True", "False", "Random"];

/// Whether `text` is a name the BooleanNet format accepts: it starts with a letter, `_`, `+` or
/// `-`, its other characters are letters, digits, `_`, `+` or `-`, and it is not a reserved word.
/// This mirrors the format's own grammar.
fn is_valid_name(text: &str) -> bool {
    let mut chars = text.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_' || first == '+' || first == '-') {
        return false;
    }
    if !chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '+' || c == '-') {
        return false;
    }
    !RESERVED.contains(&text)
}

/// The first replacement candidate for a name the format cannot write: every character outside
/// the grammar becomes `_`, and the result is made to start with a letter, `_`, `+` or `-` and not
/// to be a reserved word.
fn propose_name(text: &str) -> String {
    let mut cleaned: String = text
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '+' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty()
        || cleaned.chars().next().is_some_and(|c| c.is_ascii_digit())
        || RESERVED.contains(&cleaned.as_str())
    {
        cleaned.insert(0, '_');
    }
    cleaned
}

/// Reads a BooleanNet function into a [`Condition`].
///
/// The identifiers `True` and `False` are the constants; `Random` has no Boolean value and is an
/// error. Every other identifier is a variable. The operators are the words `not`, `and` and `or`.
struct BooleannetToLogical {
    target: Option<VariableName>,
}

impl NodeHandler for BooleannetToLogical {
    fn identifier(&mut self, name: &str) -> Result<Condition, ReportEntry> {
        match name {
            "True" => Ok(Condition::True),
            "False" => Ok(Condition::False),
            "Random" => Err(ReportEntry::new(
                "undefined-constant",
                self.target.clone(),
                "`Random` has no Boolean value; it only makes sense as an initial value",
            )),
            _ => Ok(Condition::comparison(
                VariableName::new(name)
                    .map_err(|error| ReportEntry::new("invalid-name", None, error.to_string()))?,
                ComparisonOperator::GreaterOrEqual,
                Level::new(1),
            )),
        }
    }

    fn literal(&mut self, text: &str) -> Result<Condition, ReportEntry> {
        match text {
            "0" => Ok(Condition::False),
            "1" => Ok(Condition::True),
            other => Err(ReportEntry::new(
                "comparison-not-boolean",
                self.target.clone(),
                format!("the number `{other}` is not a Boolean constant of the format"),
            )),
        }
    }

    fn prefix(&mut self, operator: &str, operand: Condition) -> Result<Condition, ReportEntry> {
        if operator == "not" {
            Ok(!operand)
        } else {
            Err(ReportEntry::new(
                "comparison-not-boolean",
                self.target.clone(),
                format!("the BooleanNet prefix operator `{operator}` is not understood"),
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
            "and" => Ok(Condition::And(vec![left, right])),
            "or" => Ok(Condition::Or(vec![left, right])),
            other => Err(ReportEntry::new(
                "comparison-not-boolean",
                self.target.clone(),
                format!("the BooleanNet infix operator `{other}` is not understood"),
            )),
        }
    }

    fn call(&mut self, name: &str, _arguments: Vec<Condition>) -> Result<Condition, ReportEntry> {
        Err(ReportEntry::new(
            "call-not-expressible",
            self.target.clone(),
            format!("the function call `{name}` has no counterpart in BooleanNet"),
        ))
    }
}

/// Writes a [`Condition`] back as a BooleanNet function.
///
/// The constants are the reserved names `True` and `False`; a comparison of a Boolean variable is
/// `False`, `True`, the variable or its negation, whichever it is. The operators are the words
/// `not`, `and` and `or`. An uninterpreted call has no BooleanNet counterpart.
struct BooleannetBuilder;

impl BooleannetBuilder {
    fn identifier(&self, name: &str) -> Expression {
        Expression::identifier(name, Span::new(0, name.len()))
    }

    fn fold(&self, parts: Vec<Expression>, operator: &str) -> Expression {
        // `and` and `or` are left-associative in the format; a left-nested chain prints without
        // parentheses.
        let mut iter = parts.into_iter();
        let mut result = iter.next().unwrap_or_else(|| self.identifier("False"));
        for part in iter {
            result = Expression::infix(result, operator, part);
        }
        result
    }
}

impl ConditionBuilder for BooleannetBuilder {
    fn build_true(&mut self) -> Result<Expression, ReportEntry> {
        Ok(self.identifier("True"))
    }

    fn build_false(&mut self) -> Result<Expression, ReportEntry> {
        Ok(self.identifier("False"))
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
            (true, false) => Expression::prefix("not", self.identifier(&name)),
        })
    }

    fn build_not(&mut self, operand: Expression) -> Result<Expression, ReportEntry> {
        Ok(Expression::prefix("not", operand))
    }

    fn build_and(&mut self, parts: Vec<Expression>) -> Result<Expression, ReportEntry> {
        Ok(self.fold(parts, "and"))
    }

    fn build_or(&mut self, parts: Vec<Expression>) -> Result<Expression, ReportEntry> {
        Ok(self.fold(parts, "or"))
    }

    fn build_call(
        &mut self,
        name: &str,
        _arguments: Vec<Expression>,
    ) -> Result<Expression, ReportEntry> {
        Err(ReportEntry::new(
            "call-not-expressible",
            None,
            format!("the uninterpreted function `{name}` has no counterpart in BooleanNet"),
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

/// Reads a parsed BooleanNet model into the common model.
///
/// Every target becomes a Boolean variable with its rule's function; `True` and `False` are the
/// constants and an initial value becomes the variable's initial level. A rank label or a `Random`
/// initial value has no place in the common model and is dropped and reported.
///
/// ```
/// use biodivine_lib_io_booleannet::BooleannetModel;
/// use biodivine_lib_io_logical::booleannet;
///
/// let model = BooleannetModel::parse("A* = not B\nB* = A and C\nC* = False\n")
///     .expect("valid")
///     .into_value();
/// let conversion = booleannet::to_logical(&model).expect("a Boolean model converts");
/// assert_eq!(conversion.value().variables().len(), 3);
/// ```
pub fn to_logical(
    model: &booleannet::BooleannetModel,
) -> Result<Conversion<LogicalModel>, ConversionError> {
    let mut report: Vec<ReportEntry> = Vec::new();
    let mut errors: Vec<ReportEntry> = Vec::new();
    let mut logical = LogicalModel::new();

    for name in model.variables() {
        match VariableName::new(name.as_str()) {
            Ok(identifier) => {
                if let Err(error) = logical.add_variable(Variable::new(identifier)) {
                    errors.push(ReportEntry::new("invalid-name", None, error.to_string()));
                }
            }
            Err(error) => errors.push(ReportEntry::new("invalid-name", None, error.to_string())),
        }
    }

    for rule in model.rules() {
        let mut handler = BooleannetToLogical {
            target: VariableName::new(rule.target().as_str()).ok(),
        };
        let (condition, mut function_errors) = walk(rule.function(), &mut handler);
        errors.append(&mut function_errors);
        let update = UpdateFunction::Specified {
            terms: vec![Term::new(Level::new(1), condition)],
            default_level: Level::new(0),
        };
        if let Ok(target) = VariableName::new(rule.target().as_str())
            && let Err(error) = logical.set_update_function(&target, update)
        {
            errors.push(ReportEntry::new("invalid-name", None, error.to_string()));
        }
        if rule.rank().is_some() {
            report.push(ReportEntry::new(
                "rank-dropped",
                VariableName::new(rule.target().as_str()).ok(),
                "the common model does not hold the rank of a BooleanNet rule; it is dropped",
            ));
        }
    }

    for (name, value) in model.initial_values() {
        let target = match VariableName::new(name.as_str()) {
            Ok(target) => target,
            Err(error) => {
                errors.push(ReportEntry::new("invalid-name", None, error.to_string()));
                continue;
            }
        };
        let level = match value {
            booleannet::InitialValue::True => Level::new(1),
            booleannet::InitialValue::False => Level::new(0),
            booleannet::InitialValue::Random => {
                report.push(ReportEntry::new(
                    "initial-value-random-dropped",
                    Some(target.clone()),
                    "a `Random` initial value has no level; it is dropped",
                ));
                continue;
            }
        };
        if let Some(variable) = logical.find_variable_mut(&target)
            && let Err(error) = variable.set_initial_level(level)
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

/// Writes a common model as a BooleanNet model.
///
/// Every variable gets a rule, so an input that nothing references is still written, as the
/// identity `x* = x`. An initial level becomes an initial-value statement. A level
/// above `1` is the error `multi-level-variable` — unless the options ask for a change of
/// dynamics with [`Dynamics::Allow`](crate::Dynamics::Allow), which applies the
/// multi-valued-to-Boolean encoding: every multi-valued variable becomes one Boolean variable
/// per level, whose joint state moves the variable **one level at a time** (see
/// [`LogicalModel::boolean_encoding`](crate::LogicalModel::boolean_encoding)); the report says
/// so, per encoded variable. Names the format cannot write are refused unless the options allow
/// renaming.
///
/// ```
/// use biodivine_lib_io_logical::{
///     ConversionOptions, LogicalModel, Variable, VariableName, booleannet,
/// };
///
/// let a = VariableName::new("a").unwrap();
/// let x = VariableName::new("x").unwrap();
/// let mut model = LogicalModel::new();
/// model.add_variable(Variable::new(a.clone())).unwrap();
/// model.add_variable(Variable::new(x.clone())).unwrap();
/// let conversion = booleannet::from_logical(&model, &ConversionOptions::default())
///     .expect("converts");
/// // `a` is an input nothing references; it is still written, as the identity.
/// assert_eq!(conversion.value().to_string(), "a* = a\nx* = x\n");
/// ```
pub fn from_logical(
    model: &LogicalModel,
    options: &ConversionOptions,
) -> Result<Conversion<booleannet::BooleannetModel>, ConversionError> {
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
                            "the name `{}` cannot be written in BooleanNet; enable renaming to \
                             rewrite it",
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

    // BooleanNet has no regulation syntax, so every regulation is dropped; each is reported,
    // because the common model holds them and nothing may be lost silently.
    for regulation in working.regulations() {
        report.push(ReportEntry::new(
            "regulation-not-expressible",
            Some(regulation.target().clone()),
            "the BooleanNet format has no regulations; the regulation is dropped",
        ));
    }

    // Inputs become identity functions, so that every variable gets a rule and an input nothing
    // references is still written, so no variable is lost.
    let mut with_identities = working.clone();
    with_identities.turn_inputs_into_identities();

    let mut output = booleannet::BooleannetModel::new();
    for variable in with_identities.variables() {
        let name = variable.identifier();

        // Variable metadata the format cannot write.
        if variable.position().is_some() {
            report.push(ReportEntry::new(
                "position-dropped",
                Some(name.clone()),
                "BooleanNet has no variable position; it is dropped",
            ));
        }
        if variable.display_name().is_some() {
            report.push(ReportEntry::new(
                "display-name-dropped",
                Some(name.clone()),
                "BooleanNet has no display name; it is dropped",
            ));
        }
        if !variable.annotations().qualifiers().is_empty()
            || !variable.annotations().notes().is_empty()
        {
            report.push(ReportEntry::new(
                "variable-annotations-dropped",
                Some(name.clone()),
                "the common model's per-variable annotations have no BooleanNet counterpart; they \
                 are dropped",
            ));
        }

        let condition = match variable.update_function() {
            UpdateFunction::Unknown => {
                // The only variables left without a function after `turn_inputs_into_identities`
                // are partially specified ones, and BooleanNet needs one rule per variable.
                errors.push(ReportEntry::new(
                    "update-function-missing",
                    Some(name.clone()),
                    "the variable has no update function; BooleanNet needs one rule per variable",
                ));
                continue;
            }
            UpdateFunction::Specified {
                terms,
                default_level,
            } => selects_level_one(terms, *default_level),
        };
        let mut builder = BooleannetBuilder;
        let (expression, build_errors) = build_condition(&condition, &mut builder);
        errors.extend(build_errors);

        let target = match name.as_str().parse::<booleannet::VariableName>() {
            Ok(target) => target,
            Err(error) => {
                errors.push(ReportEntry::new("invalid-name", None, error.to_string()));
                continue;
            }
        };
        output.add_rule(target.clone(), expression, None);

        // An initial level becomes an initial-value statement.
        if let Some(initial) = variable.initial_level() {
            let value = if initial == Level::new(0) {
                booleannet::InitialValue::False
            } else {
                booleannet::InitialValue::True
            };
            output.add_initial_value(target, value);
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
            "the variable `{name}` is not Boolean; a BooleanNet variable has the levels 0 and 1 \
             only"
        ),
    )
}
