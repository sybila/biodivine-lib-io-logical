//! Tests of the model and its operations. This module has functions that create and evaluate
//! models; the tests are in the other modules.

mod boolean_encoding;
mod condition;
mod conversion;
mod disjoint_terms;
mod encoded_regulations;
mod macros;
mod model;
mod model_format;
mod random;
mod regulations;
mod unknown_functions;
mod validation;

use crate::ComparisonOperator::{Equal, GreaterOrEqual};
use crate::{
    Condition, FunctionName, FunctionSymbol, Level, LevelExpression, LogicalModel, Term,
    UpdateFunction, Variable, VariableName,
};
use std::collections::BTreeMap;

pub(crate) type State = BTreeMap<VariableName, Level>;

pub(crate) fn name(name: &str) -> VariableName {
    VariableName::new(name).expect("not empty")
}

pub(crate) fn function_name(name: &str) -> FunctionName {
    FunctionName::new(name).expect("not empty")
}

/// The variable with the given name, which must exist.
pub(crate) fn find<'a>(model: &'a LogicalModel, variable: &str) -> &'a Variable {
    model.find_variable(&name(variable)).expect("it exists")
}

pub(crate) fn at_least(variable: &str, level: u32) -> Condition {
    Condition::comparison(name(variable), GreaterOrEqual, Level::new(level))
}

pub(crate) fn equal(variable: &str, level: u32) -> Condition {
    Condition::comparison(name(variable), Equal, Level::new(level))
}

/// A call of a Boolean function, as a condition.
pub(crate) fn call(function: &str, arguments: &[Condition]) -> Condition {
    let arguments = arguments.iter().cloned().map(LevelExpression::from);
    let call = LevelExpression::call(function_name(function), arguments);
    Condition::comparison(call, GreaterOrEqual, Level::ONE)
}

/// An update function given by the levels and conditions of its terms, and its default level.
pub(crate) fn function(terms: &[(u32, Condition)], default: u32) -> UpdateFunction {
    let terms = terms
        .iter()
        .map(|(level, condition)| Term::new(Level::new(*level), condition.clone()));
    UpdateFunction::new(terms.collect(), Level::new(default))
}

/// A model given by the names, maximum levels and update functions of its variables. It declares
/// each uninterpreted function with the number of arguments of the first call. The function `m` has
/// an argument with three levels, a Boolean one, and a result with three levels. All others are
/// Boolean.
pub(crate) fn model(variables: &[(&str, u32, Option<UpdateFunction>)]) -> LogicalModel {
    let mut model = LogicalModel::new();
    for (name, max_level, function) in variables {
        let mut variable = Variable::new(self::name(name));
        variable.set_max_level(Level::new(*max_level)).unwrap();
        variable.set_update_function(function.clone()).unwrap();
        for term in function.iter().flat_map(UpdateFunction::terms) {
            term.condition().visit(&mut |expression| {
                let LevelExpression::Call {
                    function,
                    arguments,
                } = expression
                else {
                    return;
                };
                if model.find_function(function).is_none() {
                    let two = Level::new(2);
                    let symbol = match function.as_str() {
                        "m" => {
                            FunctionSymbol::new(function.clone(), [two, Level::ONE], two).unwrap()
                        }
                        _ => FunctionSymbol::boolean(function.clone(), arguments.len()),
                    };
                    model.add_function(symbol).unwrap();
                }
            });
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

/// Evaluates a condition. Uninterpreted functions have the values given by [`interpret`].
pub(crate) fn evaluate(condition: &Condition, state: &State) -> bool {
    match condition {
        Condition::True => true,
        Condition::False => false,
        Condition::Comparison {
            expression,
            operator,
            level,
        } => operator.holds(evaluate_level(expression, state), *level),
        Condition::And(parts) => parts.iter().all(|it| evaluate(it, state)),
        Condition::Or(parts) => parts.iter().any(|it| evaluate(it, state)),
        Condition::Not(inner) => !evaluate(inner, state),
    }
}

fn evaluate_level(expression: &LevelExpression, state: &State) -> Level {
    match expression {
        LevelExpression::Variable(name) => state[name],
        LevelExpression::Condition(condition) => Level::new(evaluate(condition, state).into()),
        LevelExpression::Call {
            function,
            arguments,
        } => {
            let arguments = arguments.iter().map(|it| evaluate_level(it, state).value());
            Level::new(interpret(function.as_str(), &arguments.collect::<Vec<_>>()))
        }
    }
}

/// One of the possible meanings of the uninterpreted functions. The value of a Boolean function is
/// the parity of its arguments. The functions `m_b1` and `m_b2` are the encoded form of `m`.
fn interpret(function: &str, arguments: &[u32]) -> u32 {
    match (function, arguments) {
        ("m", [first, second]) => (2 * first + second) % 3,
        ("m_b1" | "m_b2", [one, two, second]) => {
            assert!(one >= two, "the arguments represent a level");
            let level = if function == "m_b1" { 1 } else { 2 };
            (interpret("m", &[one + two, *second]) >= level).into()
        }
        _ => arguments.iter().sum::<u32>() % 2,
    }
}

/// The level that the update function selects.
pub(crate) fn selected(variable: &Variable, state: &State) -> Level {
    let function = variable.update_function().expect("it is known");
    let mut terms = function.terms().iter();
    let selected = terms.find(|term| evaluate(term.condition(), state));
    selected.map_or(function.default_level(), Term::level)
}
