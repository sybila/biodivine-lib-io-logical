//! Helpers for the formats with multi-valued variables. Their update functions are lists of levels
//! with conditions, and the conditions contain comparisons such as `x >= 2`.

use crate::conversion::boolean::{Expansion, TooLarge, turn_constants_into_inputs};
use crate::conversion::log::{Log, count_items};
use crate::logical_model::declarations::Declarations;
use crate::logical_model::disjoint_terms::make_disjoint;
use crate::{
    ComparisonOperator, Condition, Level, LevelExpression, LogicalModel, Regulation, Term,
    UpdateFunction, Variable, VariableName,
};
use biodivine_lib_io_core::Expression;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::ops::RangeInclusive;

/// Translates expressions to conditions.
///
/// - A comparison is an [`Expression::Infix`] with an identifier and a level. An identifier alone
///   means that the level is at least 1.
/// - A literal is a constant. It is false when it is `FALSE` or the number 0.
pub(crate) struct Reader<'a> {
    /// The variable that an identifier means.
    pub(crate) variable: &'a dyn Fn(&str) -> VariableName,
    pub(crate) expansion: &'a mut Expansion,
    /// Whether an expression had operators that the common model does not have.
    pub(crate) is_changed: bool,
}

impl Reader<'_> {
    /// This is recursive, so the parts that need more memory are in separate functions.
    pub(crate) fn read(&mut self, expression: &Expression) -> Result<Condition, TooLarge> {
        match expression {
            Expression::Identifier { name, .. } => {
                Ok(Condition::at_least(&(self.variable)(name), Level::ONE))
            }
            Expression::Literal { text, .. } => Ok(read_constant(text)),
            Expression::Prefix { operand, .. } => Ok(!self.read(operand)?),
            Expression::Nary { operator, operands } => self.read_nary(operator, operands),
            Expression::Infix {
                left,
                operator,
                right,
            } => self.read_infix(left, operator, right),
            Expression::Call { .. } | Expression::Conditional { .. } => {
                unreachable!("the formats have no such expressions")
            }
        }
    }

    fn read_nary(
        &mut self,
        operator: &str,
        operands: &[Expression],
    ) -> Result<Condition, TooLarge> {
        let mut parts = Vec::with_capacity(operands.len());
        for operand in operands {
            parts.push(self.read(operand)?);
        }
        Ok(if operator == "&" {
            Condition::and(join_limits(parts))
        } else {
            Condition::or(parts)
        })
    }

    fn read_infix(
        &mut self,
        left: &Expression,
        operator: &str,
        right: &Expression,
    ) -> Result<Condition, TooLarge> {
        if operator == "^" {
            self.is_changed = true;
            let left = self.read(left)?;
            let right = self.read(right)?;
            return self.expansion.exclusive_or(left, right);
        }
        let (Expression::Identifier { name, .. }, Expression::Literal { text, .. }) = (left, right)
        else {
            unreachable!("the formats compare only variables with levels")
        };
        let level = Level::new(text.parse().expect("the formats check the levels"));
        let compare = |operator| Condition::comparison((self.variable)(name), operator, level);
        Ok(match operator {
            "<" => compare(ComparisonOperator::Less),
            "<=" => compare(ComparisonOperator::LessOrEqual),
            ">=" => compare(ComparisonOperator::GreaterOrEqual),
            ">" => compare(ComparisonOperator::Greater),
            "!=" => !compare(ComparisonOperator::Equal),
            _ => compare(ComparisonOperator::Equal),
        })
    }
}

/// Writes `x >= 2 & x <= 2` as `x = 2`. GINsim models have such conditions for edges that are active
/// at one level.
fn join_limits(parts: Vec<Condition>) -> Vec<Condition> {
    use ComparisonOperator::{Equal, GreaterOrEqual, LessOrEqual};
    let mut result: Vec<Condition> = Vec::with_capacity(parts.len());
    for part in parts {
        if let Condition::Comparison {
            expression,
            operator: LessOrEqual,
            level,
        } = &part
            && let Some(last) = result.last_mut()
            && *last == Condition::comparison(expression.clone(), GreaterOrEqual, *level)
        {
            *last = Condition::comparison(expression.clone(), Equal, *level);
        } else {
            result.push(part);
        }
    }
    result
}

fn read_constant(text: &str) -> Condition {
    if text == "FALSE" || text.parse() == Ok(0) {
        Condition::False
    } else {
        Condition::True
    }
}

