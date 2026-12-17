//! Term disjointness: the S2 (overlapping terms) example, an exhaustive check that the selected
//! level survives the rewrite in every state of small models, a systematic sweep over simple
//! term sets, and the safety of a chain of a hundred thousand operators.
//!
//! The exhaustive checks enumerate every valuation of every variable (at most `4^3 = 64`
//! states), so they are exact, and they need nothing from the environment: no corpus, no
//! feature, no skip.

use std::collections::HashMap;

use biodivine_lib_io_logical::{
    ComparisonOperator, Condition, Level, LogicalModel, Term, UpdateFunction, ValidationIssue,
    Variable, VariableName,
};

// ---------------------------------------------------------------------------------------------
// A small iterative evaluator, so that even a chain of a hundred thousand operators can be
// evaluated in a test without recursion.
// ---------------------------------------------------------------------------------------------

/// What to do with the child values of one node once they are on the value stack.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OpKind {
    And,
    Or,
    Not,
    /// A call of an uninterpreted function, read as the disjunction of its arguments. Any fixed
    /// reading works: disjointness and level preservation must hold for *every* reading of a
    /// call, so the test picks one and checks the invariants under it.
    CallAny,
}

enum Frame<'a> {
    Node(&'a Condition),
    Op { kind: OpKind, count: usize },
}

/// Evaluates a condition under `levels`, over an explicit stack.
fn evaluate(condition: &Condition, levels: &HashMap<&VariableName, u32>) -> bool {
    let mut stack: Vec<Frame<'_>> = vec![Frame::Node(condition)];
    let mut values: Vec<bool> = Vec::new();
    while let Some(frame) = stack.pop() {
        match frame {
            Frame::Op { kind, count } => {
                let start = values.len() - count;
                let result = match kind {
                    OpKind::And => values[start..].iter().all(|value| *value),
                    OpKind::Or | OpKind::CallAny => values[start..].iter().any(|value| *value),
                    OpKind::Not => !values[start],
                };
                values.truncate(start);
                values.push(result);
            }
            Frame::Node(node) => match node {
                Condition::True => values.push(true),
                Condition::False => values.push(false),
                Condition::Comparison {
                    variable,
                    operator,
                    level,
                } => {
                    let value = *levels
                        .get(variable)
                        .expect("every mentioned variable is set");
                    let threshold = level.value();
                    values.push(match operator {
                        ComparisonOperator::Less => value < threshold,
                        ComparisonOperator::LessOrEqual => value <= threshold,
                        ComparisonOperator::Equal => value == threshold,
                        ComparisonOperator::GreaterOrEqual => value >= threshold,
                        ComparisonOperator::Greater => value > threshold,
                    });
                }
                Condition::And(conditions) | Condition::Or(conditions) => {
                    let kind = if matches!(node, Condition::And(_)) {
                        OpKind::And
                    } else {
                        OpKind::Or
                    };
                    stack.push(Frame::Op {
                        kind,
                        count: conditions.len(),
                    });
                    for child in conditions.iter().rev() {
                        stack.push(Frame::Node(child));
                    }
                }
                Condition::Not(inner) => {
                    stack.push(Frame::Op {
                        kind: OpKind::Not,
                        count: 1,
                    });
                    stack.push(Frame::Node(inner));
                }
                Condition::Call { arguments, .. } => {
                    stack.push(Frame::Op {
                        kind: OpKind::CallAny,
                        count: arguments.len(),
                    });
                    for argument in arguments.iter().rev() {
                        stack.push(Frame::Node(argument));
                    }
                }
            },
        }
    }
    assert_eq!(values.len(), 1, "exactly the root value remains");
    values[0]
}

/// The level the update function selects under `levels`: the first term whose condition holds,
/// or the default level when none holds. `None` for an unknown function.
fn selected_level(
    function: &UpdateFunction,
    levels: &HashMap<&VariableName, u32>,
) -> Option<Level> {
    match function {
        UpdateFunction::Unknown => None,
        UpdateFunction::Specified {
            terms,
            default_level,
        } => {
            for term in terms {
                if evaluate(term.condition(), levels) {
                    return Some(term.level());
                }
            }
            Some(*default_level)
        }
    }
}

