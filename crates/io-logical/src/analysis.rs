//! The machinery behind model validation and term disjointness: what a condition mentions, and
//! whether a conjunction of conditions can hold in one state of the model.
//!
//! Everything here is crate-internal: the public surface is [`LogicalModel::validate`](crate::LogicalModel::validate),
//! [`LogicalModel::disjoint_update_functions`](crate::LogicalModel::disjoint_update_functions) and
//! the types they return.
//!
//! # How a query is decided
//!
//! A condition compares the level of one variable with a fixed level, combines comparisons with
//! [`Condition::And`], [`Condition::Or`] and [`Condition::Not`], and may contain calls of
//! uninterpreted functions, whose meaning the model does not know. Whether such a conjunction can
//! hold in some state is decidable by enumerating the states the query ranges over — the
//! valuations of exactly the variables the conditions mention. The enumeration is bounded by
//! [`AnalysisOptions::state_space_limit`](crate::AnalysisOptions::state_space_limit); beyond the
//! bound the query is reported as not decidable rather than guessed at. A condition with a call
//! is never evaluated: its truth is not a function of the state alone, and no valuation of calls
//! is assumed.
//!
//! Enumeration, evaluation and inspection all walk the trees over explicit stacks
//! (see [`collect_nodes`](crate::condition)), so a chain of a hundred thousand operators is safe.

use std::collections::HashSet;

use crate::condition::{ComparisonOperator, Condition, collect_nodes};
use crate::logical_model::LogicalModel;
use crate::name::VariableName;

/// Why a satisfiability query could not be decided from the model alone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NotDecidableCause {
    /// One of the conditions contains a call of an uninterpreted function.
    Call,
    /// One of the conditions refers to a name that no variable of the model defines.
    UnknownName(VariableName),
    /// The states the query ranges over are more than the limit allows.
    StateSpaceTooLarge,
}

/// The verdict of a satisfiability query over a list of conditions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum QueryVerdict {
    /// The conditions hold together in at least one state. The payload is one state as
    /// (variable, level) pairs, in the order the variables were enumerated.
    Satisfiable(Vec<(VariableName, u32)>),
    /// The conditions never hold together.
    Unsatisfiable,
    /// The model does not say whether the conditions can hold together.
    NotDecidable(NotDecidableCause),
}

/// What one condition contains, gathered in a single iterative walk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ConditionInspection {
    /// The variables the condition mentions, deduplicated, in order of first mention.
    pub mentions: Vec<VariableName>,
    /// The mentioned names that the model does not define, in order of first mention.
    pub unknown: Vec<VariableName>,
    /// Whether the condition contains a call of an uninterpreted function.
    pub has_call: bool,
}

/// What a single condition contains: the variables it mentions (which of them the model does not
/// define, and whether it contains a call of an uninterpreted function). One iterative walk.
pub(crate) fn inspect(model: &LogicalModel, condition: &Condition) -> ConditionInspection {
    let (nodes, _) = collect_nodes(condition);
    let mut seen: HashSet<&VariableName> = HashSet::new();
    let mut mentions: Vec<VariableName> = Vec::new();
    let mut has_call = false;
    for node in &nodes {
        match node {
            Condition::Comparison { variable, .. } => {
                if seen.insert(variable) {
                    mentions.push(variable.clone());
                }
            }
            Condition::Call { .. } => has_call = true,
            Condition::True
            | Condition::False
            | Condition::And(_)
            | Condition::Or(_)
            | Condition::Not(_) => {}
        }
    }
    let unknown = mentions
        .iter()
        .filter(|name| model.find_variable(name).is_none())
        .cloned()
        .collect();
    ConditionInspection {
        mentions,
        unknown,
        has_call,
    }
}

/// A condition prepared for evaluation: its nodes in breadth-first order together with, for
/// each node, the range of its children in that order (the shape `collect_nodes` returns).
type Prepared<'a> = (Vec<&'a Condition>, Vec<(usize, usize)>);

