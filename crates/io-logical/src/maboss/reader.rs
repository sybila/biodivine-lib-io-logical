use crate::conversion::boolean::{Expansion, TooLarge, no_span};
use crate::{Condition, Level, LevelExpression, VariableName};
use biodivine_lib_io_core::Expression;
use biodivine_lib_io_maboss::evaluate;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;

/// A property of a number, such as being positive.
type Test<'a> = &'a dyn Fn(f64) -> bool;

const IS_TRUE: Test<'static> = &|value| value != 0.0;

/// Turns expressions with numbers into conditions.
///
/// The value of an expression depends on the state of the nodes. The reader finds the condition
/// that this value passes a test. For most operators, it changes the test to one for the operand.
/// For example, `(c ? 10 : 0) > 0` is true when `c ? 10 : 0` passes the test "greater than 0". The
/// first branch passes it and the second one does not, so the result is `c`.
///
/// Expressions that compute with several nodes are evaluated in all states of these nodes.
pub(super) struct Reader {
    expansion: RefCell<Expansion>,
    /// The number of operators and operands that can still be evaluated for this model.
    evaluations_left: Cell<usize>,
    /// Whether a function has operators that the common model does not have.
    pub(super) is_changed: Cell<bool>,
}

impl Reader {
    /// This takes a few seconds.
    const EVALUATION_LIMIT: usize = 1 << 26;

    pub(super) fn new() -> Self {
        Self {
            expansion: RefCell::new(Expansion::new()),
            evaluations_left: Cell::new(Self::EVALUATION_LIMIT),
            is_changed: Cell::new(false),
        }
    }

    /// The condition that the attribute `logic` is true. It must have only names of nodes.
    pub(super) fn read_logic(&self, logic: &Expression) -> Result<Condition, TooLarge> {
        self.finish(self.read(logic, IS_TRUE)?)
    }

    /// Reads the function of the node `variable`, which has the form
    /// `!variable & up > 0 | variable & !(down > 0)`.
    pub(super) fn read_rates(
        &self,
        variable: &VariableName,
        function: &Expression,
    ) -> Result<Condition, TooLarge> {
        let mut parts = function.children().filter_map(|it| it.children().nth(1));
        let mut next = || self.read(parts.next().expect("the function has two parts"), IS_TRUE);
        let [when_inactive, when_active] = [next()?, next()?];
        if when_inactive == when_active {
            return self.finish(when_inactive);
        }
        // Each part is used for one value of the variable, so it does not need to test this value.
        let replace = |condition: &Condition, value: &Condition| {
            condition.map_comparisons(&|expression, operator, level| {
                if matches!(expression, LevelExpression::Variable(name) if name == variable) {
                    value.clone()
                } else {
                    Condition::comparison(expression.clone(), operator, level)
                }
            })
        };
        let when_inactive = replace(&when_inactive, &Condition::False);
        let when_active = replace(&when_active, &Condition::True);
        let is_changed = self.is_changed.get();
        let is_active = Condition::at_least(variable, Level::ONE);
        let condition = self.choose(is_active, when_active, when_inactive)?;
        self.is_changed.set(is_changed);
        self.finish(condition)
    }

    /// Checks the limits. A conditional can add more than one level to a condition, but conditions
    /// from files must not be deeper than expressions.
    fn finish(&self, condition: Condition) -> Result<Condition, TooLarge> {
        if self.evaluations_left.get() == 0 || depth(&condition) > Expression::MAX_DEPTH {
            return Err(TooLarge);
        }
        Ok(condition)
    }

    /// The condition that the value of the expression passes the test.
    ///
    /// This is recursive, so the parts that need more memory are in separate functions.
    fn read(&self, expression: &Expression, test: Test) -> Result<Condition, TooLarge> {
        match expression {
            Expression::Identifier { name, .. } => Ok(test_condition(is_active(name), test)),
            Expression::Prefix { operator, operand } => self.read_prefix(operator, operand, test),
            Expression::Infix {
                left,
                operator,
                right,
            } => self.read_infix(left, operator, right, test),
            Expression::Nary { operator, operands } => self.read_nary(operator, operands, test),
            Expression::Conditional {
                condition,
                on_true,
                on_false,
            } => {
                let condition = self.read(condition, IS_TRUE)?;
                let on_true = self.read(on_true, test)?;
                let on_false = self.read(on_false, test)?;
                self.choose(condition, on_true, on_false)
            }
            Expression::Literal { .. } | Expression::Call { .. } => {
                self.read_all_states(expression, test)
            }
        }
    }

    fn read_prefix(
        &self,
        operator: &str,
        operand: &Expression,
        test: Test,
    ) -> Result<Condition, TooLarge> {
        let result = Expression::prefix(operator, identifier("operand"));
        self.read(operand, &|operand| {
            test(self.evaluate(&result, |_| operand))
        })
    }

    fn read_infix(
        &self,
        left: &Expression,
        operator: &str,
        right: &Expression,
        test: Test,
    ) -> Result<Condition, TooLarge> {
        let result = Expression::infix(identifier("left"), operator, identifier("right"));
        let result = |left, right| {
            let resolve = |name: &str| if name == "left" { left } else { right };
            test(self.evaluate(&result, resolve))
        };
        match (self.read_constant(left), self.read_constant(right)) {
            (Some(left), Some(right)) => Ok(constant(result(left, right))),
            (None, Some(right)) => self.read(left, &|left| result(left, right)),
            (Some(left), None) => self.read(right, &|right| result(left, right)),
            (None, None) if operator == "^" => {
                let left = self.read(left, IS_TRUE)?;
                let right = self.read(right, IS_TRUE)?;
                self.is_changed.set(true);
                let different = self.expansion.borrow_mut().exclusive_or(left, right)?;
                Ok(test_condition(different, test))
            }
            (None, None) => {
                let whole = Expression::infix(left.clone(), operator, right.clone());
                self.read_all_states(&whole, test)
            }
        }
    }

