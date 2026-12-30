use crate::{Annotations, FunctionName, Level, LevelKind, ModelError, Variable};

/// The declaration of an *uninterpreted function*: its name, and the highest levels of its arguments
/// and its result.
///
/// The model does not say what the value of the function is, only that it is the same for the same
/// arguments. A function without arguments is an unknown constant, which some tools call a
/// parameter. Conditions use the function with
/// [`LevelExpression::Call`](crate::LevelExpression::Call), and
/// [`LogicalModel::add_function`](crate::LogicalModel::add_function) adds it to a model.
///
/// # Example
///
/// The function `f` has an argument with three levels and a Boolean one, and its result has three
/// levels. The function `g` is Boolean, and has two arguments.
///
/// ```
/// use biodivine_lib_io_logical::{FunctionSymbol, Level, function_name};
///
/// let f = FunctionSymbol::new(function_name!("f"), [2, 1], 2).expect("valid");
/// assert_eq!((f.name().as_str(), f.arity(), f.max_level()), ("f", 2, Level::new(2)));
///
/// let g = FunctionSymbol::boolean(function_name!("g"), 2);
/// assert_eq!(g.argument_levels(), [Level::ONE, Level::ONE]);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FunctionSymbol {
    name: FunctionName,
    argument_levels: Vec<Level>,
    max_level: Level,
    annotations: Annotations,
}

impl FunctionSymbol {
    /// Creates a declaration from the name, the maximum level of each argument, and the maximum
    /// level of the result.
    ///
    /// The arguments can be numbers, such as `[2, 1]`. Without arguments, the compiler needs to know
    /// the type of the empty list, as in `Vec::<Level>::new()`.
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::LevelTooHigh`] when a level is higher than
    /// [`Variable::HIGHEST_MAX_LEVEL`].
    pub fn new(
        name: FunctionName,
        argument_levels: impl IntoIterator<Item = impl Into<Level>>,
        max_level: impl Into<Level>,
    ) -> Result<Self, ModelError> {
        let argument_levels: Vec<Level> = argument_levels.into_iter().map(Into::into).collect();
        let max_level = max_level.into();
        for level in argument_levels.iter().chain([&max_level]) {
            LevelKind::Maximum.check(*level, Variable::HIGHEST_MAX_LEVEL)?;
        }
        Ok(Self {
            name,
            argument_levels,
            max_level,
            annotations: Annotations::new(),
        })
    }

    /// Creates the declaration of a Boolean function with the given number of Boolean arguments.
    pub fn boolean(name: FunctionName, arity: usize) -> Self {
        Self {
            name,
            argument_levels: vec![Level::ONE; arity],
            max_level: Level::ONE,
            annotations: Annotations::new(),
        }
    }

    /// The name that conditions use for the function.
    pub fn name(&self) -> &FunctionName {
        &self.name
    }

    pub(crate) fn set_name(&mut self, name: FunctionName) {
        self.name = name;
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

    /// The annotations of the function.
    pub fn annotations(&self) -> &Annotations {
        &self.annotations
    }

    /// The annotations of the function, for changing them.
    pub fn annotations_mut(&mut self) -> &mut Annotations {
        &mut self.annotations
    }

    /// Whether the result and all arguments have at most two levels.
    pub(crate) fn is_boolean(&self) -> bool {
        let mut levels = self.argument_levels.iter().chain([&self.max_level]);
        levels.all(|level| *level <= Level::ONE)
    }
}
