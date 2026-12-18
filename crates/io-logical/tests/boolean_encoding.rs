//! The multi-valued-to-Boolean encoding, checked exhaustively.
//!
//! For every hand-written small model (levels up to 3, at most 6 encoded state bits) and every
//! state, the test compares the unit-step asynchronous behaviour of the original model with the
//! behaviour of its Boolean encoding, projected through the highest-active-bit map:
//!
//! 1. **Every single-bit successor.** Updating one bit of the encoding changes the projected
//!    state in exactly one variable, and only by one step toward the level the original update
//!    function selects (the first matching term wins, else the default). The set of such
//!    successors is compared with the set of such one-step projections, exactly.
//! 2. **One level at a time.** Walking a single variable's bits, one bit per step, reaches the
//!    selected level in at most `max_level` steps, and every step moves the projected level by
//!    exactly one. This is the encoding's promise: it never jumps to the selected level.
//!
//! The exhaustive checks enumerate every valuation of every variable (at most 24 states), so
//! they are exact, and they need nothing from the environment: no corpus, no feature, no skip.

use std::collections::BTreeSet;
use std::collections::HashMap;

use biodivine_lib_io_logical::{
    ComparisonOperator, Condition, Level, LogicalModel, Term, UpdateFunction, Variable,
    VariableName,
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
    /// reading works: the encoding passes calls through unchanged, so the check must hold for
    /// every reading of a call, and the test picks one.
    CallAny,
}

enum Frame<'a> {
    Node(&'a Condition),
    Op { kind: OpKind, count: usize },
}

/// Evaluates a condition under `levels`, over an explicit stack.
fn evaluate(condition: &Condition, levels: &HashMap<&str, u32>) -> bool {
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
                        .get(variable.as_str())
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
/// or the default level when none holds.
fn selected_level(function: &UpdateFunction, levels: &HashMap<&str, u32>) -> Option<Level> {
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
fn enumerate_states(max_levels: &[(String, u32)]) -> Vec<HashMap<&str, u32>> {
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
                name.as_str(),
                u32::try_from(counter[index]).expect("a small level"),
            );
        }
        states.push(state);
        // Mixed-radix increment.
        let mut position = 0;
        while position < count {
            counter[position] += 1;
            if counter[position] < domains[position] {
                break;
            }
            counter[position] = 0;
            position += 1;
        }
    }
    states
}

// ---------------------------------------------------------------------------------------------
// The encoding of a test model, by the documented naming convention.
// ---------------------------------------------------------------------------------------------

/// One variable of the original model and how the encoding represents it.
struct Bits {
    name: String,
    maximum: u32,
    /// The encoded variable names: empty for a Boolean variable (which keeps its own name and
    /// function), and `x_b1..x_bm` for a variable of maximum `m` (the test models have no name
    /// collisions).
    variables: Vec<String>,
}

/// The encoding and the bit layout of every variable.
struct Encoding {
    model: LogicalModel,
    bits: Vec<Bits>,
}

impl Encoding {
    fn of(model: &LogicalModel) -> Encoding {
        let encoded = model.boolean_encoding();
        let bits = model
            .variables()
            .iter()
            .map(|variable| {
                let maximum = variable.max_level().value();
                let name = variable.identifier().as_str().to_owned();
                let variables = if maximum > 1 {
                    (1..=maximum)
                        .map(|level| format!("{name}_b{level}"))
                        .collect()
                } else {
                    vec![name.clone()]
                };
                Bits {
                    name,
                    maximum,
                    variables,
                }
            })
            .collect();
        Encoding {
            model: encoded,
            bits,
        }
    }

    /// The level of the variable `name` in the projected state `state` (the highest active bit).
    fn project(&self, name: &str, state: &HashMap<&str, u32>) -> u32 {
        let bits = self
            .bits
            .iter()
            .find(|bits| bits.name == name)
            .expect("the test knows every variable");
        let mut level = 0;
        for variable in &bits.variables {
            if *state
                .get(variable.as_str())
                .expect("the encoding sets every bit")
                > 0
            {
                level += 1;
            }
        }
        level
    }