    fn read_nary(
        &self,
        operator: &str,
        operands: &[Expression],
        test: Test,
    ) -> Result<Condition, TooLarge> {
        let mut parts = Vec::with_capacity(operands.len());
        for operand in operands {
            parts.push(self.read(operand, IS_TRUE)?);
        }
        let condition = match operator {
            "&" => Condition::and(parts),
            _ => Condition::or(parts),
        };
        Ok(test_condition(condition, test))
    }

    /// The value of an expression without nodes, or `None` for the other ones.
    fn read_constant(&self, expression: &Expression) -> Option<f64> {
        (!has_names(expression)).then(|| self.evaluate(expression, |_| f64::NAN))
    }

    /// Evaluates the expression in all states of the nodes that it uses.
    fn read_all_states(&self, expression: &Expression, test: Test) -> Result<Condition, TooLarge> {
        let mut names = Vec::new();
        let mut indices = HashMap::new();
        find_names(expression, &mut |name| {
            indices.entry(name).or_insert_with(|| {
                names.push(name);
                names.len() - 1
            });
        });
        let states = u32::try_from(names.len()).ok();
        let states = states.and_then(|count| 1usize.checked_shl(count));
        let states = states.ok_or(TooLarge)?;
        let evaluations = states.checked_mul(count_parts(expression));
        if evaluations.is_none_or(|it| it > self.evaluations_left.get()) {
            return Err(TooLarge);
        }
        let mut results = Vec::new();
        for state in 0..states {
            // The first name has the highest bit.
            let value = |name: &str| match (state >> (names.len() - 1 - indices[name])) & 1 {
                0 => 0.0,
                _ => 1.0,
            };
            results.push(test(self.evaluate(expression, value)));
        }
        if !names.is_empty() {
            self.is_changed.set(true);
        }
        self.read_results(&names, &results)
    }

    /// The condition for a list of results in all states of the given nodes.
    fn read_results(&self, names: &[&str], results: &[bool]) -> Result<Condition, TooLarge> {
        let [name, names @ ..] = names else {
            return Ok(constant(results[0]));
        };
        let (when_inactive, when_active) = results.split_at(results.len() / 2);
        let when_inactive = self.read_results(names, when_inactive)?;
        let when_active = self.read_results(names, when_active)?;
        self.choose(is_active(name), when_active, when_inactive)
    }

    fn choose(
        &self,
        condition: Condition,
        on_true: Condition,
        on_false: Condition,
    ) -> Result<Condition, TooLarge> {
        if on_true == on_false {
            return Ok(on_true);
        }
        let is_constant = |it: &Condition| matches!(it, Condition::True | Condition::False);
        if !is_constant(&on_true) || !is_constant(&on_false) {
            self.is_changed.set(true);
        }
        Ok(match (on_true, on_false) {
            (Condition::True, on_false) => Condition::or([condition, on_false]),
            (Condition::False, on_false) => Condition::and([!condition, on_false]),
            (on_true, Condition::True) => Condition::or([!condition, on_true]),
            (on_true, Condition::False) => Condition::and([condition, on_true]),
            (on_true, on_false) => {
                let mut expansion = self.expansion.borrow_mut();
                expansion.conditional(condition, on_true, on_false)?
            }
        })
    }

    /// Evaluates an expression. When there are no evaluations left, the result has no meaning.
    fn evaluate(&self, expression: &Expression, value: impl Fn(&str) -> f64) -> f64 {
        let left = self.evaluations_left.get();
        let left = left.saturating_sub(count_parts(expression));
        self.evaluations_left.set(left);
        if left == 0 {
            return f64::NAN;
        }
        evaluate(expression, |name| Some(value(name))).expect("the network was already evaluated")
    }
}

fn identifier(name: &str) -> Expression {
    Expression::identifier(name, no_span())
}

fn is_active(name: &str) -> Condition {
    Condition::at_least(&super::name(name), Level::ONE)
}

fn constant(value: bool) -> Condition {
    if value {
        Condition::True
    } else {
        Condition::False
    }
}

/// The condition that the value of `condition`, which is 0 or 1, passes the test.
fn test_condition(condition: Condition, test: Test) -> Condition {
    match (test(1.0), test(0.0)) {
        (true, false) => condition,
        (false, true) => !condition,
        (always, _) => constant(always),
    }
}

/// Calls `found` with all names in the expression. They can repeat.
pub(super) fn find_names<'a>(expression: &'a Expression, found: &mut impl FnMut(&'a str)) {
    if let Expression::Identifier { name, .. } = expression {
        found(name);
    }
    for child in expression.children() {
        find_names(child, found);
    }
}

fn has_names(expression: &Expression) -> bool {
    matches!(expression, Expression::Identifier { .. }) || expression.children().any(has_names)
}

fn count_parts(expression: &Expression) -> usize {
    1 + expression.children().map(count_parts).sum::<usize>()
}

fn depth(condition: &Condition) -> usize {
    let parts = condition.children().iter();
    parts.map(|it| depth(it) + 1).max().unwrap_or(0)
}
