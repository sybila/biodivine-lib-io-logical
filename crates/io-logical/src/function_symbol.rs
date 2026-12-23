use crate::ModelError;

/// The declaration of an *uninterpreted function*: its name and the number of its arguments.
///
/// The model does not say what the value of the function is, only that it is the same for the same
/// arguments. A function without arguments is an unknown constant, which some tools call a
/// parameter. Conditions use the function with [`Condition::Call`](crate::Condition::Call), and
/// [`LogicalModel::add_function`](crate::LogicalModel::add_function) adds it to a model.
///
/// The names of functions and variables are independent, so both can have the same name.
///
/// ```
/// use biodivine_lib_io_logical::FunctionSymbol;
///
/// let function = FunctionSymbol::new("f", 2).expect("not empty");
/// assert_eq!((function.name(), function.arity()), ("f", 2));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FunctionSymbol {
    name: String,
    arity: usize,
}

impl FunctionSymbol {
    /// Creates the declaration of a function with the given number of arguments.
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::EmptyName`] when the name is empty.
    pub fn new(name: impl Into<String>, arity: usize) -> Result<Self, ModelError> {
        let name = name.into();
        if name.is_empty() {
            return Err(ModelError::EmptyName);
        }
        Ok(Self { name, arity })
    }

    /// The name that conditions use for the function.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The number of arguments.
    pub fn arity(&self) -> usize {
        self.arity
    }
}