    /// The canonical encoding of the original state `state`: the unary pattern, bits `1..=v` on.
    fn canonical(&self, state: &HashMap<&str, u32>) -> HashMap<&str, u32> {
        let mut encoded: HashMap<&str, u32> = HashMap::new();
        for bits in &self.bits {
            let value = *state
                .get(bits.name.as_str())
                .expect("the state covers every variable");
            for (index, variable) in bits.variables.iter().enumerate() {
                // The unary pattern: bit `k` is on exactly when `k <= value`.
                let on = value > u32::try_from(index).unwrap_or(u32::MAX);
                encoded.insert(variable.as_str(), u32::from(on));
            }
        }
        encoded
    }

    /// The new value of one encoded variable under the encoded state.
    fn update(&self, name: &str, state: &HashMap<&str, u32>) -> u32 {
        let variable = self
            .model
            .find_variable(&VariableName::new(name).expect("a name"))
            .expect("the encoding holds every encoded variable");
        selected_level(variable.update_function(), state)
            .map(|level| level.value())
            .expect("every encoded variable with a bit has an update function")
    }
}

/// A sorted, comparable form of a state.
fn sorted(state: &HashMap<&str, u32>) -> Vec<(String, u32)> {
    let mut entries: Vec<(String, u32)> = state
        .iter()
        .map(|(name, level)| ((*name).to_owned(), *level))
        .collect();
    entries.sort();
    entries
}

// ---------------------------------------------------------------------------------------------
// The exhaustive check.
// ---------------------------------------------------------------------------------------------

