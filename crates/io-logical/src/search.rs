//! Decides whether several conditions can hold in the same state.

use crate::{Condition, Level, LevelExpression, LogicalModel, VariableName};
use cancel_this::{Cancellable, is_cancelled};
use std::cell::Cell;
use std::collections::{BTreeMap, HashMap};

/// The search stops after it evaluates this many conditions, where each part of a condition also
/// counts. This takes less than a second. Real update functions need much less, because most
/// conditions are decided by a few variables.
const MAX_EVALUATIONS: usize = 1 << 26;

/// All searches in one model together evaluate at most this many conditions. A function with many
/// terms needs a search for each pair of them.
const MAX_TOTAL_EVALUATIONS: usize = 1 << 27;

/// The search stops when it has to fix the levels of more variables and functions at once. It is
/// recursive, so this also limits the size of the stack.
/// The search stops when it has to fix the levels of more variables and functions at once. It is
/// recursive, so this also limits the size of the stack.
const MAX_VARIABLES: usize = 500;

/// The levels of variables that make a condition true, whatever the levels of the others are.
pub(crate) type State = Vec<(VariableName, Level)>;

/// The result of a search.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Satisfiability {
    /// All conditions hold in this state.
    Satisfiable(State),
    /// There is no state in which all conditions hold.
    Unsatisfiable,
    /// The result depends on an uninterpreted function, or on something that does not exist. The
    /// conditions can hold in the same state, but only for some of the possible functions.
    NotDecidable,
    /// The search was stopped by its limits.
    TooLarge,
}

/// The value of a condition when the levels of some variables are known.
#[derive(Clone, Copy)]
enum Value<'a> {
    Known(bool),
    /// The value can depend on the level of this variable.
    Open(&'a VariableName),
    /// The value depends on the result of this call of an uninterpreted function, or on something that
    /// does not exist.
    Opaque(Option<&'a LevelExpression>),
}

/// The levels that the search has fixed.
#[derive(Default)]
struct Fixed<'a> {
    variables: BTreeMap<&'a VariableName, Level>,
    /// The results of calls of uninterpreted functions. The same function always has the same result
    /// for the same arguments.
    calls: HashMap<&'a LevelExpression, Level>,
}

/// Answers questions about the conditions of one model.
pub(crate) struct Search<'a> {
    max_levels: HashMap<&'a VariableName, Level>,
    /// The highest result of each uninterpreted function.
    functions: HashMap<&'a str, Level>,
    max_evaluations: usize,
    /// The number of evaluations that are left for all searches.
    remaining: Cell<usize>,
}

impl<'a> Search<'a> {
    pub(crate) fn new(model: &'a LogicalModel) -> Self {
        let max_level = |it: &'a crate::Variable| (it.name(), it.max_level());
        let functions = model.functions().iter();
        Self {
            max_levels: model.variables().iter().map(max_level).collect(),
            functions: functions.map(|it| (it.name(), it.max_level())).collect(),
            max_evaluations: MAX_EVALUATIONS,
            remaining: Cell::new(MAX_TOTAL_EVALUATIONS),
        }
    }

    /// Decides whether there is a state in which each condition has the value next to it.
    pub(crate) fn satisfy(&self, conditions: &[(&Condition, bool)]) -> Cancellable<Satisfiability> {
        let limit = self.max_evaluations.min(self.remaining.get());
        let mut remaining = limit;
        let result = self.search(conditions, &mut Fixed::default(), &mut remaining);
        let used = limit - remaining;
        self.remaining.set(self.remaining.get() - used);
        result
    }