/// Every valuation of the variables in `max_levels`, in mixed-radix order.
fn enumerate_states(max_levels: &[(VariableName, u32)]) -> Vec<HashMap<&VariableName, u32>> {
    let count = max_levels.len();
    let domains: Vec<u64> = max_levels
        .iter()
        .map(|(_, maximum)| u64::from(*maximum) + 1)
        .collect();
    let total: u64 = domains.iter().product();
    let mut states = Vec::new();
    let mut counter = vec![0u64; count];
    for _ in 0..total {
        let mut state = HashMap::new();
        for (index, (name, _)) in max_levels.iter().enumerate() {
            state.insert(
                name,
                u32::try_from(counter[index]).expect("a level fits a u32"),
            );
        }
        states.push(state);
        if !advance(&mut counter, &domains) {
            break;
        }
    }
    states
}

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

// ---------------------------------------------------------------------------------------------
// Random generation, with a fixed seed: the same models on every run.
// ---------------------------------------------------------------------------------------------

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Rng(seed | 1)
    }

    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn below(&mut self, bound: u64) -> u64 {
        assert!(bound > 0);
        self.next() % bound
    }
}

const OPERATORS: [ComparisonOperator; 5] = [
    ComparisonOperator::Less,
    ComparisonOperator::LessOrEqual,
    ComparisonOperator::Equal,
    ComparisonOperator::GreaterOrEqual,
    ComparisonOperator::Greater,
];

fn random_leaf(rng: &mut Rng, variables: &[(VariableName, u32)]) -> Condition {
    match rng.below(5) {
        0 => Condition::True,
        1 => Condition::False,
        _ => {
            let count = u64::try_from(variables.len()).expect("the model has variables");
            let index = usize::try_from(rng.below(count)).expect("an index fits");
            let (name, maximum) = &variables[index];
            let operator = OPERATORS[usize::try_from(rng.below(5)).expect("five operators")];
            let level = Level::new(
                u32::try_from(rng.below(u64::from(*maximum) + 1)).expect("a level fits"),
            );
            Condition::comparison(name.clone(), operator, level)
        }
    }
}

fn random_condition(
    rng: &mut Rng,
    variables: &[(VariableName, u32)],
    budget: u64,
    calls: bool,
) -> Condition {
    if budget == 0 {
        return random_leaf(rng, variables);
    }
    let shape = if calls { 10 } else { 8 };
    match rng.below(shape) {
        0 => {
            let count = 2 + rng.below(2);
            let mut children = Vec::new();
            for _ in 0..count {
                children.push(random_condition(rng, variables, budget - 1, calls));
            }
            Condition::And(children)
        }
        1 => {
            let count = 2 + rng.below(2);
            let mut children = Vec::new();
            for _ in 0..count {
                children.push(random_condition(rng, variables, budget - 1, calls));
            }
            Condition::Or(children)
        }
        2 => Condition::Not(Box::new(random_condition(
            rng,
            variables,
            budget - 1,
            calls,
        ))),
        9 => Condition::call(
            "f",
            vec![random_condition(rng, variables, budget - 1, calls)],
        ),
        _ => random_leaf(rng, variables),
    }
}

