//! Sets of states in which conditions hold.
//!
//! The sets are represented by binary decision diagrams (BDDs), whose size does not depend on the
//! number of states. No other module uses BDDs directly.
//!
//! A variable with the highest level `m` is represented by `m` bits, for the levels `m, ..., 1`. Its
//! level is the one of the first bit that is set, or zero when there is none. Every combination of
//! bits is therefore a valid state, and two conditions have the same BDD exactly when they hold in
//! the same states.

use crate::{
    ComparisonOperator, Condition, FunctionName, Level, LevelExpression, LogicalModel,
    UpdateFunction, Variable, VariableName,
};
use biodivine_lib_bdd::{
    Bdd, BddPartialValuation, BddPointer, BddVariable, BddVariableSet, op_function,
};
use cancel_this::{Cancelled, is_cancelled};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

/// The highest number of bits. This is the limit of the BDD library.
const MAX_BITS: usize = 1 << 15;

type Operator = fn(Option<bool>, Option<bool>) -> Option<bool>;

/// Why an analysis has no result.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Interrupted {
    /// A trigger of the `cancel_this` crate stopped it.
    Cancelled(Cancelled),
    /// It needs more steps than its limit.
    TooLarge,
}

impl From<Cancelled> for Interrupted {
    fn from(cancelled: Cancelled) -> Self {
        Self::Cancelled(cancelled)
    }
}

/// The highest levels of the variables and uninterpreted functions of a model.
pub(crate) struct MaxLevels<'a> {
    variables: HashMap<&'a VariableName, Level>,
    functions: HashMap<&'a FunctionName, Level>,
}

impl<'a> MaxLevels<'a> {
    pub(crate) fn new(model: &'a LogicalModel) -> Self {
        let variables = model.variables().iter();
        let functions = model.functions().iter();
        Self {
            variables: variables.map(|it| (it.name(), it.max_level())).collect(),
            functions: functions.map(|it| (it.name(), it.max_level())).collect(),
        }
    }

    pub(crate) fn of_variable(&self, name: &VariableName) -> Option<Level> {
        self.variables.get(name).copied()
    }

    /// The highest level of a variable or call, or `None` when it is not in the model.
    pub(crate) fn of(&self, expression: &LevelExpression) -> Option<Level> {
        match expression {
            LevelExpression::Variable(name) => self.of_variable(name),
            LevelExpression::Call { function, .. } => self.functions.get(function).copied(),
            LevelExpression::Condition(_) => Some(Level::ONE),
        }
    }
}

/// The bits of a variable, or of the result of an uninterpreted function.
struct Bits {
    /// The position of the bit for the highest level. The bits for the lower levels follow.
    start: usize,
    max_level: Level,
}

impl Bits {
    fn of_level(&self, level: Level) -> BddVariable {
        BddVariable::from_index(self.start + to_usize(self.max_level) - to_usize(level))
    }

    /// The values of the bits when the level is the given one.
    fn values(&self, level: Level) -> Vec<(BddVariable, bool)> {
        let levels = self.max_level.up_from_one();
        levels.map(|it| (self.of_level(it), it == level)).collect()
    }
}

fn to_usize(level: Level) -> usize {
    usize::try_from(level.value()).expect("levels are small")
}

/// A set of states, given by the levels of variables and the results of uninterpreted functions.
///
/// It can only be used with the [`StateSets`] that created it.
#[derive(Clone)]
pub(crate) struct StateSet(Bdd);

impl StateSet {
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_false()
    }
}

/// Creates and compares the sets of states for the conditions of one update function.
///
/// Every operation takes some *steps*, which limit its time and also the size of its result. When
/// all operations together need more steps than the limit, the result is
/// [`Interrupted::TooLarge`]. This does not depend on the speed of the computer.
pub(crate) struct StateSets<'a> {
    bdds: BddVariableSet,
    variables: BTreeMap<&'a VariableName, Bits>,
    /// The calls of uninterpreted functions, and also variables that are not in the model. A
    /// function has the same result for the same arguments, but nothing else is known about it.
    unknown: HashMap<&'a LevelExpression, Bits>,
    unknown_bits: Vec<BddVariable>,
    remaining_steps: usize,
}