    /// Fixes the level of one variable after another, until the value of all conditions is known.
    fn search<'c>(
        &self,
        conditions: &[(&'c Condition, bool)],
        levels: &mut Fixed<'c>,
        remaining: &mut usize,
    ) -> Cancellable<Satisfiability> {
        is_cancelled!()?;
        if *remaining == 0 || levels.variables.len() + levels.calls.len() > MAX_VARIABLES {
            return Ok(Satisfiability::TooLarge);
        }
        let values = conditions.iter().map(|(condition, expected)| {
            match self.evaluate(condition, levels, remaining) {
                Value::Known(value) => Value::Known(value == *expected),
                other => other,
            }
        });
        let variable = match all(values) {
            Value::Known(false) => return Ok(Satisfiability::Unsatisfiable),
            Value::Known(true) => {
                let fixed = levels
                    .variables
                    .iter()
                    .map(|(name, level)| ((*name).clone(), *level));
                return Ok(Satisfiability::Satisfiable(fixed.collect()));
            }
            Value::Opaque(None) => return Ok(Satisfiability::NotDecidable),
            Value::Opaque(Some(call)) => {
                return self.search_call(call, conditions, levels, remaining);
            }
            Value::Open(variable) => variable,
        };
        let mut result = Satisfiability::Unsatisfiable;
        for level in 0..=self.max_levels[variable].value() {
            levels.variables.insert(variable, Level::new(level));
            match self.search(conditions, levels, remaining)? {
                Satisfiability::Unsatisfiable => {}
                Satisfiability::TooLarge => result = Satisfiability::TooLarge,
                Satisfiability::NotDecidable => {
                    if result != Satisfiability::TooLarge {
                        result = Satisfiability::NotDecidable;
                    }
                }
                satisfiable => {
                    result = satisfiable;
                    break;
                }
            }
        }
        levels.variables.remove(variable);
        Ok(result)
    }

    /// Tries every result of a call. The conditions are not satisfiable when this is the case for all
    /// results, and it depends on the function otherwise.
    fn search_call<'c>(
        &self,
        call: &'c LevelExpression,
        conditions: &[(&'c Condition, bool)],
        levels: &mut Fixed<'c>,
        remaining: &mut usize,
    ) -> Cancellable<Satisfiability> {
        let mut result = Satisfiability::Unsatisfiable;
        for level in 0..=self.max_result(call).map_or(0, Level::value) {
            levels.calls.insert(call, Level::new(level));
            match self.search(conditions, levels, remaining)? {
                Satisfiability::Unsatisfiable => {}
                Satisfiability::TooLarge => result = Satisfiability::TooLarge,
                Satisfiability::NotDecidable | Satisfiability::Satisfiable(_) => {
                    result = Satisfiability::NotDecidable;
                    break;
                }
            }
        }
        levels.calls.remove(call);
        Ok(result)
    }

    /// The highest result of a call, or `None` when the function is not declared.
    fn max_result(&self, call: &LevelExpression) -> Option<Level> {
        match call {
            LevelExpression::Call { function, .. } => {
                self.functions.get(function.as_str()).copied()
            }
            _ => None,
        }
    }

    fn evaluate<'c>(
        &self,
        condition: &'c Condition,
        levels: &Fixed<'c>,
        remaining: &mut usize,
    ) -> Value<'c> {
        *remaining = remaining.saturating_sub(1);
        match condition {
            Condition::True => Value::Known(true),
            Condition::False => Value::Known(false),
            Condition::Comparison {
                expression,
                operator,
                level,
            } => match expression {
                LevelExpression::Variable(variable) => match levels.variables.get(variable) {
                    Some(value) => Value::Known(operator.holds(*value, *level)),
                    None if self.max_levels.contains_key(variable) => Value::Open(variable),
                    None => Value::Opaque(None),
                },
                LevelExpression::Call { .. } => match levels.calls.get(expression) {
                    Some(value) => Value::Known(operator.holds(*value, *level)),
                    None => Value::Opaque(self.max_result(expression).map(|_| expression)),
                },
                LevelExpression::Condition(condition) => {
                    let holds = |value| operator.holds(value, *level);
                    match (holds(Level::ZERO), holds(Level::ONE)) {
                        (false, true) => self.evaluate(condition, levels, remaining),
                        (true, false) => negate(self.evaluate(condition, levels, remaining)),
                        (value, _) => Value::Known(value),
                    }
                }
            },
            Condition::And(parts) => {
                all(parts.iter().map(|it| self.evaluate(it, levels, remaining)))
            }
            Condition::Or(parts) => negate(all(parts
                .iter()
                .map(|it| negate(self.evaluate(it, levels, remaining))))),
            Condition::Not(inner) => negate(self.evaluate(inner, levels, remaining)),
        }
    }
}

fn negate(value: Value<'_>) -> Value<'_> {
    match value {
        Value::Known(value) => Value::Known(!value),
        other => other,
    }
}

/// The value of the conjunction. A variable that is still open is preferred to an opaque value,
/// because its level can decide the result.
fn all<'a>(values: impl Iterator<Item = Value<'a>>) -> Value<'a> {
    let mut result = Value::Known(true);
    for value in values {
        match (value, result) {
            (Value::Known(false), _) => return value,
            (Value::Open(_), Value::Known(_) | Value::Opaque(_))
            | (Value::Opaque(_), Value::Known(_)) => result = value,
            _ => {}
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::{Satisfiability, Search};
    use crate::tests::{at_least, model};
    use crate::{Condition, Level};

    #[test]
    fn the_number_of_evaluations_is_limited() {
        let names = ["a", "b", "c", "d"];
        let model = model(&names.map(|name| (name, 1, None)));
        let all = Condition::and(names.map(|name| at_least(name, 1)));
        let mut search = Search::new(&model);
        let state = names.map(|name| (crate::tests::name(name), Level::ONE));
        let found = Satisfiability::Satisfiable(state.to_vec());
        assert_eq!(search.satisfy(&[(&all, true)]), Ok(found));
        search.max_evaluations = 10;
        let result = search.satisfy(&[(&all, true)]);
        assert_eq!(result, Ok(Satisfiability::TooLarge));
    }
}
