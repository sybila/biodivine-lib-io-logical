//! Sets of states in which conditions hold.
//!
//! The sets are represented by binary decision diagrams (BDDs), whose size does not depend on the
//! number of states. No other module uses BDDs directly.
//!
//! A variable with the highest level `m` is represented by `m` bits, for the levels `m, ..., 1`. Its
//! level is the one of the first bit that is set, or zero when there is none. Every combination of
//! bits is therefore a valid state, and two conditions have the same BDD exactly when they hold in
//! the same states.

mod simple_functions;

use self::simple_functions::SimpleFunctions;
use crate::{
    ComparisonOperator, Condition, FunctionName, FunctionSymbol, Level, LevelExpression,
    LogicalModel, Variable, VariableName,
};
use biodivine_lib_bdd::{Bdd, BddPartialValuation, BddVariable, op_function};
use cancel_this::{Cancelled, is_cancelled};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// The highest number of bits, which is close to the limit of the BDD library. All BDDs have this
/// number, so it is not necessary to know how many are used. The other bits have no cost.
const MAX_BITS: u16 = 1 << 15;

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

/// The highest levels of the variables of a model, and its uninterpreted functions.
pub(crate) struct MaxLevels<'a> {
    variables: HashMap<&'a VariableName, Level>,
    functions: HashMap<&'a FunctionName, &'a FunctionSymbol>,
}

impl<'a> MaxLevels<'a> {
    pub(crate) fn new(model: &'a LogicalModel) -> Self {
        let variables = model.variables().iter();
        let functions = model.functions().iter();
        Self {
            variables: variables.map(|it| (it.name(), it.max_level())).collect(),
            functions: functions.map(|it| (it.name(), it)).collect(),
        }
    }

    pub(crate) fn of_variable(&self, name: &VariableName) -> Option<Level> {
        self.variables.get(name).copied()
    }

    /// The declaration of an uninterpreted function.
    pub(crate) fn function(&self, name: &FunctionName) -> Option<&'a FunctionSymbol> {
        self.functions.get(name).copied()
    }

    /// The highest level of a variable or call, or `None` when it is not in the model.
    pub(crate) fn of(&self, expression: &LevelExpression) -> Option<Level> {
        match expression {
            LevelExpression::Variable(name) => self.of_variable(name),
            LevelExpression::Call { function, .. } => {
                self.function(function).map(FunctionSymbol::max_level)
            }
            LevelExpression::Condition(_) => Some(Level::ONE),
        }
    }
}

/// The bits of a variable, or of the result of an uninterpreted function.
#[derive(Clone, Copy)]
struct Bits {
    /// The position of the bit for the highest level. The bits for the lower levels follow.
    start: usize,
    max_level: Level,
}

impl Bits {
    fn of_level(&self, level: Level) -> BddVariable {
        BddVariable::from_index(self.start + to_usize(self.max_level) - to_usize(level))
    }

    fn all(&self) -> impl Iterator<Item = BddVariable> {
        self.max_level.up_from_one().map(|it| self.of_level(it))
    }

    /// The values of the bits when the level is the given one.
    fn values(&self, level: Level) -> Vec<(BddVariable, bool)> {
        let levels = self.max_level.up_from_one();
        levels.map(|it| (self.of_level(it), it == level)).collect()
    }

    /// The states in which the level given by the bits is at least `level`.
    fn at_least(&self, level: Level) -> Bdd {
        if level == Level::ZERO {
            return Bdd::mk_true(MAX_BITS);
        }
        let levels = self.max_level.up_from_one().filter(|it| *it >= level);
        let values: Vec<_> = levels.map(|it| (self.of_level(it), true)).collect();
        let values = BddPartialValuation::from_values(&values);
        Bdd::mk_disjunctive_clause(MAX_BITS, &values)
    }
}

fn to_usize(level: Level) -> usize {
    usize::try_from(level.value()).expect("levels are small")
}

/// A set of states, given by the levels of variables and the results of uninterpreted functions.
///
/// It can only be used with the [`StateSetManager`] that created it.
#[derive(Clone)]
pub(crate) struct StateSet(Bdd);

impl StateSet {
    pub(crate) fn empty() -> Self {
        Self(Bdd::mk_false(MAX_BITS))
    }

    /// All states.
    pub(crate) fn full() -> Self {
        Self(Bdd::mk_true(MAX_BITS))
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_false()
    }

    /// The states that are not in the set. This takes no steps, because the result is as large as the
    /// set, whose steps were already counted.
    pub(crate) fn complement(&self) -> Self {
        Self(self.0.not())
    }
}

/// A selection of the uninterpreted functions whose results are used in some sets.
pub(crate) struct UnknownResults(BTreeSet<BddVariable>);