impl<'a> StateSets<'a> {
    pub(crate) fn new(
        levels: &MaxLevels<'_>,
        function: &'a UpdateFunction,
        max_steps: usize,
    ) -> Result<Self, Interrupted> {
        let mut variables = BTreeMap::new();
        let mut unknown = HashMap::new();
        let mut unknown_bits = Vec::new();
        let mut count = 0;
        // The bits are in the order in which the conditions use the variables. These that are close
        // to each other are often related, which keeps the BDDs small.
        for term in function.terms() {
            visit_compared(term.condition(), &mut |expression| {
                let max_level = levels.of(expression);
                let bits = Bits {
                    start: count,
                    max_level: max_level.unwrap_or(Variable::HIGHEST_MAX_LEVEL),
                };
                let size = to_usize(bits.max_level);
                match expression {
                    LevelExpression::Variable(name) if max_level.is_some() => {
                        if variables.contains_key(name) {
                            return;
                        }
                        variables.insert(name, bits);
                    }
                    _ => {
                        if unknown.contains_key(expression) {
                            return;
                        }
                        unknown.insert(expression, bits);
                        if count + size <= MAX_BITS {
                            unknown_bits.extend((count..count + size).map(BddVariable::from_index));
                        }
                    }
                }
                count += size;
            });
        }
        if count > MAX_BITS {
            return Err(Interrupted::TooLarge);
        }
        let count = u16::try_from(count).expect("lower than the limit");
        Ok(Self {
            bdds: BddVariableSet::new_anonymous(count),
            variables,
            unknown,
            unknown_bits,
            remaining_steps: max_steps,
        })
    }

    /// Whether the conditions use an uninterpreted function, or something that is not in the model.
    pub(crate) fn has_unknown(&self) -> bool {
        !self.unknown.is_empty()
    }

    pub(crate) fn empty(&self) -> StateSet {
        StateSet(self.bdds.mk_false())
    }

    /// The states in which the condition holds.
    pub(crate) fn satisfying(&mut self, condition: &Condition) -> Result<StateSet, Interrupted> {
        Ok(StateSet(match condition {
            Condition::True => self.bdds.mk_true(),
            Condition::False => self.bdds.mk_false(),
            Condition::Comparison {
                expression,
                operator,
                level,
            } => return self.compare(expression, *operator, *level),
            Condition::And(parts) => self.combine(parts, op_function::and, self.bdds.mk_true())?,
            Condition::Or(parts) => self.combine(parts, op_function::or, self.bdds.mk_false())?,
            Condition::Not(inner) => {
                let inner = self.satisfying(inner)?;
                return self.complement(&inner);
            }
        }))
    }

    fn compare(
        &mut self,
        expression: &LevelExpression,
        operator: ComparisonOperator,
        level: Level,
    ) -> Result<StateSet, Interrupted> {
        let bits = match expression {
            LevelExpression::Variable(name) => self.variables.get(name),
            LevelExpression::Call { .. } => None,
            LevelExpression::Condition(condition) => {
                let holds = [Level::ZERO, Level::ONE].map(|it| operator.holds(it, level));
                return match holds {
                    [false, false] => Ok(StateSet(self.bdds.mk_false())),
                    [false, true] => self.satisfying(condition),
                    [true, false] => {
                        let set = self.satisfying(condition)?;
                        self.complement(&set)
                    }
                    [true, true] => Ok(StateSet(self.bdds.mk_true())),
                };
            }
        };
        let bits = bits.or_else(|| self.unknown.get(expression));
        let bits = bits.expect("all expressions have bits");
        let next = Level::new(level.value().saturating_add(1));
        let set = match operator {
            ComparisonOperator::GreaterOrEqual => self.at_least(bits, level),
            ComparisonOperator::Greater => self.at_least(bits, next),
            ComparisonOperator::Less => self.at_least(bits, level).not(),
            ComparisonOperator::LessOrEqual => self.at_least(bits, next).not(),
            ComparisonOperator::Equal if level > bits.max_level => self.bdds.mk_false(),
            ComparisonOperator::Equal => {
                let mut values = bits.values(level);
                // The bits for the lower levels have no effect.
                values.retain(|(bit, _)| level == Level::ZERO || *bit <= bits.of_level(level));
                let values = BddPartialValuation::from_values(&values);
                self.bdds.mk_conjunctive_clause(&values)
            }
        };
        self.use_steps(set.size())?;
        Ok(StateSet(set))
    }

