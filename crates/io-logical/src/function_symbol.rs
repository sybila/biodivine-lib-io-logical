use crate::{Level, LevelKind, ModelError, Variable};

/// The declaration of an *uninterpreted function*: its name, and the highest levels of its arguments
/// and its result.
///
/// The model does not say what the value of the function is, only that it is the same for the same
/// arguments. A function without arguments is an unknown constant, which some tools call a
/// parameter. Conditions use the function with
/// [`LevelExpression::Call`](crate::LevelExpression::Call), and
/// [`LogicalModel::add_function`](crate::LogicalModel::add_function) adds it to a model.
///
/// The names of functions and variables are independent, so both can have the same name.
///
/// # Example
///
/// The function `f` has an argument with three levels and a Boolean one, and its result has three
/// levels. The function `g` is Boolean, and has two arguments.
///
/// ```
/// use biodivine_lib_io_logical::{FunctionSymbol, Level};
///
/// let f = FunctionSymbol::new("f", [Level::new(2), Level::ONE], Level::new(2)).expect("valid");
/// assert_eq!((f.name(), f.arity(), f.max_level()), ("f", 2, Level::new(2)));
///
/// let g = FunctionSymbol::boolean("g", 2).expect("valid");
/// assert_eq!(g.argument_levels(), [Level::ONE, Level::ONE]);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FunctionSymbol {
    name: String,
    argument_levels: Vec<Level>,
    max_level: Level,
}

impl FunctionSymbol {
    /// Creates a declaration from the name, the maximum level of each argument, and the maximum
    /// level of the result.
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::EmptyName`] when the name is empty, and [`ModelError::LevelTooHigh`]
    /// when a level is higher than [`Variable::HIGHEST_MAX_LEVEL`].
    pub fn new(
        name: impl Into<String>,
        argument_levels: impl Into<Vec<Level>>,
        max_level: Level,
    ) -> Result<Self, ModelError> {
        let (name, argument_levels) = (name.into(), argument_levels.into());
        if name.is_empty() {
            return Err(ModelError::EmptyName);
        }
        for level in argument_levels.iter().chain([&max_level]) {
            LevelKind::Maximum.check(*level, Variable::HIGHEST_MAX_LEVEL)?;
        }
        Ok(Self {
            name,
            argument_levels,
            max_level,
        })
    }

    /// Creates the declaration of a Boolean function with the given number of Boolean arguments.
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::EmptyName`] when the name is empty.
    pub fn boolean(name: impl Into<String>, arity: usize) -> Result<Self, ModelError> {
        Self::new(name, vec![Level::ONE; arity], Level::ONE)
    }

    /// The name that conditions use for the function.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The number of arguments.
    pub fn arity(&self) -> usize {
        self.argument_levels.len()
    }

    /// The highest level of each argument.
    pub fn argument_levels(&self) -> &[Level] {
        &self.argument_levels
    }

    /// The highest level of the result.
    pub fn max_level(&self) -> Level {
        self.max_level
    }

    /// Whether the result and all arguments have at most two levels.
    pub(crate) fn is_boolean(&self) -> bool {
        let mut levels = self.argument_levels.iter().chain([&self.max_level]);
        levels.all(|level| *level <= Level::ONE)
    }
}
