use crate::{Condition, Level};

/// One term of an [`UpdateFunction`]: a level, and the condition that selects it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Term {
    level: Level,
    condition: Condition,
}

impl Term {
    /// Creates a term that selects `level` when `condition` holds.
    pub fn new(level: Level, condition: Condition) -> Self {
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
/// use biodivine_lib_io_logical::{
///     ComparisonOperator, Condition, Level, Term, UpdateFunction, VariableName,
/// };
///
/// let is_active = |name: &str| {
///     let name = VariableName::new(name).expect("not empty");
///     Condition::comparison(name, ComparisonOperator::GreaterOrEqual, Level::ONE)
/// };
/// let terms = vec![
///     Term::new(Level::new(2), is_active("x")),
///     Term::new(Level::ONE, is_active("y")),
/// ];
/// let function = UpdateFunction::new(terms, Level::ZERO);
/// // The first term also selects a level that is at least 1.
/// let expected = Condition::or([is_active("x"), is_active("y")]);
/// assert_eq!(function.selects_at_least(Level::ONE), expected);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct UpdateFunction {
    terms: Vec<Term>,
    default_level: Level,
}

impl UpdateFunction {
    /// Creates a function from its terms and the default level.
    pub fn new(terms: Vec<Term>, default_level: Level) -> Self {
        Self {
            terms,
            default_level,
        }
    }

    /// Creates the function of a Boolean variable that is 1 exactly when `condition` holds.
    pub fn boolean(condition: Condition) -> Self {
        Self::new(vec![Term::new(Level::ONE, condition)], Level::ZERO)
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
    pub fn selects_at_least(&self, level: Level) -> Condition {
        let mut result = if self.default_level >= level {
            Condition::True
        } else {
            Condition::False
        };
        // `result` is the condition for the terms that were already visited, so it applies only
        // when the condition of the current term does not hold. The neighboring terms with the same
        // outcome are processed together, which keeps the result flat.
        for group in self
            .terms
            .chunk_by(|a, b| (a.level >= level) == (b.level >= level))
            .rev()
        {
            let conditions = group.iter().map(|term| term.condition.clone());
            result = if group[0].level >= level {
                Condition::or(conditions.chain([result]))
            } else {
                Condition::and(conditions.map(|condition| !condition).chain([result]))
            };
        }
        result
    }

    /// The highest level that the function mentions as a result.
    pub(crate) fn highest_level(&self) -> Level {
        let levels = self.terms.iter().map(Term::level);
        levels.fold(self.default_level, Level::max)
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