/// Sets the maximum level of a variable. It is higher than `maximum` when the variable has a higher
/// `initial` level, or when its update function selects a higher level. Files with this mistake
/// exist, and the levels that they use are more reliable than the maximum.
pub(crate) fn set_levels(
    variable: &mut Variable,
    maximum: u32,
    initial: Option<u32>,
    function: Option<UpdateFunction>,
    log: &mut Log,
) {
    let maximum = Level::new(maximum);
    let initial = initial.map(Level::new);
    let selected = function.as_ref().map(UpdateFunction::highest_level);
    let highest = maximum.max(initial.max(selected).unwrap_or_default());
    if let Err(error) = variable.set_max_level(highest) {
        log.error("too-many-levels", Some(variable.name()), error.to_string());
        return;
    }
    if highest > maximum {
        let message = format!(
            "the variable uses the level {highest}, so its maximum level is {highest} instead of \
             {maximum}"
        );
        log.report("maximum-level-raised", Some(variable.name()), message);
    }
    variable
        .set_initial_level(initial)
        .and_then(|()| variable.set_update_function(function))
        .expect("the maximum level is high enough");
}

/// The levels from 0 to `maximum` for which a comparison holds, if there are any.
pub(crate) fn selected_levels(
    operator: ComparisonOperator,
    level: Level,
    maximum: Level,
) -> Option<RangeInclusive<u32>> {
    let (first, above) = operator.range(level);
    let last = match above {
        Some(above) => maximum.value().min(above.value().checked_sub(1)?),
        None => maximum.value(),
    };
    (first <= maximum).then(|| first.value()..=last)
}

/// The maximum level of each variable.
pub(crate) fn max_levels(model: &LogicalModel) -> HashMap<VariableName, Level> {
    let variables = model.variables().iter();
    variables
        .map(|it| (it.name().clone(), it.max_level()))
        .collect()
}

/// Changes the update functions for a format that has the default level 0, and prefers higher levels
/// to lower ones. The behavior stays the same.
///
/// - Another default level becomes the level of an additional last term.
/// - Constants are only used as the condition of a whole term. Terms that never hold, and terms with
///   the level 0, are removed.
/// - The terms of a function for which `is_ambiguous` holds are changed so that at most one of them
///   holds in each state.
/// - The terms are sorted from the highest level to the lowest one.
pub(crate) fn normalize_functions(
    model: &mut LogicalModel,
    is_ambiguous: fn(&[Term]) -> bool,
    expansion: &mut Expansion,
    log: &mut Log,
) {
    let max_levels = max_levels(model);
    for variable in &mut model.variables {
        let Some(function) = variable.update_function() else {
            continue;
        };
        let mut terms = simplify_terms(function, &max_levels);
        if is_ambiguous(&terms) {
            terms = merge_neighbors(&terms);
        }
        set_terms(variable, terms);
    }

    let declarations = Declarations::new(model);
    let mut changed = Vec::new();
    for (index, variable) in model.variables().iter().enumerate() {
        let Some(function) = variable.update_function() else {
            continue;
        };
        let mut terms = function.terms().to_vec();
        if is_ambiguous(&terms) {
            match make_disjoint(
                function,
                &declarations,
                LogicalModel::DEFAULT_ANALYSIS_LIMIT,
                expansion.remaining(),
            ) {
                Ok(Some(disjoint)) => terms = disjoint.terms().to_vec(),
                Ok(None) => {
                    let message = "the update function has too many terms with large conditions";
                    log.error(TooLarge::CODE, Some(variable.name()), message);
                    continue;
                }
                Err(_) => return log.cancelled(),
            }
        }
        // At most one term holds, or the constant is the last term. In the first case, the other terms
        // never hold, although the changes above did not find that.
        if is_ambiguous(function.terms())
            && let Some(constant) = terms
                .iter()
                .position(|it| *it.condition() == Condition::True)
        {
            terms = vec![terms.swap_remove(constant)];
        }
        // The level 0 is selected anyway when no other term holds.
        let is_used = |it: &Term| it.level() > Level::ZERO && *it.condition() != Condition::False;
        terms.retain(is_used);
        terms.sort_by_key(|term| std::cmp::Reverse(term.level()));
        changed.push((index, terms));
    }
    for (index, terms) in changed {
        set_terms(&mut model.variables[index], terms);
    }
}

fn set_terms(variable: &mut Variable, terms: Vec<Term>) {
    variable
        .set_update_function(Some(UpdateFunction::new(terms, Level::ZERO)))
        .expect("the function selects the same levels as before");
}

