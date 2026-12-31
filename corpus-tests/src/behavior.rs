//! Compares the update functions of two models.

use biodivine_lib_io_logical::{
    Condition, Level, LevelExpression, LogicalModel, UpdateFunction, Variable,
};
use std::collections::{BTreeMap, BTreeSet};

/// The number of states in which two functions are compared.
const STATES: u64 = 2048;

type State<'a> = BTreeMap<&'a str, u32>;

/// Checks that two models have the same variables and that their functions select the same levels.
/// A variable without a function keeps its level.
pub fn compare(expected: &LogicalModel, found: &LogicalModel) -> Result<(), String> {
    let levels = |model: &LogicalModel| -> BTreeMap<String, u32> {
        let variables = model.variables().iter();
        variables
            .map(|it| (it.name().to_string(), it.max_level().value()))
            .collect()
    };
    let (max_levels, others) = (levels(expected), levels(found));
    if max_levels != others {
        let is_different = |(name, level): &(&String, &u32)| others.get(*name) != Some(*level);
        let is_new = |name: &&String| !max_levels.contains_key(*name);
        let missing = max_levels.iter().find(is_different).map(|(name, _)| name);
        let name = missing.or_else(|| others.keys().find(is_new));
        let name = name.map_or("", String::as_str);
        let count = (max_levels.len(), others.len());
        return Err(format!(
            "the variables are different, such as `{name}` ({} and {} variables)",
            count.0, count.1
        ));
    }
    for variable in expected.variables() {
        let other = found.find_variable(variable.name());
        compare_functions(variable, other.expect("it exists"), &max_levels)?;
    }
    Ok(())
}

fn compare_functions(
    expected: &Variable,
    found: &Variable,
    max_levels: &BTreeMap<String, u32>,
) -> Result<(), String> {
    if expected.update_function() == found.update_function() {
        return Ok(());
    }
    let mut names = BTreeSet::from([expected.name().as_str()]);
    for function in [expected, found].map(Variable::update_function) {
        let terms = function.into_iter().flat_map(UpdateFunction::terms);
        terms.for_each(|term| find_names(term.condition(), &mut names));
    }
    let sizes = names.iter().map(|name| u64::from(max_levels[*name]) + 1);
    let count = sizes.fold(1, u64::saturating_mul);
    let mut random = Random(0x2545_F491_4F6C_DD1D);
    for index in 0..count.min(STATES) {
        let mut rest = index;
        let mut choose = |name: &&str| {
            let size = u64::from(max_levels[*name]) + 1;
            let number = if count <= STATES { rest } else { random.next() };
            rest /= size;
            u32::try_from(number % size).expect("a level is small")
        };
        let state: State = names.iter().map(|name| (*name, choose(name))).collect();
        let levels = [expected, found].map(|variable| next_level(variable, &state));
        if levels[0] != levels[1] {
            return Err(format!(
                "`{}` has the level {} instead of {} after the state {state:?}",
                expected.name(),
                levels[1],
                levels[0]
            ));
        }
    }
    Ok(())
}

fn find_names<'a>(condition: &'a Condition, names: &mut BTreeSet<&'a str>) {
    if let Condition::Comparison { expression, .. } = condition {
        names.insert(variable(expression));
    }
    for child in condition.children() {
        find_names(child, names);
    }
}

/// The variable that is compared. Conversions from files do not create comparisons of conditions.
fn variable(expression: &LevelExpression) -> &str {
    match expression {
        LevelExpression::Variable(name) => name.as_str(),
        other => panic!("the models must not use uninterpreted functions, such as {other:?}"),
    }
}

fn next_level(variable: &Variable, state: &State) -> u32 {
    let Some(function) = variable.update_function() else {
        return state[variable.name().as_str()];
    };
    let mut terms = function.terms().iter();
    let term = terms.find(|term| holds(term.condition(), state));
    term.map_or(function.default_level(), |term| term.level())
        .value()
}

fn holds(condition: &Condition, state: &State) -> bool {
    match condition {
        Condition::True => true,
        Condition::False => false,
        Condition::Comparison {
            expression,
            operator,
            level,
        } => operator.holds(Level::new(state[variable(expression)]), *level),
        Condition::And(parts) => parts.iter().all(|part| holds(part, state)),
        Condition::Or(parts) => parts.iter().any(|part| holds(part, state)),
        Condition::Not(inner) => !holds(inner, state),
    }
}

/// The generator "xorshift64".
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        // The highest bits have the best quality.
        self.0 >> 32
    }
}