/// Builds a random model: at most three variables with at most level 3 (so at most 64 states),
/// one to four terms per variable, conditions of bounded size, and occasionally a call of an
/// uninterpreted function.
fn random_model(rng: &mut Rng) -> LogicalModel {
    let variable_count = 1 + rng.below(3);
    let mut names: Vec<VariableName> = Vec::new();
    let mut max_levels: Vec<u32> = Vec::new();
    for index in 0..variable_count {
        names.push(VariableName::new(format!("v{index}")).unwrap());
        max_levels.push(u32::try_from(rng.below(4)).expect("a maximum level fits"));
    }
    let mut model = LogicalModel::new();
    for (index, name) in names.iter().enumerate() {
        let mut variable = Variable::new(name.clone());
        variable
            .set_max_level(Level::new(max_levels[index]))
            .unwrap();
        model.add_variable(variable).unwrap();
    }
    let variables: Vec<(VariableName, u32)> = names
        .iter()
        .cloned()
        .zip(max_levels.iter().copied())
        .collect();
    let calls = rng.below(6) == 0;
    for (index, name) in names.iter().enumerate() {
        let maximum = max_levels[index];
        let term_count = 1 + rng.below(4);
        let mut terms = Vec::new();
        for _ in 0..term_count {
            let level =
                Level::new(u32::try_from(rng.below(u64::from(maximum) + 1)).expect("a level fits"));
            let condition = random_condition(rng, &variables, 5, calls);
            terms.push(Term::new(level, condition));
        }
        let default_level =
            Level::new(u32::try_from(rng.below(u64::from(maximum) + 1)).expect("a level fits"));
        model
            .set_update_function(
                name,
                UpdateFunction::Specified {
                    terms,
                    default_level,
                },
            )
            .unwrap();
    }
    model
}

// ---------------------------------------------------------------------------------------------
// The checks.
// ---------------------------------------------------------------------------------------------

/// Asserts, for every state of every variable, that the disjoint rewrite selects the same level
/// as the original, that its term conditions are pairwise disjoint under the fixed reading of
/// calls, and that the rewrite is deterministic.
fn assert_disjointness_holds(model: &LogicalModel, disjoint: &LogicalModel) {
    let max_levels: Vec<(VariableName, u32)> = model
        .variables()
        .iter()
        .map(|variable| (variable.identifier().clone(), variable.max_level().value()))
        .collect();
    let states = enumerate_states(&max_levels);
    assert!(!states.is_empty());

    for variable in model.variables() {
        let name = variable.identifier();
        let original = variable.update_function();
        let rewritten = disjoint
            .find_variable(name)
            .expect("the rewrite keeps every variable")
            .update_function();
        assert_eq!(
            original.default_level(),
            rewritten.default_level(),
            "the default level is carried over"
        );
        let original_terms = original.terms().unwrap_or(&[]);
        let rewritten_terms = rewritten.terms().unwrap_or(&[]);
        assert_eq!(
            original_terms.len(),
            rewritten_terms.len(),
            "the term order and count are kept"
        );
        for (original_term, rewritten_term) in original_terms.iter().zip(rewritten_terms) {
            assert_eq!(
                original_term.level(),
                rewritten_term.level(),
                "the term levels are kept"
            );
        }

        for state in &states {
            assert_eq!(
                selected_level(original, state),
                selected_level(rewritten, state),
                "the selected level survives the rewrite in every state"
            );
            // Pairwise disjointness: at most one term condition holds, under the fixed reading
            // of any call.
            let holding = rewritten_terms
                .iter()
                .filter(|term| evaluate(term.condition(), state))
                .count();
            assert!(
                holding <= 1,
                "the rewritten conditions are pairwise disjoint in every state"
            );
        }
    }

    // Determinism: the rewrite of the same model gives the same model.
    assert_eq!(
        &model.disjoint_update_functions(),
        disjoint,
        "the rewrite is deterministic"
    );
}

