/// What a conversion does with names that the format cannot express.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Renaming {
    /// The conversion fails.
    #[default]
    Forbid,
    /// The names are changed, and each change is a part of the report. The new names are unique.
    Allow,
}

/// What a conversion does when the format cannot express the behavior of the model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Dynamics {
    /// The conversion fails.
    #[default]
    Preserve,
    /// The behavior can change, and each change is a part of the report. In particular,
    /// multi-valued variables are replaced as described in
    /// [`LogicalModel::boolean_encoding`](crate::LogicalModel::boolean_encoding) when the format is
    /// Boolean.
    Change,
}

/// The options of a conversion from a [`LogicalModel`](crate::LogicalModel) to a file format.
///
/// By default, a conversion fails when the format cannot express the names or the behavior of the
/// model.
///
/// ```
/// use biodivine_lib_io_logical::{ConversionOptions, LogicalModel, Renaming, Variable, VariableName};
/// use biodivine_lib_io_logical::bnet;
///
/// let mut model = LogicalModel::new();
/// let name = VariableName::new("NF-κB").expect("not empty");
/// model.add_variable(Variable::new(name)).expect("a new name");
///
/// assert!(bnet::from_logical(&model, &ConversionOptions::default()).is_err());
///
/// let options = ConversionOptions::default().with_renaming(Renaming::Allow);
/// let conversion = bnet::from_logical(&model, &options).expect("the name can be changed");
/// assert_eq!(conversion.value().to_string(), "targets, factors\nNF__B, NF__B\n");
/// assert_eq!(conversion.report()[0].code(), "renamed");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub struct ConversionOptions {
    renaming: Renaming,
    dynamics: Dynamics,
}

impl ConversionOptions {
    /// Sets what happens with names that the format cannot express.
    pub fn with_renaming(mut self, renaming: Renaming) -> Self {
        self.renaming = renaming;
        self
    }

    /// Sets what happens when the format cannot express the behavior of the model.
    pub fn with_dynamics(mut self, dynamics: Dynamics) -> Self {
        self.dynamics = dynamics;
        self
    }

    /// What happens with names that the format cannot express.
    pub fn renaming(&self) -> Renaming {
        self.renaming
    }

    /// What happens when the format cannot express the behavior of the model.
    pub fn dynamics(&self) -> Dynamics {
        self.dynamics
    }
}
