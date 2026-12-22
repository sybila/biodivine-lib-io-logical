//! Decides whether several conditions can hold in the same state.

use crate::{Condition, Level, LogicalModel, VariableName};
use cancel_this::{Cancellable, is_cancelled};
use std::collections::{BTreeMap, HashMap};

/// The search stops after this many steps. Real update functions need much less, because most
/// conditions are decided by a few variables.
const MAX_STEPS: usize = 1 << 16;

/// The search stops when it has to fix the levels of more variables at once. It is recursive, so
/// this also limits the size of the stack.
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
    /// The result depends on an uninterpreted function, or on a variable that does not exist.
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
    /// The value cannot be determined from the levels of variables.
    Opaque,
}

/// Answers questions about the conditions of one model.
pub(crate) struct Search<'a> {
    max_levels: HashMap<&'a VariableName, Level>,
}

impl<'a> Search<'a> {
    pub(crate) fn new(model: &'a LogicalModel) -> Self {
        let max_level = |it: &'a crate::Variable| (it.name(), it.max_level());
        Self {
            max_levels: model.variables().iter().map(max_level).collect(),
        }
    }

    /// Decides whether there is a state in which each condition has the value next to it.
    pub(crate) fn satisfy(&self, conditions: &[(&Condition, bool)]) -> Cancellable<Satisfiability> {
        self.search(conditions, &mut BTreeMap::new(), &mut 0)
    }

    /// Fixes the level of one variable after another, until the value of all conditions is known.
    fn search<'c>(
        &self,
        conditions: &[(&'c Condition, bool)],
        levels: &mut BTreeMap<&'c VariableName, Level>,
        steps: &mut usize,
    ) -> Cancellable<Satisfiability> {
        is_cancelled!()?;
        *steps += 1;
        if *steps > MAX_STEPS || levels.len() > MAX_VARIABLES {
            return Ok(Satisfiability::TooLarge);
        }
        let values =
            conditions.iter().map(
                |(condition, expected)| match self.evaluate(condition, levels) {
                    Value::Known(value) => Value::Known(value == *expected),
                    other => other,
                },
            );
        let variable = match all(values) {
            Value::Known(false) => return Ok(Satisfiability::Unsatisfiable),
            Value::Known(true) => {
                let fixed = levels.iter().map(|(name, level)| ((*name).clone(), *level));
                return Ok(Satisfiability::Satisfiable(fixed.collect()));
            }
            Value::Opaque => return Ok(Satisfiability::NotDecidable),
            Value::Open(variable) => variable,
        };
        let mut result = Satisfiability::Unsatisfiable;
        for level in 0..=self.max_levels[variable].value() {
            levels.insert(variable, Level::new(level));
            match self.search(conditions, levels, steps)? {
                Satisfiability::Unsatisfiable => {}
                Satisfiability::NotDecidable => result = Satisfiability::NotDecidable,
                decided => {
                    result = decided;
                    break;
                }
            }
        }
        levels.remove(variable);
        Ok(result)
    }

    fn evaluate<'c>(
        &self,
        condition: &'c Condition,
        levels: &BTreeMap<&'c VariableName, Level>,
    ) -> Value<'c> {
        match condition {
            Condition::True => Value::Known(true),
            Condition::False => Value::Known(false),
            Condition::Comparison {
                variable,
                operator,
                level,
            } => match levels.get(variable) {
                Some(value) => Value::Known(operator.holds(*value, *level)),
                None if self.max_levels.contains_key(variable) => Value::Open(variable),
                None => Value::Opaque,
            },
            Condition::And(parts) => all(parts.iter().map(|it| self.evaluate(it, levels))),
            Condition::Or(parts) => negate(all(parts
                .iter()
                .map(|it| negate(self.evaluate(it, levels))))),
            Condition::Not(inner) => negate(self.evaluate(inner, levels)),
            Condition::Call { .. } => Value::Opaque,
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
            (Value::Open(_), Value::Known(_) | Value::Opaque)
            | (Value::Opaque, Value::Known(_)) => result = value,
            _ => {}
        }
    }
    result
}