/// The S2 example: `3: CI < 1`, `2: CI < 2`, `1: CI < 3`. All three conditions hold at
/// `CI = 0`; after the rewrite the terms are disjoint and the levels are 3, 2, 1, 0 for
/// `CI` = 0, 1, 2, 3.
#[test]
fn test_s2_overlapping_terms_give_disjoint_terms_with_levels_3_2_1_0() {
    let ci = VariableName::new("ci").unwrap();
    let cro = VariableName::new("cro").unwrap();
    let mut model = LogicalModel::new();
    let mut ci_variable = Variable::new(ci.clone());
    ci_variable.set_max_level(Level::new(3)).unwrap();
    model.add_variable(ci_variable).unwrap();
    let mut cro_variable = Variable::new(cro.clone());
    cro_variable.set_max_level(Level::new(3)).unwrap();
    model.add_variable(cro_variable).unwrap();
    model
        .set_update_function(
            &cro,
            UpdateFunction::Specified {
                terms: vec![
                    Term::new(
                        Level::new(3),
                        Condition::comparison(ci.clone(), ComparisonOperator::Less, Level::new(1)),
                    ),
                    Term::new(
                        Level::new(2),
                        Condition::comparison(ci.clone(), ComparisonOperator::Less, Level::new(2)),
                    ),
                    Term::new(
                        Level::new(1),
                        Condition::comparison(ci.clone(), ComparisonOperator::Less, Level::new(3)),
                    ),
                ],
                default_level: Level::new(0),
            },
        )
        .unwrap();

    // Validation sees the three overlaps: every pair of terms can hold at `ci = 0` and selects
    // different levels.
    let report = model.validate();
    let conflicts = report
        .issues()
        .iter()
        .filter(|issue| issue.code() == ValidationIssue::CODE_CONFLICTING_TERMS)
        .count();
    assert_eq!(conflicts, 3, "{report}");

    let disjoint = model.disjoint_update_functions();
    assert_disjointness_holds(&model, &disjoint);

    // The levels 3, 2, 1, 0 for ci = 0, 1, 2, 3, in the rewritten model.
    let function = disjoint.find_variable(&cro).unwrap().update_function();
    for (ci_level, expected) in [(0u32, 3u32), (1, 2), (2, 1), (3, 0)] {
        let mut state = HashMap::new();
        state.insert(&ci, ci_level);
        state.insert(&cro, 0);
        assert_eq!(
            selected_level(function, &state),
            Some(Level::new(expected)),
            "ci = {ci_level} selects {expected}"
        );
    }

    // The overlapping terms were really rewritten: the second condition is no longer `ci < 2`
    // alone.
    let terms = function.terms().unwrap();
    assert_ne!(
        terms[1].condition(),
        &Condition::comparison(ci, ComparisonOperator::Less, Level::new(2)),
        "the overlapping condition was conjoined with the negation of the earlier one"
    );
}

/// A systematic sweep: one variable of maximum level 2, every pair of simple conditions, every
/// pair of term levels. Checks level preservation, disjointness and that the rewritten model
/// validates without conflicts.
#[test]
fn test_disjointness_systematic_on_a_single_variable() {
    let x = VariableName::new("x").unwrap();
    let atoms: Vec<Condition> = vec![
        Condition::comparison(x.clone(), ComparisonOperator::GreaterOrEqual, Level::new(1)),
        Condition::comparison(x.clone(), ComparisonOperator::GreaterOrEqual, Level::new(2)),
        Condition::comparison(x.clone(), ComparisonOperator::Less, Level::new(1)),
        Condition::comparison(x.clone(), ComparisonOperator::Less, Level::new(2)),
        Condition::comparison(x.clone(), ComparisonOperator::Equal, Level::new(0)),
        Condition::comparison(x.clone(), ComparisonOperator::Equal, Level::new(1)),
        Condition::comparison(x.clone(), ComparisonOperator::Equal, Level::new(2)),
        Condition::True,
        Condition::False,
    ];
    let max_levels = [(x.clone(), 2u32)];
    let states = enumerate_states(&max_levels);
    let mut checked = 0;
    for (first_index, first) in atoms.iter().enumerate() {
        for (second_index, second) in atoms.iter().enumerate() {
            if first_index > second_index {
                continue;
            }
            for level in [0u32, 1, 2] {
                for default in [0u32, 1, 2] {
                    let mut model = LogicalModel::new();
                    let mut x_variable = Variable::new(x.clone());
                    x_variable.set_max_level(Level::new(2)).unwrap();
                    model.add_variable(x_variable).unwrap();
                    model
                        .set_update_function(
                            &x,
                            UpdateFunction::Specified {
                                terms: vec![
                                    Term::new(Level::new(level), first.clone()),
                                    Term::new(Level::new(2 - level), second.clone()),
                                ],
                                default_level: Level::new(default),
                            },
                        )
                        .unwrap();
                    let disjoint = model.disjoint_update_functions();
                    assert_disjointness_holds(&model, &disjoint);
                    // Call-free and small: the rewritten model decides every overlap and finds
                    // none.
                    let report = disjoint.validate();
                    assert!(
                        report
                            .issues()
                            .iter()
                            .all(|issue| issue.code() != ValidationIssue::CODE_CONFLICTING_TERMS),
                        "{report}"
                    );
                    // And every state of the original agrees with the rewritten one, including
                    // states where no term holds. (The state loop above of
                    // `assert_disjointness_holds` already checked this; this repetition pins the
                    // default-level case explicitly.)
                    for state in &states {
                        assert_eq!(
                            selected_level(
                                model.find_variable(&x).unwrap().update_function(),
                                state
                            ),
                            selected_level(
                                disjoint.find_variable(&x).unwrap().update_function(),
                                state
                            ),
                        );
                    }
                    checked += 1;
                }
            }
        }
    }
    assert_eq!(checked, 45 * 9);
}