/// Creates and compares the sets of states for the conditions of one update function.
///
/// Every operation of the manager takes some *steps*, which limit its time and also the size of its
/// result. When all operations together need more steps than the limit, the result is
/// [`Interrupted::TooLarge`]. This does not depend on the speed of the computer.
pub(crate) struct StateSetManager<'a> {
    levels: &'a MaxLevels<'a>,
    variables: BTreeMap<VariableName, Bits>,
    /// The calls of uninterpreted functions, and also variables that are not in the model. A
    /// function has the same result for the same arguments, but nothing else is known about it.
    unknown: HashMap<LevelExpression, Bits>,
    /// Set when the uninterpreted functions are replaced by simple ones.
    simple_functions: Option<SimpleFunctions>,
    used_bits: usize,
    remaining_steps: usize,
}

impl<'a> StateSetManager<'a> {
    pub(crate) fn new(levels: &'a MaxLevels<'a>, max_steps: usize) -> Self {
        Self {
            levels,
            variables: BTreeMap::new(),
            unknown: HashMap::new(),
            simple_functions: None,
            used_bits: 0,
            remaining_steps: max_steps,
        }
    }

    /// Creates a manager that replaces all uninterpreted functions by simple ones. Each set then
    /// describes pairs of a state and a choice of these functions. All functions must be declared.
    pub(crate) fn with_simple_functions(levels: &'a MaxLevels<'a>, max_steps: usize) -> Self {
        Self {
            simple_functions: Some(SimpleFunctions::default()),
            ..Self::new(levels, max_steps)
        }
    }

    /// The number of steps until the limit is reached.
    pub(crate) fn remaining_steps(&self) -> usize {
        self.remaining_steps
    }

    /// The bits of a variable or call. They are in the order of the first use. Variables that are used
    /// close to each other are often related, which keeps the BDDs small.
    fn bits_of(&mut self, expression: &LevelExpression) -> Result<Bits, Interrupted> {
        let known = match expression {
            LevelExpression::Variable(name) => self.variables.get(name),
            _ => None,
        };
        if let Some(bits) = known.or_else(|| self.unknown.get(expression)) {
            return Ok(*bits);
        }
        let max_level = self.levels.of(expression);
        let bits = self.new_bits(max_level.unwrap_or(Variable::HIGHEST_MAX_LEVEL))?;
        match expression {
            LevelExpression::Variable(name) if max_level.is_some() => {
                self.variables.insert(name.clone(), bits);
            }
            _ => _ = self.unknown.insert(expression.clone(), bits),
        }
        Ok(bits)
    }

    fn new_bits(&mut self, max_level: Level) -> Result<Bits, Interrupted> {
        let start = self.used_bits;
        self.used_bits += to_usize(max_level);
        if self.used_bits > usize::from(MAX_BITS) {
            return Err(Interrupted::TooLarge);
        }
        Ok(Bits { start, max_level })
    }

    /// The highest level of a variable, or `None` when it is not in the model.
    pub(crate) fn max_level(&self, variable: &VariableName) -> Option<Level> {
        self.levels.of_variable(variable)
    }

    /// Whether the conditions use an uninterpreted function, or something that is not in the model.
    pub(crate) fn has_unknown(&self) -> bool {
        !self.unknown.is_empty()
    }

    /// The states in which the condition holds.
    pub(crate) fn satisfying(&mut self, condition: &Condition) -> Result<StateSet, Interrupted> {
        match condition {
            Condition::True => Ok(StateSet::full()),
            Condition::False => Ok(StateSet::empty()),
            Condition::Comparison {
                expression,
                operator,
                level,
            } => self.compare(expression, *operator, *level),
            Condition::And(parts) => {
                let sets = self.all_satisfying(parts)?;
                let combined = self.combine(sets, Self::intersection)?;
                Ok(combined.unwrap_or_else(StateSet::full))
            }
            Condition::Or(parts) => {
                let sets = self.all_satisfying(parts)?;
                let combined = self.combine(sets, Self::union)?;
                Ok(combined.unwrap_or_else(StateSet::empty))
            }
            Condition::Not(inner) => Ok(self.satisfying(inner)?.complement()),
        }
    }

    fn all_satisfying(&mut self, conditions: &[Condition]) -> Result<Vec<StateSet>, Interrupted> {
        conditions.iter().map(|it| self.satisfying(it)).collect()
    }