/// Whether the conditions can hold in one state of the model.
///
/// The query ranges over the valuations of exactly the variables the conditions mention; if that
/// many states is more than `state_space_limit`, the verdict is
/// [`NotDecidableCause::StateSpaceTooLarge`]. Conditions with a call of an uninterpreted function
/// or with a name the model does not define are never evaluated: the verdict is not decidable,
/// with the matching cause.
pub(crate) fn satisfiability(
    model: &LogicalModel,
    conditions: &[&Condition],
    state_space_limit: u64,
) -> QueryVerdict {
    // 1. Inspect every condition. A call or an unknown name makes the query undecidable from the
    // model alone; neither is guessed at.
    let mut inspections = Vec::with_capacity(conditions.len());
    for condition in conditions {
        let inspection = inspect(model, condition);
        if inspection.has_call {
            return QueryVerdict::NotDecidable(NotDecidableCause::Call);
        }
        if let Some(name) = inspection.unknown.first() {
            return QueryVerdict::NotDecidable(NotDecidableCause::UnknownName(name.clone()));
        }
        inspections.push(inspection);
    }

    // 2. The variables the query ranges over: the union of the mentions, in order of first
    // mention, so the enumeration (and any witness it reports) is deterministic.
    let mut variables: Vec<VariableName> = Vec::new();
    for inspection in &inspections {
        for name in &inspection.mentions {
            if !variables.contains(name) {
                variables.push(name.clone());
            }
        }
    }

    // 3. The number of states: the product of the domain sizes, bounded by the limit. The
    // product is computed in `u64` with an explicit bound check, so neither overflow nor a limit
    // above `u64` can slip through.
    let mut domains: Vec<u64> = Vec::with_capacity(variables.len());
    let mut states: u64 = 1;
    for name in &variables {
        // The inspection above proved every mentioned name is defined.
        let maximum = u64::from(
            model
                .find_variable(name)
                .expect("a mentioned name is a variable of the model")
                .max_level()
                .value(),
        );
        let domain = maximum + 1;
        states = match states.checked_mul(domain) {
            Some(product) if product <= state_space_limit => product,
            _ => {
                return QueryVerdict::NotDecidable(NotDecidableCause::StateSpaceTooLarge);
            }
        };
        domains.push(domain);
    }

    // 4. Prepare every condition for evaluation: the node list is built once per query, not once
    // per state.
    let prepared: Vec<Prepared<'_>> = conditions.iter().map(|c| collect_nodes(c)).collect();
    let mut values: Vec<Vec<bool>> = prepared
        .iter()
        .map(|(nodes, _)| vec![false; nodes.len()])
        .collect();

    // 5. Enumerate every state over an explicit mixed-radix counter and evaluate.
    let count = variables.len();
    let mut counter = vec![0u64; count];
    loop {
        let mut holds = true;
        for index in 0..conditions.len() {
            match evaluate(&prepared[index], &mut values[index], &counter, &variables) {
                Some(true) => {}
                Some(false) => {
                    holds = false;
                    break;
                }
                // Unreachable by construction: calls were filtered out before the enumeration.
                // The fallback keeps the function total without guessing.
                None => return QueryVerdict::NotDecidable(NotDecidableCause::Call),
            }
        }
        if holds {
            let witness = variables
                .iter()
                .zip(counter.iter())
                .map(|(name, level)| {
                    (
                        name.clone(),
                        u32::try_from(*level).expect("a level never exceeds the limit"),
                    )
                })
                .collect();
            return QueryVerdict::Satisfiable(witness);
        }
        if !advance(&mut counter, &domains) {
            return QueryVerdict::Unsatisfiable;
        }
    }
}

/// Evaluates one prepared condition (a node list with child ranges, from
/// [`collect_nodes`]) under the state in `counter`, filling `values` with the result of every
/// node. Children come after their parent in the node list, so the reverse walk evaluates
/// children before parents, without recursion. Returns `None` if the condition contains a call —
/// which the caller filters out before enumerating; the `None` keeps the function total.
fn evaluate(
    prepared: &Prepared<'_>,
    values: &mut [bool],
    counter: &[u64],
    variables: &[VariableName],
) -> Option<bool> {
    let (nodes, child_ranges) = prepared;
    for index in (0..nodes.len()).rev() {
        let (start, count) = child_ranges[index];
        values[index] = match nodes[index] {
            Condition::True => true,
            Condition::False => false,
            Condition::Comparison {
                variable,
                operator,
                level,
            } => {
                // Every mentioned variable is enumerated; an unmentioned one cannot occur, and
                // the fallback keeps the function total.
                match variables.iter().position(|name| name == variable) {
                    Some(position) => holds(counter[position], *operator, level.value()),
                    None => false,
                }
            }
            Condition::And(_) => (0..count).all(|child| values[start + child]),
            Condition::Or(_) => (0..count).any(|child| values[start + child]),
            Condition::Not(_) => !values[start],
            Condition::Call { .. } => return None,
        };
    }
    values.first().copied()
}

/// Whether a variable at level `value` satisfies `variable operator level`.
fn holds(value: u64, operator: ComparisonOperator, level: u32) -> bool {
    let threshold = u64::from(level);
    match operator {
        ComparisonOperator::Less => value < threshold,
        ComparisonOperator::LessOrEqual => value <= threshold,
        ComparisonOperator::Equal => value == threshold,
        ComparisonOperator::GreaterOrEqual => value >= threshold,
        ComparisonOperator::Greater => value > threshold,
    }
}

