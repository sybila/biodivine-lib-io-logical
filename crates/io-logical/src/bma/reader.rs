//! Reads the arithmetic update functions of the format as conditions.

use crate::conversion::boolean::{Expansion, TooLarge};
use crate::{Condition, Level, VariableName};
use biodivine_lib_io_bma::update_function::{
    AggregateFn, ArithOp, BmaExpressionNodeData as Node, BmaUpdateFunction, EvaluationError,
    Literal,
};
use biodivine_lib_io_bma::{BmaVariable, Decimal};
use biodivine_lib_io_core::Expression;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// A number that depends on the levels of variables.
pub(super) struct Steps {
    pub(super) lowest: Decimal,
    /// The other possible values in increasing order. Each has the condition that the number is at
    /// least this value.
    pub(super) higher: Vec<(Decimal, Condition)>,
}

impl Steps {
    fn constant(value: Decimal) -> Self {
        Self::new(value, [])
    }

    /// The values must be in increasing order. When a value repeats, only the first one is used.
    fn new(lowest: Decimal, higher: impl IntoIterator<Item = (Decimal, Condition)>) -> Self {
        let mut result = Self {
            lowest,
            higher: Vec::new(),
        };
        for (value, condition) in higher {
            let last = result.higher.last_mut();
            if value == last.as_ref().map_or(result.lowest, |(last, _)| *last) {
                continue;
            }
            match (condition, last) {
                (Condition::False, _) => break,
                (Condition::True, _) => result = Self::new(value, []),
                // The number is never equal to the last value.
                (condition, Some((last, same))) if condition == *same => *last = value,
                (condition, _) => result.higher.push((value, condition)),
            }
        }
        result
    }

    fn len(&self) -> usize {
        1 + self.higher.len()
    }

    fn value(&self, position: usize) -> Decimal {
        match position.checked_sub(1) {
            None => self.lowest,
            Some(position) => self.higher[position].0,
        }
    }

    /// Whether sums of the values are exact. Decimal numbers have at least 28 digits, but for
    /// example 1/3 is rounded.
    fn has_short_values(&self) -> bool {
        let limit = Decimal::from(1_000_000_000);
        let mut values = (0..self.len()).map(|it| self.value(it));
        values.all(|it| it.scale() < 10 && it.abs() < limit)
    }

    /// The condition that the number is at least the value at the given position.
    fn reaches(&self, position: usize, expansion: &mut Expansion) -> Result<Condition, TooLarge> {
        match position.checked_sub(1) {
            None => Ok(Condition::True),
            Some(position) => match self.higher.get(position) {
                Some((_, condition)) => expansion.repeat(condition),
                None => Ok(Condition::False),
            },
        }
    }
}

/// The number of conditions in this one, and their depth.
fn measure(condition: &Condition) -> (usize, usize) {
    let mut result = (1, 0);
    for child in condition.children() {
        let (size, depth) = measure(child);
        result = (result.0 + size, result.1.max(depth));
    }
    (result.0, result.1 + 1)
}

/// Why an update function cannot be read.
pub(super) enum Problem {
    TooLarge,
    Evaluation(EvaluationError),
}

impl From<TooLarge> for Problem {
    fn from(_: TooLarge) -> Self {
        Problem::TooLarge
    }
}

impl From<EvaluationError> for Problem {
    fn from(error: EvaluationError) -> Self {
        Problem::Evaluation(error)
    }
}

pub(super) struct Reader<'a> {
    pub(super) variables: HashMap<u32, (&'a BmaVariable, VariableName)>,
    pub(super) expansion: Expansion,
}