    fn compare(
        &mut self,
        expression: &LevelExpression,
        operator: ComparisonOperator,
        level: Level,
    ) -> Result<StateSet, Interrupted> {
        if let LevelExpression::Condition(condition) = expression {
            let holds = [Level::ZERO, Level::ONE].map(|it| operator.holds(it, level));
            return match holds {
                [false, false] => Ok(StateSet::empty()),
                [false, true] => self.satisfying(condition),
                [true, false] => Ok(self.satisfying(condition)?.complement()),
                [true, true] => Ok(StateSet::full()),
            };
        }
        if let LevelExpression::Call {
            function,
            arguments,
        } = expression
            && self.simple_functions.is_some()
        {
            return self.compare_simple(function, arguments, operator, level);
        }
        let bits = self.bits_of(expression)?;
        let next = Level::new(level.value().saturating_add(1));
        let set = match operator {
            ComparisonOperator::GreaterOrEqual => bits.at_least(level),
            ComparisonOperator::Greater => bits.at_least(next),
            ComparisonOperator::Less => bits.at_least(level).not(),
            ComparisonOperator::LessOrEqual => bits.at_least(next).not(),
            ComparisonOperator::Equal if level > bits.max_level => Bdd::mk_false(MAX_BITS),
            ComparisonOperator::Equal => {
                let mut values = bits.values(level);
                // The bits for the lower levels have no effect.
                values.retain(|(bit, _)| level == Level::ZERO || *bit <= bits.of_level(level));
                let values = BddPartialValuation::from_values(&values);
                Bdd::mk_conjunctive_clause(MAX_BITS, &values)
            }
        };
        self.use_steps(set.size())?;
        Ok(StateSet(set))
    }

    /// Combines neighbors until there is only one set, or `None` when there are no sets. This is much
    /// faster than to add them one after another to a set that is already large.
    fn combine(
        &mut self,
        mut sets: Vec<StateSet>,
        operation: fn(&mut Self, &StateSet, &StateSet) -> Result<StateSet, Interrupted>,
    ) -> Result<Option<StateSet>, Interrupted> {
        while sets.len() > 1 {
            let pairs = sets.chunks(2).map(|pair| match pair {
                [first, second] => operation(self, first, second),
                rest => Ok(rest[0].clone()),
            });
            sets = pairs.collect::<Result<_, _>>()?;
        }
        Ok(sets.pop())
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
        let unknown = UnknownResults(self.unknown.values().flat_map(Bits::all).collect());
        let set = self.for_all(set, &unknown)?.0;
        self.use_steps(set.size())?;
        // This sets the fewest bits, so the state is short.
        let Some(bits) = set.most_free_clause() else {
            return Ok(None);
        };
        let state = self.variables.iter().filter_map(|(name, it)| {
            let is_used = |level: &Level| bits.has_value(it.of_level(*level));
            it.max_level.up_from_one().find(is_used)?;
            // The bits that are not in the clause can have any value, so they are not set here.
            let is_set = |level: &Level| bits.get_value(it.of_level(*level)) == Some(true);
            let level = it.max_level.up_from_one().rev().find(is_set);
            Some((name.clone(), level.unwrap_or(Level::ZERO)))
        });
        Ok(Some(state.collect()))
    }

    /// The results of the calls whose arguments use the variable, and the results of all other calls.
    pub(crate) fn split_unknown(&self, variable: &VariableName) -> [UnknownResults; 2] {
        let uses_variable = |call: &LevelExpression| {
            let mut result = false;
            call.visit(&mut |it| {
                result |= matches!(it, LevelExpression::Variable(name) if name == variable);
            });
            result
        };
        let calls = self.unknown.iter();
        let (using, other): (Vec<_>, Vec<_>) = calls.partition(|(call, _)| uses_variable(call));
        [using, other].map(|calls| {
            let bits = calls.into_iter().flat_map(|(_, bits)| bits.all());
            UnknownResults(bits.collect())
        })
    }

    /// The states that are in the set for all values of the given results.
    pub(crate) fn for_all(
        &mut self,
        set: &StateSet,
        results: &UnknownResults,
    ) -> Result<StateSet, Interrupted> {
        self.eliminate(set, &results.0, op_function::and)
    }

    /// The states that are in the set for at least one value of the given results.
    pub(crate) fn for_any(
        &mut self,
        set: &StateSet,
        results: &UnknownResults,
    ) -> Result<StateSet, Interrupted> {
        self.eliminate(set, &results.0, op_function::or)
    }

    /// The choices of simple functions for which at least one state is in the set. The result does not
    /// depend on the state.
    pub(crate) fn for_any_state(&mut self, set: &StateSet) -> Result<StateSet, Interrupted> {
        let bits = self.variables.values().flat_map(Bits::all).collect();
        self.eliminate(set, &bits, op_function::or)
    }

    fn eliminate(
        &mut self,
        set: &StateSet,
        bits: &BTreeSet<BddVariable>,
        operator: Operator,
    ) -> Result<StateSet, Interrupted> {
        let mut set = set.0.clone();
        if bits.is_empty() {
            return Ok(StateSet(set));
        }
        self.use_steps(set.size())?;
        let used = set.support_set();
        for bit in bits.iter().filter(|it| used.contains(it)) {
            self.use_steps(set.size())?;
            let [zero, one] = [false, true].map(|value| set.restrict(&[(*bit, value)]));
            set = self.apply(&zero, &one, operator)?;
        }
        Ok(StateSet(set))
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