    /// The states in which the level given by the bits is at least `level`.
    fn at_least(&self, bits: &Bits, level: Level) -> Bdd {
        if level == Level::ZERO {
            return self.bdds.mk_true();
        }
        let levels = bits.max_level.up_from_one().filter(|it| *it >= level);
        let values: Vec<_> = levels.map(|it| (bits.of_level(it), true)).collect();
        let values = BddPartialValuation::from_values(&values);
        self.bdds.mk_disjunctive_clause(&values)
    }

    /// Combines neighbors until there is only one set. This is much faster than to add the parts one
    /// after another to a set that is already large.
    fn combine(
        &mut self,
        parts: &[Condition],
        operator: Operator,
        neutral: Bdd,
    ) -> Result<Bdd, Interrupted> {
        let sets = parts.iter().map(|it| Ok(self.satisfying(it)?.0));
        let mut sets = sets.collect::<Result<Vec<Bdd>, Interrupted>>()?;
        while sets.len() > 1 {
            let pairs = sets.chunks(2).map(|pair| match pair {
                [first, second] => self.apply(first, second, operator),
                rest => Ok(rest[0].clone()),
            });
            sets = pairs.collect::<Result<_, _>>()?;
        }
        Ok(sets.pop().unwrap_or(neutral))
    }

    pub(crate) fn union(
        &mut self,
        first: &StateSet,
        second: &StateSet,
    ) -> Result<StateSet, Interrupted> {
        Ok(StateSet(self.apply(
            &first.0,
            &second.0,
            op_function::or,
        )?))
    }

    pub(crate) fn intersection(
        &mut self,
        first: &StateSet,
        second: &StateSet,
    ) -> Result<StateSet, Interrupted> {
        Ok(StateSet(self.apply(
            &first.0,
            &second.0,
            op_function::and,
        )?))
    }

    /// The states that are not in the set.
    pub(crate) fn complement(&mut self, set: &StateSet) -> Result<StateSet, Interrupted> {
        self.use_steps(set.0.size())?;
        Ok(StateSet(set.0.not()))
    }

    /// The states that are in the first set, but not in the second one.
    pub(crate) fn difference(
        &mut self,
        first: &StateSet,
        second: &StateSet,
    ) -> Result<StateSet, Interrupted> {
        Ok(StateSet(self.apply(
            &first.0,
            &second.0,
            op_function::and_not,
        )?))
    }

    /// Whether no state is in both sets.
    pub(crate) fn are_disjoint(
        &mut self,
        first: &StateSet,
        second: &StateSet,
    ) -> Result<bool, Interrupted> {
        Ok(!self.has_result(&first.0, &second.0, op_function::and)?)
    }

    /// Whether the first set only has states that are also in the second one.
    pub(crate) fn is_subset(
        &mut self,
        first: &StateSet,
        second: &StateSet,
    ) -> Result<bool, Interrupted> {
        Ok(!self.has_result(&first.0, &second.0, op_function::and_not)?)
    }

    /// The states that are in the set when the level of the variable is replaced by `level`.
    pub(crate) fn with_level(
        &mut self,
        set: &StateSet,
        variable: &VariableName,
        level: Level,
    ) -> Result<StateSet, Interrupted> {
        self.use_steps(set.0.size())?;
        Ok(match self.variables.get(variable) {
            Some(bits) => StateSet(set.0.restrict(&bits.values(level))),
            None => set.clone(),
        })
    }

