use crate::{
    ComparisonOperator, Condition, Level, LogicalModel, Regulation, UpdateFunction, Variable,
    VariableName,
};
use std::collections::{HashMap, HashSet};

/// The Boolean variables that replace one multi-valued variable. The first one is for level 1.
type Bits = Vec<VariableName>;

impl LogicalModel {
    /// Creates a Boolean model that behaves similarly to this one.
    ///
    /// Each variable `x` with a maximum level `m` above 1 is replaced by the Boolean variables
    /// `x_b1`, ..., `x_bm`. The level of `x` is the highest `k` for which `x_b1`, ..., `x_bk` are
    /// active:
    ///
    /// | `x_b1` | `x_b2` | `x_b3` | level of `x` |
    /// | --- | --- | --- | --- |
    /// | 0 | 0 | 0 | 0 |
    /// | 1 | 0 | 0 | 1 |
    /// | 1 | 1 | 0 | 2 |
    /// | 1 | 1 | 1 | 3 |
    ///
    /// This is the encoding of Van Ham, as described by Didier, Remy and Chaouiya in [Mapping
    /// multivalued onto Boolean dynamics](https://hal.science/hal-00656334) (2011).
    ///
    /// The variable `x_bk` is updated to `x_b1 & ... & x_b(k-1) & (f | (x_bk & x_b(k+1)))`, where `f`
    /// is the condition under which the update function of `x` selects at least the level `k`. The
    /// update functions of all variables are changed to use the new variables.
    ///
    /// The states in which a lower variable is not active, but a higher one is, do not represent a
    /// level. The original encoding does not define what happens in them. The functions above are the
    /// same as in the library [bioLQM](https://github.com/colomoto/bioLQM), and such states do not
    /// change the long-term behavior:
    ///
    /// - They are never reached from the other states.
    /// - They are left after one step with synchronous updates. With asynchronous updates, a state
    ///   that represents a level can always be reached. No attractor contains them.
    ///
    /// For the same reason, an input with more than two levels gets update functions that keep its
    /// level. This does not include variables that are regulated but have no update function: their
    /// new variables have no update functions either, so they can be in any state.
    ///
    /// The result differs from the original model:
    ///
    /// - **A variable changes by one level in each step**, even when its update function selects a
    ///   more distant level.
    /// - Regulations are not included. The display names and annotations of the replaced variables
    ///   are not included either.
    ///
    /// The initial level is kept. When a name such as `x_b1` is already used, a number is
    /// added to it (`x_b1_2`).
    ///
    /// # Example
    ///
    /// ```
    /// use biodivine_lib_io_logical::{Level, LogicalModel, Variable, VariableName};
    ///
    /// let mut variable = Variable::new(VariableName::new("x").expect("not empty"));
    /// variable.set_max_level(Level::new(2)).expect("valid");
    /// let mut model = LogicalModel::new();
    /// model.add_variable(variable).expect("a new name");
    ///
    /// let encoded = model.boolean_encoding();
    /// let names: Vec<&str> = encoded.variables().iter().map(|it| it.name().as_str()).collect();
    /// assert_eq!(names, ["x_b1", "x_b2"]);
    /// ```
    pub fn boolean_encoding(&self) -> LogicalModel {
        let bits = self.choose_bits();
        let encode_condition = |condition: &Condition| {
            condition.map_comparisons(&|name, operator, level| match bits.get(name) {
                Some(bits) => encode_comparison(bits, operator, level),
                None => Condition::comparison(name.clone(), operator, level),
            })
        };
        let regulated: HashSet<&VariableName> =
            self.regulations().iter().map(Regulation::target).collect();
        let mut result = LogicalModel::new();
        *result.annotations_mut() = self.annotations().clone();
        result.functions = self.functions.clone();
        for variable in self.variables() {
            if let Some(bits) = bits.get(variable.name()) {
                let is_input = !regulated.contains(variable.name());
                let encoded = encode_variable(variable, bits, is_input, encode_condition);
                result.variables.extend(encoded);
            } else {
                let mut variable = variable.clone();
                variable.map_conditions(encode_condition);
                result.variables.push(variable);
            }
        }
        result
    }