impl Reader<'_> {
    /// When a function combines the same variable several times, it is evaluated for all levels if
    /// this needs at most so many evaluated operators.
    const TABLE_LIMIT: usize = 1 << 16;

    /// So many simple steps, such as comparisons, take less time than creating one condition.
    const FAST_STEPS: usize = 64;

    /// Finds the levels that a function can select for the variable `target`. All variables of the
    /// function must exist.
    pub(super) fn read(
        &mut self,
        function: &BmaUpdateFunction,
        target: &BmaVariable,
    ) -> Result<Steps, Problem> {
        let nodes = post_order(function);
        let variables = function.collect_variables();
        let is_variable =
            |(node, _): &&(&Node, usize)| matches!(node, Node::Terminal(Literal::Var(_)));
        let has_repetition = nodes.iter().filter(is_variable).count() > variables.len();

        // Operators see their operands as independent. When they are not, the result is correct, but
        // it can be much longer than necessary.
        let ranges = variables.iter().map(|id| self.variables[id].0.range());
        let sizes = ranges.map(|(low, high)| to_usize(high - low) + 1);
        let table_size = sizes.fold(nodes.len(), usize::saturating_mul);
        let is_small = table_size <= Self::TABLE_LIMIT;
        let has_arithmetic = nodes.iter().any(|(node, _)| combines_values(node));
        let result = if has_repetition && has_arithmetic && is_small {
            self.read_table(function, &variables, table_size, target)?
        } else {
            match self.read_nodes(&nodes, target) {
                // The operands for which the evaluation fails may be impossible together.
                Err(Problem::Evaluation(_)) if has_repetition && is_small => {
                    self.read_table(function, &variables, table_size, target)?
                }
                Err(Problem::Evaluation(error))
                    if has_repetition
                        && !matches!(error, EvaluationError::EmptyAggregation { .. }) =>
                {
                    return Err(Problem::TooLarge);
                }
                other => other?,
            }
        };
        let normalize =
            |values: &[Decimal]| Ok(Decimal::from(target.normalize_output_level(values[0])));
        self.apply(vec![result], normalize)
    }

    /// Evaluates the whole function for all levels of its variables.
    fn read_table(
        &mut self,
        function: &BmaUpdateFunction,
        variables: &BTreeSet<u32>,
        table_size: usize,
        target: &BmaVariable,
    ) -> Result<Steps, Problem> {
        self.expansion.spend(table_size / Self::FAST_STEPS)?;
        let mut arguments = Vec::new();
        for id in variables {
            arguments.push(self.read_variable(*id, target)?);
        }
        self.apply(arguments, |values| {
            let values = variables.iter().copied().zip(values.iter().copied());
            let value = function.evaluate_raw(&values.collect())?;
            Ok(Decimal::from(target.normalize_output_level(value)))
        })
    }

    /// Reads one operator after another.
    fn read_nodes(
        &mut self,
        nodes: &[(&Node, usize)],
        target: &BmaVariable,
    ) -> Result<Steps, Problem> {
        let mut stack: Vec<Steps> = Vec::new();
        for (node, count) in nodes {
            let arguments = stack.split_off(stack.len() - count);
            let result = match node {
                Node::Terminal(Literal::Const(value)) => Steps::constant(Decimal::from(*value)),
                Node::Terminal(Literal::Var(id)) => self.read_variable(*id, target)?,
                Node::Unary(operator, _) => self.evaluate(
                    &BmaUpdateFunction::mk_unary(*operator, &operand(0)),
                    arguments,
                )?,
                Node::Arithmetic(operator, _, _) => self.arithmetic(*operator, arguments)?,
                Node::Aggregation(function, _) if arguments.is_empty() => {
                    let function = function.to_string();
                    return Err(EvaluationError::EmptyAggregation { function }.into());
                }
                Node::Aggregation(AggregateFn::Avg, _) => self.average(arguments)?,
                Node::Aggregation(AggregateFn::Min, _) => {
                    self.extreme(arguments, Condition::and)?
                }
                Node::Aggregation(AggregateFn::Max, _) => self.extreme(arguments, Condition::or)?,
            };
            self.check_depth(&result)?;
            stack.push(result);
        }
        Ok(stack.pop().expect("the last node is the whole function"))
    }

    /// Conditions are used by recursive functions, so their depth must be limited.
    fn check_depth(&mut self, steps: &Steps) -> Result<(), TooLarge> {
        let mut total = 0;
        for (_, condition) in &steps.higher {
            let (size, depth) = measure(condition);
            if depth > Expression::MAX_DEPTH {
                return Err(TooLarge);
            }
            total += size;
        }
        self.expansion.spend(total / Self::FAST_STEPS)
    }

    fn read_variable(&mut self, id: u32, target: &BmaVariable) -> Result<Steps, TooLarge> {
        let (variable, name) = &self.variables[&id];
        let (low, high) = variable.range();
        // The size of a Boolean variable is proportional to the size of the function.
        self.expansion
            .spend(to_usize((high - low).saturating_sub(1)))?;
        let value = |level| target.normalize_input_level(variable, level);
        let condition = |level| Condition::at_least(name, Level::new(level - low));
        let higher = (low..=high).skip(1);
        Ok(Steps::new(
            value(low),
            higher.map(|it| (value(it), condition(it))),
        ))
    }

    fn arithmetic(&mut self, operator: ArithOp, arguments: Vec<Steps>) -> Result<Steps, Problem> {
        let function = BmaUpdateFunction::mk_arithmetic(operator, &operand(0), &operand(1));
        self.evaluate(&function, arguments)
    }

    fn average(&mut self, arguments: Vec<Steps>) -> Result<Steps, Problem> {
        let count = Steps::constant(Decimal::from(arguments.len()));
        let sum = if arguments.iter().all(Steps::has_short_values) {
            // The order of the additions does not matter, and this one gives shorter conditions.
            let mut sums = arguments;
            while sums.len() > 1 {
                let mut rest = sums.into_iter();
                sums = Vec::new();
                while let Some(first) = rest.next() {
                    sums.push(match rest.next() {
                        Some(second) => self.arithmetic(ArithOp::Plus, vec![first, second])?,
                        None => first,
                    });
                }
            }
            sums.pop().expect("there is an argument")
        } else {
            let mut sum = Steps::constant(Decimal::ZERO);
            for argument in arguments {
                sum = self.arithmetic(ArithOp::Plus, vec![sum, argument])?;
            }
            sum
        };
        self.arithmetic(ArithOp::Div, vec![sum, count])
    }

    /// The minimum or maximum. It reaches a value when all arguments reach it, or any of them.
    fn extreme(
        &mut self,
        arguments: Vec<Steps>,
        combine: fn(Vec<Condition>) -> Condition,
    ) -> Result<Steps, Problem> {
        let all_values = arguments
            .iter()
            .flat_map(|it| (0..it.len()).map(|i| it.value(i)));
        let mut values: Vec<Decimal> = all_values.collect();
        values.sort_unstable();
        values.dedup();
        // Without other values, each argument is used once, so nothing is repeated.
        let repeated = values.len().saturating_sub(2);
        self.expansion
            .spend(repeated.saturating_mul(arguments.len()))?;

        let split = |it: Steps| (it.lowest, it.higher.into_iter().peekable());
        let mut arguments: Vec<_> = arguments.into_iter().map(split).collect();
        let mut higher = Vec::new();
        for (index, value) in values.iter().enumerate().skip(1) {
            let mut parts = Vec::with_capacity(arguments.len());
            for (lowest, steps) in &mut arguments {
                if *lowest >= *value {
                    parts.push(Condition::True);
                    continue;
                }
                while steps.next_if(|(it, _)| it < value).is_some() {}
                parts.push(match steps.peek() {
                    None => Condition::False,
                    Some((it, condition))
                        if values.get(index + 1).is_some_and(|next| next <= it) =>
                    {
                        self.expansion.repeat(condition)?
                    }
                    Some(_) => steps.next().expect("there is one").1,
                });
            }
            higher.push((*value, combine(parts)));
        }
        Ok(Steps::new(values[0], higher))
    }

    /// Applies a function of [`operand`]s.
    fn evaluate(
        &mut self,
        function: &BmaUpdateFunction,
        arguments: Vec<Steps>,
    ) -> Result<Steps, Problem> {
        self.apply(arguments, |values| {
            let values: BTreeMap<u32, Decimal> = (0..).zip(values.iter().copied()).collect();
            function.evaluate_raw(&values)
        })
    }

    /// Applies any function, which is evaluated for all combinations of values.
    fn apply(
        &mut self,
        arguments: Vec<Steps>,
        function: impl Fn(&[Decimal]) -> Result<Decimal, EvaluationError>,
    ) -> Result<Steps, Problem> {
        let count = arguments
            .iter()
            .map(Steps::len)
            .fold(1, usize::saturating_mul);
        let open = arguments.iter().filter(|it| it.len() > 1).count();
        // The values of a Boolean variable are proportional to the size of the function.
        self.expansion.spend(count.saturating_sub(2))?;
        let mut results = Vec::with_capacity(count);
        for index in 0..count {
            // The position of the value of each argument. The last argument changes first.
            let mut index = index;
            let mut values = vec![Decimal::ZERO; arguments.len()];
            for (value, argument) in values.iter_mut().zip(&arguments).rev() {
                *value = argument.value(index % argument.len());
                index /= argument.len();
            }
            results.push(function(&values)?);
        }

        // When only one argument is open, its conditions can often be used directly.
        let is_increasing = results.is_sorted();
        let is_decreasing = results.is_sorted_by(|a, b| a >= b);
        if open <= 1 && (is_increasing || is_decreasing) {
            let higher = arguments.into_iter().flat_map(|it| it.higher);
            let conditions = higher.map(|(_, condition)| condition);
            if is_increasing {
                let higher = results[1..].iter().copied().zip(conditions);
                return Ok(Steps::new(results[0], higher));
            }
            // The result is at least `f(x)` when the argument does not reach the value after `x`.
            let higher: Vec<_> = results
                .iter()
                .copied()
                .zip(conditions.map(|it| !it))
                .collect();
            let lowest = results[results.len() - 1];
            return Ok(Steps::new(lowest, higher.into_iter().rev()));
        }

        let mut values = results.clone();
        values.sort_unstable();
        values.dedup();
        let comparisons = count.saturating_mul(values.len());
        self.expansion.spend(comparisons / Self::FAST_STEPS)?;
        let mut higher = Vec::new();
        for value in &values[1..] {
            let table: Vec<bool> = results.iter().map(|it| it >= value).collect();
            higher.push((*value, self.select(&arguments, &table)?));
        }
        Ok(Steps::new(values[0], higher))
    }

    /// Creates a condition from its values for all combinations of the arguments.
    fn select(&mut self, arguments: &[Steps], table: &[bool]) -> Result<Condition, TooLarge> {
        if table.iter().all(|it| *it == table[0]) {
            return Ok(if table[0] {
                Condition::True
            } else {
                Condition::False
            });
        }
        // Constant arguments are skipped here, so the depth of the recursion is small.
        let constants = arguments.iter().take_while(|it| it.len() == 1).count();
        let (first, rest) = arguments[constants..]
            .split_first()
            .expect("without arguments, the table has one value");
        // Neighboring values of the first argument are merged when they give the same result.
        let mut runs: Vec<(usize, usize, &[bool])> = Vec::new();
        for (position, part) in table.chunks(table.len() / first.len()).enumerate() {
            match runs.last_mut() {
                Some((_, end, last)) if *last == part => *end = position + 1,
                _ => runs.push((position, position + 1, part)),
            }
        }
        let implies = |a: &[bool], b: &[bool]| a.iter().zip(b).all(|(a, b)| !a || *b);
        let is_increasing = runs.windows(2).all(|it| implies(it[0].2, it[1].2));
        let is_decreasing = runs.windows(2).all(|it| implies(it[1].2, it[0].2));
        let mut parts = Vec::new();
        for (start, end, part) in runs.into_iter().rev() {
            let inner = self.select(rest, part)?;
            if inner == Condition::False {
                continue;
            }
            // A part that also holds for all lower or higher values does not need both bounds.
            let mut bounds = Vec::new();
            if !is_decreasing {
                bounds.push(first.reaches(start, &mut self.expansion)?);
            }
            if !is_increasing {
                bounds.push(!first.reaches(end, &mut self.expansion)?);
            }
            bounds.push(inner);
            parts.push(Condition::and(bounds));
        }
        Ok(Condition::or(parts))
    }
}