/// Randomized exhaustive check: 300 models with at most 64 states each, with and without calls
/// of uninterpreted functions. Every state of every variable must select the same level before
/// and after the rewrite; for the call-free models the rewrite must also remove every conflict
/// and keep every unreachable term exactly where it was.
#[test]
fn test_disjointness_preserves_the_selected_level_exhaustively() {
    let mut rng = Rng::new(0x5EED_2026_1217);
    let mut with_calls = 0;
    let mut with_conflicts = 0;
    let mut with_unreachable = 0;
    for round in 0..300 {
        let model = random_model(&mut rng);
        let disjoint = model.disjoint_update_functions();
        assert_disjointness_holds(&model, &disjoint);

        let has_call = model.variables().iter().any(|variable| {
            variable
                .update_function()
                .terms()
                .unwrap_or(&[])
                .iter()
                .any(|term| condition_has_call(term.condition()))
        });
        if has_call {
            with_calls += 1;
        }
        let original_report = model.validate();
        let conflicts = original_report
            .issues()
            .iter()
            .filter(|issue| issue.code() == ValidationIssue::CODE_CONFLICTING_TERMS)
            .count();
        if conflicts > 0 {
            with_conflicts += 1;
        }
        let unreachable = original_report
            .issues()
            .iter()
            .filter(|issue| issue.code() == ValidationIssue::CODE_UNREACHABLE_TERM)
            .count();
        if unreachable > 0 {
            with_unreachable += 1;
        }

        if !has_call {
            // The rewrite removes every conflict ...
            let report = disjoint.validate();
            assert!(
                report
                    .issues()
                    .iter()
                    .all(|issue| issue.code() != ValidationIssue::CODE_CONFLICTING_TERMS),
                "round {round}: {report}"
            );
            // ... and keeps the unreachable terms exactly where they were: a term fires in
            // exactly the same states before and after, so the same terms — in the same order,
            // under the same variables — are unreachable. The messages may rephrase: a term the
            // original shadowed by an earlier one has, after the rewrite, a condition that is
            // itself never true, and the validator says exactly that.
            let before: Vec<_> = original_report
                .issues()
                .iter()
                .filter(|issue| issue.code() == ValidationIssue::CODE_UNREACHABLE_TERM)
                .map(|issue| issue.variable().cloned())
                .collect();
            let after: Vec<_> = report
                .issues()
                .iter()
                .filter(|issue| issue.code() == ValidationIssue::CODE_UNREACHABLE_TERM)
                .map(|issue| issue.variable().cloned())
                .collect();
            assert_eq!(
                before, after,
                "round {round}: the unreachable terms are preserved"
            );
        }
    }
    // The generator must actually produce the situations the test checks; a degenerate generator
    // would make the assertions above vacuous.
    assert!(with_calls > 0, "no random model contained a call");
    assert!(with_conflicts > 10, "no random model contained a conflict");
    assert!(
        with_unreachable > 0,
        "no random model contained an unreachable term"
    );
}