    /// Chooses the names of the Boolean variables for each variable that has to be replaced.
    fn choose_bits(&self) -> HashMap<&VariableName, Bits> {
        let mut used: HashSet<VariableName> = self
            .variables()
            .iter()
            .map(|it| it.name().clone())
            .collect();
        let mut bits = HashMap::new();
        for variable in self.variables() {
            if variable.max_level() <= Level::ONE {
                continue;
            }
            let names = variable.max_level().up_from_one().map(|level| {
                let name = unused_name(&format!("{}_b{level}", variable.name()), &used);
                used.insert(name.clone());
                name
            });
            bits.insert(variable.name(), names.collect());
        }
        bits
    }
}

/// Adds a number to `name` if it is already used.
fn unused_name(name: &str, used: &HashSet<VariableName>) -> VariableName {
    let numbered = (2u64..).map(|number| format!("{name}_{number}"));
    std::iter::once(name.to_owned())
        .chain(numbered)
        .map(|name| VariableName::new(name).expect("the name is not empty"))
        .find(|name| !used.contains(name))
        .expect("only a finite number of names is used")
}

/// The condition that the Boolean variable for the given level is active, or `None` when there is
/// no such variable.
fn bit(bits: &Bits, level: u32) -> Option<Condition> {
    let index = usize::try_from(level.checked_sub(1)?).ok()?;
    let name = bits.get(index)?;
    Some(Condition::at_least(name, Level::ONE))
}

/// The condition that the Boolean variables for the levels from 1 to `level` are active.
fn all_active(bits: &Bits, level: u32) -> Condition {
    Condition::and((1..=level).filter_map(|level| bit(bits, level)))
}

fn encode_comparison(bits: &Bits, operator: ComparisonOperator, level: Level) -> Condition {
    // The level is at least `k` when the variables for `k` and all lower levels are active.
    let at_least = |level: u32| match (level, bit(bits, level)) {
        (0, _) => Condition::True,
        (_, None) => Condition::False,
        (level, Some(_)) => all_active(bits, level),
    };
    let level = level.value();
    let next = level.saturating_add(1);
    match operator {
        ComparisonOperator::GreaterOrEqual => at_least(level),
        ComparisonOperator::Greater => at_least(next),
        ComparisonOperator::Less => !at_least(level),
        ComparisonOperator::LessOrEqual => !at_least(next),
        ComparisonOperator::Equal => Condition::and([at_least(level), !at_least(next)]),
    }
}

/// Creates the Boolean variables for one variable. When it has no update function, `is_input` decides
/// if the new variables keep its level or have no update functions either.
fn encode_variable(
    variable: &Variable,
    bits: &Bits,
    is_input: bool,
    encode_condition: impl Fn(&Condition) -> Condition,
) -> Vec<Variable> {
    let encode_level = |(level, name): (Level, &VariableName)| {
        let mut encoded = Variable::new(name.clone());
        let initial = variable
            .initial_level()
            .map(|initial| match initial >= level {
                true => Level::ONE,
                false => Level::ZERO,
            });
        let function = variable.update_function().map(|function| {
            let level = level.value();
            let mut condition = encode_condition(&function.selects_at_least(Level::new(level)));
            // The variable stays active while the next one is active.
            if let (Some(this), Some(next)) = (bit(bits, level), bit(bits, level + 1)) {
                condition = Condition::or([condition, Condition::and([this, next])]);
            }
            let lower = all_active(bits, level - 1);
            UpdateFunction::boolean(Condition::and([lower, condition]))
        });
        let keep_level = || UpdateFunction::boolean(all_active(bits, level.value()));
        let function = function.or_else(|| is_input.then(keep_level));
        encoded
            .set_initial_level(initial)
            .and_then(|()| encoded.set_update_function(function))
            .expect("the variable is Boolean");
        encoded
    };
    let levels = variable.max_level().up_from_one();
    levels.zip(bits).map(encode_level).collect()
}