fn to_usize(value: u32) -> usize {
    usize::try_from(value).expect("a level fits into the memory")
}

/// Stands for an argument in a function with a single operator.
fn operand(position: u32) -> BmaUpdateFunction {
    BmaUpdateFunction::mk_variable(position)
}

/// Whether the operator does arithmetic with several values that are not constant.
fn combines_values(node: &Node) -> bool {
    match node {
        Node::Arithmetic(_, left, right) => !left.is_constant() && !right.is_constant(),
        Node::Aggregation(AggregateFn::Avg, arguments) => arguments.len() > 1,
        _ => false,
    }
}

/// The operators of a function with the numbers of their arguments. The arguments are before the
/// operator. There is no limit on the depth of functions in the format, so this is not recursive.
fn post_order(function: &BmaUpdateFunction) -> Vec<(&Node, usize)> {
    let mut result = Vec::new();
    let mut pending = vec![function];
    while let Some(function) = pending.pop() {
        let start = pending.len();
        match function.as_data() {
            Node::Terminal(_) => {}
            Node::Unary(_, argument) => pending.push(argument),
            Node::Arithmetic(_, left, right) => pending.extend([left, right]),
            Node::Aggregation(AggregateFn::Avg, arguments) => pending.extend(arguments),
            Node::Aggregation(function, arguments) => {
                pending.extend(flatten(*function, arguments));
            }
        }
        result.push((function.as_data(), pending.len() - start));
    }
    result.reverse();
    result
}

/// The arguments of a minimum or maximum, including the arguments of the same function inside.
/// Files contain long chains, such as `max(max(max(a, b), c), d)`.
fn flatten(function: AggregateFn, arguments: &[BmaUpdateFunction]) -> Vec<&BmaUpdateFunction> {
    let mut result = Vec::new();
    let mut pending: Vec<&BmaUpdateFunction> = arguments.iter().rev().collect();
    while let Some(argument) = pending.pop() {
        match argument.as_data() {
            Node::Aggregation(inner, arguments) if *inner == function && !arguments.is_empty() => {
                pending.extend(arguments.iter().rev());
            }
            _ => result.push(argument),
        }
    }
    result
}