/// Whether a condition contains a call of an uninterpreted function, over an explicit stack.
fn condition_has_call(condition: &Condition) -> bool {
    let mut pending: Vec<&Condition> = vec![condition];
    while let Some(node) = pending.pop() {
        match node {
            Condition::Call { .. } => return true,
            Condition::And(conditions) | Condition::Or(conditions) => {
                pending.extend(conditions.iter())
            }
            Condition::Not(inner) => pending.push(inner),
            Condition::True | Condition::False | Condition::Comparison { .. } => {}
        }
    }
    false
}

/// A chain of a hundred thousand operators survives validation and the rewrite without
/// overflowing the stack, and the rewrite keeps the selected level in every state.
#[test]
fn test_deep_chain_survives_validation_and_disjointness() {
    let x = VariableName::new("x").unwrap();
    let y = VariableName::new("y").unwrap();
    let z = VariableName::new("z").unwrap();
    let mut model = LogicalModel::new();
    model.add_variable(Variable::new(x.clone())).unwrap();
    model.add_variable(Variable::new(y.clone())).unwrap();
    let mut z_variable = Variable::new(z.clone());
    z_variable.set_max_level(Level::new(2)).unwrap();
    model.add_variable(z_variable).unwrap();

    // An even chain of negations keeps the value of `x >= 1`.
    let mut chain =
        Condition::comparison(x.clone(), ComparisonOperator::GreaterOrEqual, Level::new(1));
    for _ in 0..100_000 {
        chain = Condition::Not(Box::new(chain));
    }
    let original_chain = chain.clone();

    model
        .set_update_function(
            &z,
            UpdateFunction::Specified {
                terms: vec![
                    Term::new(Level::new(2), chain.clone()),
                    Term::new(
                        Level::new(1),
                        Condition::comparison(
                            y.clone(),
                            ComparisonOperator::GreaterOrEqual,
                            Level::new(1),
                        ),
                    ),
                ],
                default_level: Level::new(0),
            },
        )
        .unwrap();

    // Validation decides the overlap of the two terms over the four states of `x` and `y` and
    // reports the one conflict, without overflowing.
    let report = model.validate();
    let conflicts: Vec<_> = report
        .issues()
        .iter()
        .filter(|issue| issue.code() == ValidationIssue::CODE_CONFLICTING_TERMS)
        .collect();
    assert_eq!(conflicts.len(), 1, "{report}");
    assert_eq!(conflicts[0].variable(), Some(&z));

    // The rewrite conjoins the negation of the deep chain onto the second term, again without
    // overflowing, and keeps the selected level in every state.
    let disjoint = model.disjoint_update_functions();
    let terms = disjoint
        .find_variable(&z)
        .unwrap()
        .update_function()
        .terms()
        .unwrap();
    assert_eq!(terms.len(), 2);
    assert!(matches!(terms[1].condition(), Condition::And(factors) if factors.len() == 2));
    let Condition::And(factors) = terms[1].condition() else {
        unreachable!("checked above")
    };
    assert_eq!(
        factors[0],
        Condition::comparison(y.clone(), ComparisonOperator::GreaterOrEqual, Level::new(1))
    );
    // Walk down the chain through references and check the leaf variable. The chain has 100,000
    // negations and the rewrite added one more around it, so 100,001.
    let mut depth = 0;
    let mut current: &Condition = &factors[1];
    loop {
        match current {
            Condition::Not(inner) => {
                depth += 1;
                current = inner;
            }
            Condition::Comparison { variable, .. } => {
                assert_eq!(variable, &x);
                break;
            }
            _ => panic!("expected a comparison at the leaf of the chain"),
        }
    }
    assert_eq!(depth, 100_001);

    let max_levels = [(x.clone(), 1u32), (y.clone(), 1u32)];
    let states = enumerate_states(&max_levels);
    assert_eq!(states.len(), 4);
    for state in &states {
        assert_eq!(
            selected_level(model.find_variable(&z).unwrap().update_function(), state),
            selected_level(disjoint.find_variable(&z).unwrap().update_function(), state),
        );
    }

    // A single deep term is carried over unchanged.
    let mut single = LogicalModel::new();
    single.add_variable(Variable::new(x.clone())).unwrap();
    let mut z_variable = Variable::new(z.clone());
    z_variable.set_max_level(Level::new(2)).unwrap();
    single.add_variable(z_variable).unwrap();
    single
        .set_update_function(
            &z,
            UpdateFunction::Specified {
                terms: vec![Term::new(Level::new(2), original_chain.clone())],
                default_level: Level::new(0),
            },
        )
        .unwrap();
    let rewritten = single.disjoint_update_functions();
    assert_eq!(
        rewritten
            .find_variable(&z)
            .unwrap()
            .update_function()
            .terms()
            .unwrap()[0]
            .condition(),
        &original_chain
    );
    // And it validates without a stack overflow.
    assert!(single.validate().is_empty());
}