/// Checks the two documented properties in every state of `model`.
fn check_exhaustive(model: &LogicalModel) {
    let encoding = Encoding::of(model);
    // Every encoded variable is Boolean.
    for variable in encoding.model.variables() {
        assert_eq!(variable.max_level(), Level::new(1));
    }

    let max_levels: Vec<(String, u32)> = model
        .variables()
        .iter()
        .map(|variable| {
            (
                variable.identifier().as_str().to_owned(),
                variable.max_level().value(),
            )
        })
        .collect();

    for state in enumerate_states(&max_levels) {
        let encoded = encoding.canonical(&state);

        // The projection of the canonical encoding is the state itself.
        for bits in &encoding.bits {
            assert_eq!(
                encoding.project(&bits.name, &encoded),
                state[bits.name.as_str()]
            );
        }

        // The level the original model selects for every variable in one step. An input
        // (unknown function) keeps its level.
        let next: HashMap<&str, u32> = model
            .variables()
            .iter()
            .map(|variable| {
                let name = variable.identifier().as_str();
                let level = selected_level(variable.update_function(), &state)
                    .map(|level| level.value())
                    .unwrap_or_else(|| state[name]);
                (name, level)
            })
            .collect();

        // (1) Every single-bit successor of the canonical encoding, projected.
        let mut successors: BTreeSet<Vec<(String, u32)>> = BTreeSet::new();
        for variable in encoding.model.variables() {
            // An input keeps its level: it is never updated.
            if variable.update_function().is_unknown() {
                continue;
            }
            let name = variable.identifier().as_str().to_owned();
            let current = *encoded
                .get(name.as_str())
                .expect("every encoded variable is a bit");
            let new = encoding.update(&name, &encoded);
            if new != current {
                let mut stepped = encoded.clone();
                stepped.insert(name.as_str(), new);
                successors.insert(sorted(&stepped));
            }
        }
        let mut expected: BTreeSet<Vec<(String, u32)>> = BTreeSet::new();
        for bits in &encoding.bits {
            let current = state[bits.name.as_str()];
            let target = next[bits.name.as_str()];
            if target != current {
                // The original state with this variable moved one step, encoded: the unary
                // pattern of the moved level.
                let mut stepped_state = state.clone();
                stepped_state.insert(
                    bits.name.as_str(),
                    if target > current {
                        current + 1
                    } else {
                        current - 1
                    },
                );
                expected.insert(sorted(&encoding.canonical(&stepped_state)));
            }
        }
        assert_eq!(
            successors, expected,
            "the single-bit successors of the encoding, projected, must be exactly the one-step \
             moves of the original model in state {state:?}"
        );

        // (2) One level at a time: walking one variable's bits reaches the selected level in at
        // most `max_level` steps, one level per step.
        for bits in &encoding.bits {
            if bits.maximum < 2 {
                continue;
            }
            let target = next[bits.name.as_str()];
            let mut walked = encoded.clone();
            let mut level = state[bits.name.as_str()];
            let mut steps = 0;
            while level != target {
                // The lowest bit whose new value differs from its current one.
                let mut chosen = None;
                for variable in &bits.variables {
                    let current = *walked.get(variable.as_str()).expect("every bit is set");
                    let new = encoding.update(variable, &walked);
                    if new != current {
                        chosen = Some((variable.as_str(), new));
                        break;
                    }
                }
                let (variable, new) = chosen.unwrap_or_else(|| {
                    panic!("the variable must always be able to move one step toward its level")
                });
                walked.insert(variable, new);
                steps += 1;
                assert!(
                    steps <= usize::try_from(bits.maximum).unwrap_or(usize::MAX),
                    "the walk must finish within the maximum level"
                );
                let moved = encoding.project(&bits.name, &walked);
                let distance = i64::from(moved) - i64::from(level);
                assert!(
                    distance == 1 || distance == -1,
                    "every step of the walk moves the variable exactly one level, but the level \
                     went from {level} to {moved}"
                );
                level = moved;
            }
            assert_eq!(
                level, target,
                "the walk must reach the level the original model selects"
            );
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The hand-written test models. Levels up to 3, at most 6 encoded state bits each.
// ---------------------------------------------------------------------------------------------

fn name(text: &str) -> VariableName {
    VariableName::new(text).expect("a valid name")
}

fn comparison(variable: &str, operator: ComparisonOperator, level: u32) -> Condition {
    Condition::comparison(name(variable), operator, Level::new(level))
}

/// A Boolean input `a`, a variable `x` (maximum 3) and a variable `y` (maximum 2); `x` reads
/// `y`, so a condition mentions another multi-valued variable.
fn chain_model() -> LogicalModel {
    let mut model = LogicalModel::new();
    model.add_variable(Variable::new(name("a"))).unwrap();
    let mut x = Variable::new(name("x"));
    x.set_max_level(Level::new(3)).unwrap();
    model.add_variable(x).unwrap();
    let mut y = Variable::new(name("y"));
    y.set_max_level(Level::new(2)).unwrap();
    model.add_variable(y).unwrap();
    model
        .set_update_function(
            &name("x"),
            UpdateFunction::Specified {
                terms: vec![
                    Term::new(
                        Level::new(3),
                        comparison("a", ComparisonOperator::GreaterOrEqual, 1),
                    ),
                    Term::new(
                        Level::new(1),
                        comparison("y", ComparisonOperator::GreaterOrEqual, 1),
                    ),
                ],
                default_level: Level::new(0),
            },
        )
        .unwrap();
    model
        .set_update_function(
            &name("y"),
            UpdateFunction::Specified {
                terms: vec![Term::new(
                    Level::new(2),
                    comparison("a", ComparisonOperator::GreaterOrEqual, 1),
                )],
                default_level: Level::new(0),
            },
        )
        .unwrap();
    model
}

/// The S2 shape: `Cro` defined by `3: CI < 1`, `2: CI < 2`, `1: CI < 3` — all three conditions
/// hold at `CI = 0`, and the first matching term wins.
fn cro_model() -> LogicalModel {
    let mut model = LogicalModel::new();
    let mut ci = Variable::new(name("ci"));
    ci.set_max_level(Level::new(3)).unwrap();
    model.add_variable(ci).unwrap();
    let mut cro = Variable::new(name("cro"));
    cro.set_max_level(Level::new(3)).unwrap();
    model.add_variable(cro).unwrap();
    model
        .set_update_function(
            &name("cro"),
            UpdateFunction::Specified {
                terms: vec![
                    Term::new(Level::new(3), comparison("ci", ComparisonOperator::Less, 1)),
                    Term::new(Level::new(2), comparison("ci", ComparisonOperator::Less, 2)),
                    Term::new(Level::new(1), comparison("ci", ComparisonOperator::Less, 3)),
                ],
                default_level: Level::new(0),
            },
        )
        .unwrap();
    model
        .set_update_function(
            &name("ci"),
            UpdateFunction::Specified {
                terms: vec![Term::new(
                    Level::new(1),
                    comparison("cro", ComparisonOperator::GreaterOrEqual, 2),
                )],
                default_level: Level::new(0),
            },
        )
        .unwrap();
    model
}

/// The masking shape: `[0: A, 3: B]` — the first term selects level 0 whenever `A` holds, so
/// `A` must never let a higher bit turn on.
fn masking_model() -> LogicalModel {
    let mut model = LogicalModel::new();
    model.add_variable(Variable::new(name("a"))).unwrap();
    model.add_variable(Variable::new(name("b"))).unwrap();
    let mut x = Variable::new(name("x"));
    x.set_max_level(Level::new(3)).unwrap();
    model.add_variable(x).unwrap();
    model
        .set_update_function(
            &name("x"),
            UpdateFunction::Specified {
                terms: vec![
                    Term::new(
                        Level::new(0),
                        comparison("a", ComparisonOperator::GreaterOrEqual, 1),
                    ),
                    Term::new(
                        Level::new(3),
                        comparison("b", ComparisonOperator::GreaterOrEqual, 1),
                    ),
                ],
                default_level: Level::new(0),
            },
        )
        .unwrap();
    model
}

/// A default level above `0` and an initial level: `x` (maximum 2) starts at level 1 and rests
/// at level 1 unless `y` lifts it to 2.
fn default_model() -> LogicalModel {
    let mut model = LogicalModel::new();
    let mut y = Variable::new(name("y"));
    y.set_initial_level(Level::new(0)).unwrap();
    model.add_variable(y).unwrap();
    let mut x = Variable::new(name("x"));
    x.set_max_level(Level::new(2)).unwrap();
    x.set_initial_level(Level::new(1)).unwrap();
    model.add_variable(x).unwrap();
    model
        .set_update_function(
            &name("x"),
            UpdateFunction::Specified {
                terms: vec![Term::new(
                    Level::new(2),
                    comparison("y", ComparisonOperator::GreaterOrEqual, 1),
                )],
                default_level: Level::new(1),
            },
        )
        .unwrap();
    model
}

/// A condition with a call of an uninterpreted function, which the encoding passes through.
fn call_model() -> LogicalModel {
    let mut model = LogicalModel::new();
    model.add_variable(Variable::new(name("a"))).unwrap();
    let mut x = Variable::new(name("x"));
    x.set_max_level(Level::new(2)).unwrap();
    model.add_variable(x).unwrap();
    model
        .set_update_function(
            &name("x"),
            UpdateFunction::Specified {
                terms: vec![Term::new(
                    Level::new(2),
                    Condition::call(
                        "f",
                        vec![comparison("a", ComparisonOperator::GreaterOrEqual, 1)],
                    ),
                )],
                default_level: Level::new(0),
            },
        )
        .unwrap();
    model
}

// ---------------------------------------------------------------------------------------------
// The tests.
// ---------------------------------------------------------------------------------------------

#[test]
fn test_chain_model_moves_one_level_at_a_time_in_every_state() {
    check_exhaustive(&chain_model());
}

/// A Boolean variable whose condition names a multi-valued variable: the encoding reads the
/// condition through the bits of that variable, because the encoded model holds the bits and
/// not the variable — a condition left naming the multi-valued variable would name a variable
/// the encoded model does not hold, and read it as level 0.
#[test]
fn a_boolean_variable_naming_a_multi_valued_one_is_read_through_the_bits() {
    let mut model = LogicalModel::new();
    model.add_variable(Variable::new(name("a"))).unwrap();
    let mut x = Variable::new(name("x"));
    x.set_max_level(Level::new(3)).unwrap();
    model.add_variable(x).unwrap();
    model
        .set_update_function(
            &name("x"),
            UpdateFunction::Specified {
                terms: vec![Term::new(
                    Level::new(2),
                    comparison("a", ComparisonOperator::GreaterOrEqual, 1),
                )],
                default_level: Level::new(0),
            },
        )
        .unwrap();
    model.add_variable(Variable::new(name("b"))).unwrap();
    model
        .set_update_function(
            &name("b"),
            UpdateFunction::Specified {
                terms: vec![Term::new(
                    Level::new(1),
                    comparison("x", ComparisonOperator::GreaterOrEqual, 2),
                )],
                default_level: Level::new(0),
            },
        )
        .unwrap();

    let encoded = model.boolean_encoding();
    // Every condition of the encoded model names a variable the model holds.
    for variable in encoded.variables() {
        if let UpdateFunction::Specified { terms, .. } = variable.update_function() {
            for term in terms {
                assert_names_defined(term.condition(), &encoded);
            }
        }
    }
    // The bits of `x` are there, and `b` follows `x` at level 2 and more.
    assert!(encoded.find_variable(&name("x_b1")).is_some());
    assert!(encoded.find_variable(&name("x_b2")).is_some());
    assert!(encoded.find_variable(&name("x_b3")).is_some());
    check_exhaustive(&model);
}

/// Asserts that every comparison of a condition names a variable the model holds.
fn assert_names_defined(condition: &Condition, model: &LogicalModel) {
    match condition {
        Condition::Comparison { variable, .. } => assert!(
            model.find_variable(variable).is_some(),
            "the condition names `{variable}`, which the model does not hold"
        ),
        Condition::And(conditions) | Condition::Or(conditions) => {
            for condition in conditions {
                assert_names_defined(condition, model);
            }
        }
        Condition::Not(inner) => assert_names_defined(inner, model),
        Condition::Call { arguments, .. } => {
            for argument in arguments {
                assert_names_defined(argument, model);
            }
        }
        Condition::True | Condition::False => {}
    }
}

#[test]
fn test_cro_model_with_overlapping_terms_moves_one_level_at_a_time() {
    check_exhaustive(&cro_model());
}

#[test]
fn test_masking_model_moves_one_level_at_a_time_in_every_state() {
    check_exhaustive(&masking_model());
}

#[test]
fn test_default_model_with_a_nonzero_default_moves_one_level_at_a_time() {
    check_exhaustive(&default_model());
}

#[test]
fn test_call_model_moves_one_level_at_a_time_under_a_fixed_reading_of_the_call() {
    check_exhaustive(&call_model());
}

/// The advisor's shape `[0: A, 3: B]`: the earlier lower-level term `A` must be excluded from
/// the conditions of the higher bits. In the state `A` on, `B` off, the function selects level
/// `0`, so no bit of `x` can turn on — a plain disjunction of the terms at level `>= 1` would
/// let `A` alone lift the encoding.
#[test]
fn test_a_masked_lower_term_selects_no_higher_level() {
    let model = masking_model();
    let encoding = Encoding::of(&model);

    // The state A = 1, B = 0, x = 0: the first matching term selects level 0.
    let state: HashMap<&str, u32> = HashMap::from([("a", 1), ("b", 0), ("x", 0)]);
    let encoded = encoding.canonical(&state);
    for variable in ["x_b1", "x_b2", "x_b3"] {
        assert_eq!(
            encoding.update(variable, &encoded),
            0,
            "the bit {variable} must not turn on while the masked term selects level 0"
        );
    }
    // And the state stays: no bit turns on, so the level can never rise while A holds.
    for _ in 0..4 {
        for variable in ["x_b1", "x_b2", "x_b3"] {
            let new = encoding.update(variable, &encoded);
            assert_eq!(new, *encoded.get(variable).expect("the bit exists"));
        }
    }

    // The state A = 0, B = 1, x = 0: the function selects level 3, but only the lowest bit can
    // turn on in one step — one level at a time.
    let state: HashMap<&str, u32> = HashMap::from([("a", 0), ("b", 1), ("x", 0)]);
    let encoded = encoding.canonical(&state);
    assert_eq!(encoding.update("x_b1", &encoded), 1);
    assert_eq!(encoding.update("x_b2", &encoded), 0);
    assert_eq!(encoding.update("x_b3", &encoded), 0);
}

/// The initial level of a multi-valued variable becomes the unary initial pattern of its bits.
#[test]
fn test_initial_level_becomes_the_unary_pattern() {
    let model = default_model();
    let encoded = model.boolean_encoding();
    // `x` starts at level 1: bit 1 on, bit 2 off.
    let x_b1 = encoded
        .find_variable(&name("x_b1"))
        .expect("the bit exists")
        .initial_level()
        .expect("the initial level is carried");
    let x_b2 = encoded
        .find_variable(&name("x_b2"))
        .expect("the bit exists")
        .initial_level()
        .expect("the initial level is carried");
    assert_eq!(x_b1, Level::new(1));
    assert_eq!(x_b2, Level::new(0));
    // A variable without an initial level keeps its bits without one.
    let y = encoded.find_variable(&name("y")).expect("y stays");
    assert_eq!(y.initial_level(), Some(Level::new(0)));
}

/// Bit names avoid the names the model already holds: the bits of `x` cannot be `x_b1` and
/// `x_b2` when the model already has Boolean variables with those names.
#[test]
fn test_bit_names_avoid_collisions() {
    let mut model = LogicalModel::new();
    let mut x = Variable::new(name("x"));
    x.set_max_level(Level::new(2)).unwrap();
    model.add_variable(x).unwrap();
    model.add_variable(Variable::new(name("x_b1"))).unwrap();
    model.add_variable(Variable::new(name("x_b2"))).unwrap();

    let encoded = model.boolean_encoding();
    let names: Vec<&str> = encoded
        .variables()
        .iter()
        .map(|variable| variable.identifier().as_str())
        .collect();
    assert_eq!(names, ["x_b1_2", "x_b2_2", "x_b1", "x_b2"]);
    // The encoding is injective and every variable is Boolean.
    for variable in encoded.variables() {
        assert_eq!(variable.max_level(), Level::new(1));
    }
}

/// A chain of a hundred thousand nested negations inside a term of a multi-valued variable goes
/// through the encoding — and through the drop of the result — without overflowing the stack.
#[test]
fn test_a_deep_chain_survives_the_encoding() {
    let mut condition = Condition::True;
    for _ in 0..100_000 {
        condition = Condition::Not(Box::new(condition));
    }
    let mut model = LogicalModel::new();
    let mut x = Variable::new(name("x"));
    x.set_max_level(Level::new(2)).unwrap();
    model.add_variable(x).unwrap();
    model
        .set_update_function(
            &name("x"),
            UpdateFunction::Specified {
                terms: vec![Term::new(Level::new(2), condition)],
                default_level: Level::new(0),
            },
        )
        .unwrap();

    let encoded = model.boolean_encoding();
    let names: Vec<&str> = encoded
        .variables()
        .iter()
        .map(|variable| variable.identifier().as_str())
        .collect();
    assert_eq!(names, ["x_b1", "x_b2"]);
    // The encoded model clones, compares and drops without recursion.
    let copy = encoded.clone();
    assert_eq!(encoded, copy);
}