/// Moves the mixed-radix counter one step up; `false` when the counter was at its last state.
fn advance(counter: &mut [u64], domains: &[u64]) -> bool {
    let mut index = counter.len();
    while index > 0 {
        index -= 1;
        counter[index] += 1;
        if counter[index] < domains[index] {
            return true;
        }
        counter[index] = 0;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::name::Level;
    use crate::variable::Variable;

    fn model_with(names: &[&str], max_levels: &[u32]) -> LogicalModel {
        let mut model = LogicalModel::new();
        for (name, maximum) in names.iter().zip(max_levels) {
            let mut variable = Variable::new(VariableName::new(*name).unwrap());
            variable.set_max_level(Level::new(*maximum)).unwrap();
            model.add_variable(variable).unwrap();
        }
        model
    }

    fn name(text: &str) -> VariableName {
        VariableName::new(text).unwrap()
    }

    #[test]
    fn inspect_finds_mentions_unknowns_and_calls() {
        let model = model_with(&["a", "b"], &[1, 2]);
        let x = name("x");
        let condition = Condition::And(vec![
            Condition::comparison(x.clone(), ComparisonOperator::GreaterOrEqual, Level::new(1)),
            Condition::comparison(name("b"), ComparisonOperator::Less, Level::new(2)),
            Condition::call(
                "f",
                vec![Condition::comparison(
                    x,
                    ComparisonOperator::Equal,
                    Level::new(0),
                )],
            ),
        ]);
        let inspection = inspect(&model, &condition);
        assert_eq!(inspection.mentions, vec![name("x"), name("b")]);
        assert_eq!(inspection.unknown, vec![name("x")]);
        assert!(inspection.has_call);
    }

    #[test]
    fn a_contradiction_is_unsatisfiable_and_an_overlap_is_satisfiable() {
        let model = model_with(&["x"], &[2]);
        let x = name("x");
        let contradiction = Condition::And(vec![
            Condition::comparison(x.clone(), ComparisonOperator::GreaterOrEqual, Level::new(1)),
            Condition::comparison(x.clone(), ComparisonOperator::Less, Level::new(1)),
        ]);
        assert_eq!(
            satisfiability(&model, &[&contradiction], 1024),
            QueryVerdict::Unsatisfiable
        );
        let overlap = Condition::And(vec![
            Condition::comparison(x, ComparisonOperator::GreaterOrEqual, Level::new(1)),
            Condition::comparison(name("x"), ComparisonOperator::LessOrEqual, Level::new(2)),
        ]);
        // The first state in enumeration order that satisfies both is `x = 1`.
        assert_eq!(
            satisfiability(&model, &[&overlap], 1024),
            QueryVerdict::Satisfiable(vec![(name("x"), 1u32)])
        );
    }

    #[test]
    fn a_call_makes_the_query_not_decidable() {
        let model = model_with(&["x"], &[1]);
        let condition = Condition::call("f", vec![Condition::True]);
        assert_eq!(
            satisfiability(&model, &[&condition], 1024),
            QueryVerdict::NotDecidable(NotDecidableCause::Call)
        );
    }

    #[test]
    fn an_unknown_name_makes_the_query_not_decidable() {
        let model = model_with(&["x"], &[1]);
        let condition =
            Condition::comparison(name("ghost"), ComparisonOperator::Equal, Level::new(0));
        assert!(matches!(
            satisfiability(&model, &[&condition], 1024),
            QueryVerdict::NotDecidable(NotDecidableCause::UnknownName(_))
        ));
    }

    #[test]
    fn a_state_space_above_the_limit_is_not_decidable() {
        let model = model_with(&["a", "b"], &[3, 3]);
        let condition = Condition::Or(vec![
            Condition::comparison(name("a"), ComparisonOperator::Equal, Level::new(0)),
            Condition::comparison(name("b"), ComparisonOperator::Equal, Level::new(1)),
        ]);
        // 4 * 4 = 16 states; a limit below that is too small.
        assert_eq!(
            satisfiability(&model, &[&condition], 15),
            QueryVerdict::NotDecidable(NotDecidableCause::StateSpaceTooLarge)
        );
        assert!(matches!(
            satisfiability(&model, &[&condition], 16),
            QueryVerdict::Satisfiable(_)
        ));
    }

    #[test]
    fn an_empty_query_holds_in_the_empty_state() {
        let model = model_with(&["x"], &[1]);
        assert!(matches!(
            satisfiability(&model, &[], 0),
            QueryVerdict::Satisfiable(ref witness) if witness.is_empty()
        ));
    }

    #[test]
    fn a_deep_chain_is_evaluated_without_recursion() {
        let model = model_with(&["x"], &[1]);
        let x = name("x");
        let mut condition =
            Condition::comparison(x, ComparisonOperator::GreaterOrEqual, Level::new(1));
        for _ in 0..100_000 {
            condition = Condition::Not(Box::new(condition));
        }
        // An even number of negations keeps the value `x >= 1`; the walk must not overflow the
        // stack, and the witness must be the first state that holds it.
        assert_eq!(
            satisfiability(&model, &[&condition], 16),
            QueryVerdict::Satisfiable(vec![(name("x"), 1u32)])
        );
    }
}