/// Removes comparisons that hold always or never, and the terms after the first one that always
/// holds. The default level becomes a term.
fn simplify_terms(
    function: &UpdateFunction,
    max_levels: &HashMap<VariableName, Level>,
) -> Vec<Term> {
    let simplify = |expression: &LevelExpression, operator, level| {
        let LevelExpression::Variable(variable) = expression else {
            // The formats do not have functions, so this is an error later.
            return Condition::comparison(expression.clone(), operator, level);
        };
        let maximum = max_levels[variable];
        match selected_levels(operator, level, maximum) {
            None => Condition::False,
            Some(levels) if levels == (0..=maximum.value()) => Condition::True,
            Some(_) => Condition::comparison(variable.clone(), operator, level),
        }
    };
    let mut result = Vec::new();
    let default = Term::new(function.default_level(), Condition::True);
    let is_needed = default.level() > Level::ZERO;
    for term in function.terms().iter().chain(is_needed.then_some(&default)) {
        let condition = term.condition().simplify_levels();
        let condition = condition.map_comparisons(&simplify);
        let is_last = condition == Condition::True;
        if condition != Condition::False {
            result.push(Term::new(term.level(), condition));
        }
        if is_last {
            break;
        }
    }
    result
}

/// Merges terms that are next to each other and have the same level.
pub(crate) fn merge_neighbors(terms: &[Term]) -> Vec<Term> {
    let groups = terms.chunk_by(|a, b| a.level() == b.level());
    let merge = |group: &[Term]| {
        let conditions = group.iter().map(|term| term.condition().clone());
        Term::new(group[0].level(), Condition::or(conditions))
    };
    groups.map(merge).collect()
}

/// Finds the inputs, for formats that have their own form for them. Unknown constants become inputs.
///
/// The functions of the inputs are removed, and so are their regulations by themselves. An input that
/// has other regulations is not included, because the format could not express them.
pub(crate) fn remove_input_functions(
    model: &mut LogicalModel,
    log: &mut Log,
) -> HashSet<VariableName> {
    turn_constants_into_inputs(model, log);
    let by_others = model.regulations().iter();
    let by_others = by_others.filter(|it| it.source() != it.target());
    let regulated: HashSet<&VariableName> = by_others.map(Regulation::target).collect();
    let is_input = |it: &&Variable| {
        !regulated.contains(it.name()) && it.update_function() == Some(&it.identity())
    };
    let inputs = model.variables().iter().filter(is_input);
    let inputs: HashSet<VariableName> = inputs.map(|it| it.name().clone()).collect();
    for variable in &mut model.variables {
        if inputs.contains(variable.name()) {
            variable
                .set_update_function(None)
                .expect("a missing function is always valid");
        }
    }
    let mut dropped = 0;
    model.regulations.retain(|it| {
        let is_kept = !inputs.contains(it.target());
        if !is_kept {
            dropped += count_items(it.annotations());
        }
        is_kept
    });
    log.dropped("annotations-dropped", dropped, "annotation");
    inputs
}

pub(crate) type Comparison<'a> = (&'a VariableName, ComparisonOperator, Level);

/// Finds all comparisons of variables with levels.
pub(crate) fn find_comparisons<'a>(condition: &'a Condition, found: &mut Vec<Comparison<'a>>) {
    if let Condition::Comparison {
        expression: LevelExpression::Variable(variable),
        operator,
        level,
    } = condition
    {
        found.push((variable, *operator, *level));
    }
    for child in condition.children() {
        find_comparisons(child, found);
    }
}

/// The levels of each regulator at which the conditions of the update function can change their value.
/// A regulator is not included when there is no such level.
pub(crate) fn find_starts<'a>(
    variable: &'a Variable,
    max_levels: &HashMap<VariableName, Level>,
) -> HashMap<&'a VariableName, BTreeSet<u32>> {
    let mut comparisons = Vec::new();
    for term in variable
        .update_function()
        .into_iter()
        .flat_map(|it| it.terms())
    {
        find_comparisons(term.condition(), &mut comparisons);
    }
    let mut result: HashMap<_, BTreeSet<u32>> = HashMap::new();
    for (source, operator, level) in comparisons {
        let maximum = max_levels[source];
        if let Some(levels) = selected_levels(operator, level, maximum) {
            let (first, last) = levels.into_inner();
            let starts = [first, last + 1].into_iter();
            for start in starts.filter(|it| (1..=maximum.value()).contains(it)) {
                result.entry(source).or_default().insert(start);
            }
        }
    }
    result
}