/// Terms that are already disjoint stay exactly as they are: no negation is added where the
/// model proves the overlap impossible.
#[test]
fn test_already_disjoint_terms_stay_unchanged() {
    let x = VariableName::new("x").unwrap();
    let mut model = LogicalModel::new();
    let mut x_variable = Variable::new(x.clone());
    x_variable.set_max_level(Level::new(2)).unwrap();
    model.add_variable(x_variable).unwrap();
    let first = Term::new(
        Level::new(2),
        Condition::comparison(x.clone(), ComparisonOperator::GreaterOrEqual, Level::new(2)),
    );
    let second = Term::new(
        Level::new(1),
        Condition::comparison(x.clone(), ComparisonOperator::Less, Level::new(1)),
    );
    model
        .set_update_function(
            &x,
            UpdateFunction::Specified {
                terms: vec![first.clone(), second.clone()],
                default_level: Level::new(0),
            },
        )
        .unwrap();

    let disjoint = model.disjoint_update_functions();
    let terms = disjoint
        .find_variable(&x)
        .unwrap()
        .update_function()
        .terms()
        .unwrap();
    assert_eq!(terms[0].condition(), first.condition());
    assert_eq!(terms[1].condition(), second.condition());
}

/// An unknown update function and the default level are carried over unchanged.
#[test]
fn test_unknown_functions_and_default_levels_are_carried_over() {
    let a = VariableName::new("a").unwrap();
    let b = VariableName::new("b").unwrap();
    let mut model = LogicalModel::new();
    model.add_variable(Variable::new(a.clone())).unwrap();
    let mut b_variable = Variable::new(b.clone());
    b_variable.set_max_level(Level::new(2)).unwrap();
    model.add_variable(b_variable).unwrap();
    model
        .set_update_function(
            &b,
            UpdateFunction::Specified {
                terms: vec![Term::new(
                    Level::new(2),
                    Condition::comparison(
                        a.clone(),
                        ComparisonOperator::GreaterOrEqual,
                        Level::new(1),
                    ),
                )],
                default_level: Level::new(1),
            },
        )
        .unwrap();

    let disjoint = model.disjoint_update_functions();
    assert!(disjoint.is_input(&a));
    let function = disjoint.find_variable(&b).unwrap().update_function();
    assert_eq!(function.default_level(), Some(Level::new(1)));
    assert_eq!(
        function.terms().unwrap()[0].condition(),
        &Condition::comparison(a, ComparisonOperator::GreaterOrEqual, Level::new(1))
    );
}
