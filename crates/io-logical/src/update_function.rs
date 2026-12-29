use crate::{
    ComparisonOperator, Condition, Level, LevelExpression, LevelKind, ModelError, Variable,
};

/// One term of an [`UpdateFunction`]: a level, and the condition that selects it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Term {
    level: Level,
    condition: Condition,
}

impl Term {
    /// Creates a term that selects `level` when `condition` holds.
    pub fn new(level: impl Into<Level>, condition: Condition) -> Self {
        let level = level.into();
        Self { level, condition }
    }

    /// The level that this term selects.
    pub fn level(&self) -> Level {
        self.level
    }

    /// The condition that selects the level.
    pub fn condition(&self) -> &Condition {
        &self.condition
    }
}

/// The update function of a variable: a list of [`Term`]s and a default level.
///
/// The first term whose condition holds selects the level. When there is no such term, the function
/// selects the default level.
///
/// # Example
///
/// This function selects level 2 when `x` is active, level 1 when only `y` is active, and level 0
/// otherwise.
///
/// ```
/// use biodivine_lib_io_logical::{Term, UpdateFunction, condition};
///
/// let terms = vec![Term::new(2, condition!("x")), Term::new(1, condition!("y"))];
/// let function = UpdateFunction::new(terms, 0);
/// // The first term also selects a level that is at least 1.
/// assert_eq!(function.selects_at_least(1), condition!("x" | "y"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct UpdateFunction {
    terms: Vec<Term>,
    default_level: Level,
}

impl UpdateFunction {
    /// Creates a function from its terms and the default level.
    pub fn new(terms: Vec<Term>, default_level: impl Into<Level>) -> Self {
        Self {
            terms,
            default_level: default_level.into(),
        }
    }

    /// Creates the function of a Boolean variable that is 1 exactly when `condition` holds.
    pub fn boolean(condition: Condition) -> Self {
        Self::new(vec![Term::new(Level::ONE, condition)], Level::ZERO)
    }

    /// Creates the function that always selects the value of an expression, such as the level of a
    /// variable. `max_level` is the highest level that the expression can have.
    ///
    /// ```
    /// use biodivine_lib_io_logical::{LevelExpression, UpdateFunction, function_name};
    ///
    /// // The terms are "2 if f() >= 2" and "1 if f() = 1", and the default level is 0.
    /// let call = LevelExpression::call(function_name!("f"), []);
    /// let function = UpdateFunction::from_expression(call, 2).expect("valid");
    /// assert_eq!(function.terms().len(), 2);
    /// ```
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::LevelTooHigh`] when `max_level` is higher than
    /// [`Variable::HIGHEST_MAX_LEVEL`].
    pub fn from_expression(
        expression: impl Into<LevelExpression>,
        max_level: impl Into<Level>,
    ) -> Result<Self, ModelError> {
        let max_level = max_level.into();
        LevelKind::Maximum.check(max_level, Variable::HIGHEST_MAX_LEVEL)?;
        Ok(Self::always(expression, max_level))
    }

    /// The same as [`UpdateFunction::from_expression`] for a level that was already checked. At most one
    /// of the terms holds in each state.
    pub(crate) fn always(expression: impl Into<LevelExpression>, max_level: Level) -> Self {
        let expression = expression.into();
        let terms = max_level.up_from_one().rev().map(|level| {
            let operator = if level == max_level {
                ComparisonOperator::GreaterOrEqual
            } else {
                ComparisonOperator::Equal
            };
            let condition = Condition::comparison(expression.clone(), operator, level);
            Term::new(level, condition)
        });
        Self::new(terms.collect(), Level::ZERO)
    }

    /// The expression from which [`UpdateFunction::from_expression`] creates this function.
    fn as_expression(&self) -> Option<&LevelExpression> {
        let first = self.terms.first()?;
        let Condition::Comparison { expression, .. } = first.condition() else {
            return None;
        };
        // The number of terms is compared first, because it can be much lower than the level.
        let count = usize::try_from(first.level().value()).ok()?;
        let is_same =
            self.terms.len() == count && *self == Self::always(expression.clone(), first.level());
        is_same.then_some(expression)
    }

    /// The terms. Their order matters, because the first one that holds is used.
    pub fn terms(&self) -> &[Term] {
        &self.terms
    }

    /// The level that is selected when no term holds.
    pub fn default_level(&self) -> Level {
        self.default_level
    }

    /// The condition under which the function selects `level` or a higher one.
    ///
    /// For a Boolean variable and [`Level::ONE`], this is the update function as a single
    /// condition.
    pub fn selects_at_least(&self, level: impl Into<Level>) -> Condition {
        let level = level.into();
        if level > Level::ZERO
            && level <= self.highest_level()
            && let Some(expression) = self.as_expression()
        {
            let operator = ComparisonOperator::GreaterOrEqual;
            return Condition::comparison(expression.clone(), operator, level);
        }
        // Neighboring terms with the same outcome are processed together.
        let has_level = |term: &Term| term.level >= level;
        let groups = self.terms.chunk_by(|a, b| has_level(a) == has_level(b));
        let groups: Vec<(bool, Condition)> = groups
            .map(|group| {
                let conditions = group.iter().map(|term| term.condition.clone());
                (has_level(&group[0]), Condition::or(conditions))
            })
            .collect();
        let otherwise = if self.default_level >= level {
            Condition::True
        } else {
            Condition::False
        };
        select(&groups, otherwise)
    }

    /// The highest level that the function mentions as a result.
    pub(crate) fn highest_level(&self) -> Level {
        let levels = self.terms.iter().map(Term::level);
        levels.fold(self.default_level, Level::max)
    }

    /// Calls `visit` for all level expressions in this function, including the arguments of
    /// uninterpreted functions.
    pub(crate) fn visit<'a>(&'a self, visit: &mut dyn FnMut(&'a LevelExpression)) {
        for term in &self.terms {
            term.condition.visit(visit);
        }
    }

    /// Replaces the condition of every term.
    pub(crate) fn map_conditions(&self, map: impl Fn(&Condition) -> Condition) -> Self {
        let map_term = |term: &Term| Term::new(term.level, map(&term.condition));
        Self::new(
            self.terms.iter().map(map_term).collect(),
            self.default_level,
        )
    }
}

/// The outcome of the first group whose condition holds, or `otherwise` when there is none.
fn select(groups: &[(bool, Condition)], otherwise: Condition) -> Condition {
    /// With more groups, the condition is split into two halves to limit its depth.
    const MAX_CHAIN: usize = 16;

    if groups.len() > MAX_CHAIN {
        let (first, second) = groups.split_at(groups.len() / 2);
        let any_of_first = Condition::or(first.iter().map(|(_, condition)| condition.clone()));
        let second = Condition::and([!any_of_first, select(second, otherwise)]);
        return Condition::or([select(first, Condition::False), second]);
    }
    let mut result = otherwise;
    for (outcome, condition) in groups.iter().rev() {
        // `result` applies only when the condition of this group does not hold.
        result = if *outcome {
            Condition::or([condition.clone(), result])
        } else {
            Condition::and([!condition.clone(), result])
        };
    }
    result
}