    /// The levels of variables for which the state is in the set, whatever the levels of the others
    /// and the results of the uninterpreted functions are. `None` when there are no such levels.
    pub(crate) fn find_state(
        &mut self,
        set: &StateSet,
    ) -> Result<Option<Vec<(VariableName, Level)>>, Interrupted> {
        let mut set = set.0.clone();
        for bit in self.unknown_bits.clone() {
            self.use_steps(set.size())?;
            let [zero, one] = [false, true].map(|value| set.restrict(&[(bit, value)]));
            set = self.apply(&zero, &one, op_function::and)?;
        }
        self.use_steps(set.size())?;
        let Some(bits) = shortest_path(&set) else {
            return Ok(None);
        };
        let state = self.variables.iter().filter_map(|(name, it)| {
            let is_used = |level: &Level| bits.contains_key(&it.of_level(*level));
            it.max_level.up_from_one().find(is_used)?;
            // The bits that are not on the path can have any value, so they are not set here.
            let is_set = |level: &Level| bits.get(&it.of_level(*level)) == Some(&true);
            let level = it.max_level.up_from_one().rev().find(is_set);
            Some(((*name).clone(), level.unwrap_or(Level::ZERO)))
        });
        Ok(Some(state.collect()))
    }

    fn apply(&mut self, first: &Bdd, second: &Bdd, operator: Operator) -> Result<Bdd, Interrupted> {
        self.has_result(first, second, operator)?;
        Ok(Bdd::binary_op(first, second, operator))
    }

    /// Whether the result of the operation is not empty. This counts the steps of the operation without
    /// its result, so it never needs much memory when the limit is reached.
    fn has_result(
        &mut self,
        first: &Bdd,
        second: &Bdd,
        operator: Operator,
    ) -> Result<bool, Interrupted> {
        is_cancelled!()?;
        let result = Bdd::check_binary_op(self.remaining_steps, first, second, operator);
        let (has_result, steps) = result.ok_or(Interrupted::TooLarge)?;
        self.use_steps(steps.max(first.size()).max(second.size()))?;
        Ok(has_result)
    }

    fn use_steps(&mut self, count: usize) -> Result<(), Interrupted> {
        let remaining = self.remaining_steps.checked_sub(count);
        // Nothing else is possible when the limit is reached, even if it needs fewer steps.
        self.remaining_steps = remaining.unwrap_or(0);
        remaining.map(|_| ()).ok_or(Interrupted::TooLarge)
    }
}

/// Calls `visit` for the variables and calls that are compared with a level. This does not include
/// the arguments of calls.
fn visit_compared<'a>(condition: &'a Condition, visit: &mut impl FnMut(&'a LevelExpression)) {
    match condition {
        Condition::Comparison {
            expression: LevelExpression::Condition(inner),
            ..
        } => visit_compared(inner, visit),
        Condition::Comparison { expression, .. } => visit(expression),
        _ => {
            for child in condition.children() {
                visit_compared(child, visit);
            }
        }
    }
}

/// The values of the fewest bits that decide that a BDD is true.
fn shortest_path(bdd: &Bdd) -> Option<BTreeMap<BddVariable, bool>> {
    let root = bdd.root_pointer();
    // For each node, the previous one and the value of its bit.
    let mut previous: HashMap<BddPointer, (BddPointer, bool)> = HashMap::new();
    let mut seen = HashSet::from([root]);
    let mut queue = VecDeque::from([root]);
    while let Some(node) = queue.pop_front() {
        if node.is_one() {
            let mut result = BTreeMap::new();
            let mut node = node;
            while let Some((parent, value)) = previous.get(&node) {
                result.insert(bdd.var_of(*parent), *value);
                node = *parent;
            }
            return Some(result);
        }
        if node.is_zero() {
            continue;
        }
        for (next, value) in [
            (bdd.low_link_of(node), false),
            (bdd.high_link_of(node), true),
        ] {
            if seen.insert(next) {
                previous.insert(next, (node, value));
                queue.push_back(next);
            }
        }
    }
    None
}
