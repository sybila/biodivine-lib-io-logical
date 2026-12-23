//! Tests of the model and its operations. This module has functions that create and evaluate
//! models; the tests are in the other modules.

mod boolean_encoding;
mod conversion;
mod disjoint_terms;
mod model;
mod model_format;
mod random;
mod validation;

use crate::ComparisonOperator::{Equal, GreaterOrEqual};
use crate::{
    Condition, FunctionSymbol, Level, LogicalModel, Term, UpdateFunction, Variable, VariableName,
};
use std::collections::BTreeMap;

pub(crate) type State = BTreeMap<VariableName, Level>;

pub(crate) fn name(name: &str) -> VariableName {
    VariableName::new(name).expect("not empty")
}

pub(crate) fn at_least(variable: &str, level: u32) -> Condition {
    Condition::comparison(name(variable), GreaterOrEqual, Level::new(level))
}

pub(crate) fn equal(variable: &str, level: u32) -> Condition {
    Condition::comparison(name(variable), Equal, Level::new(level))
}

pub(crate) fn call(function: &str, arguments: &[Condition]) -> Condition {
    Condition::Call {
        function: function.to_owned(),
        arguments: arguments.to_vec(),
    }
}

/// An update function given by the levels and conditions of its terms, and its default level.
pub(crate) fn function(terms: &[(u32, Condition)], default: u32) -> UpdateFunction {
    let terms = terms
        .iter()
        .map(|(level, condition)| Term::new(Level::new(*level), condition.clone()));
    UpdateFunction::new(terms.collect(), Level::new(default))
}

/// A model given by the names, maximum levels and update functions of its variables. It declares
/// each uninterpreted function with the number of arguments of the first call.
pub(crate) fn model(variables: &[(&str, u32, Option<UpdateFunction>)]) -> LogicalModel {
    let mut model = LogicalModel::new();
    for (name, max_level, function) in variables {
        let mut variable = Variable::new(self::name(name));
        variable.set_max_level(Level::new(*max_level)).unwrap();
        variable.set_update_function(function.clone()).unwrap();
        let mut calls = Vec::new();
        for term in function.iter().flat_map(UpdateFunction::terms) {
            term.condition().find_calls(&mut calls);
        }
        for (name, arity) in calls {
            if model.find_function(name).is_none() {
                let function = FunctionSymbol::new(name, arity).unwrap();
                model.add_function(function).unwrap();
            }
        }
        model.add_variable(variable).unwrap();
    }
    model
}

/// All states of the model.
pub(crate) fn states(model: &LogicalModel) -> Vec<State> {
    let mut states = vec![State::new()];
    for variable in model.variables() {
        let extend = |state: &State| {
            let levels = 0..=variable.max_level().value();
            let extended = levels.map(|level| {
                let mut state = state.clone();
                state.insert(variable.name().clone(), Level::new(level));
                state
            });
            extended.collect::<Vec<_>>()
        };
        states = states.iter().flat_map(extend).collect();
    }
    states
}

/// Evaluates a condition. The value of an uninterpreted function is the parity of its arguments.
pub(crate) fn evaluate(condition: &Condition, state: &State) -> bool {
    match condition {
        Condition::True => true,
        Condition::False => false,
        Condition::Comparison {
            variable,
            operator,
            level,
        } => operator.holds(state[variable], *level),
        Condition::And(parts) => parts.iter().all(|it| evaluate(it, state)),
        Condition::Or(parts) => parts.iter().any(|it| evaluate(it, state)),
        Condition::Not(inner) => !evaluate(inner, state),
        Condition::Call { arguments, .. } => {
            arguments.iter().filter(|it| evaluate(it, state)).count() % 2 == 1
        }
    }
}

/// The level that the function selects. A missing function keeps the level.
pub(crate) fn selected(variable: &Variable, state: &State) -> Level {
    let Some(function) = variable.update_function() else {
        return state[variable.name()];
    };
    let mut terms = function.terms().iter();
    let selected = terms.find(|term| evaluate(term.condition(), state));
    selected.map_or(function.default_level(), Term::level)
}
