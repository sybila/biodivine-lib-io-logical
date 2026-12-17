//! The initial states of the model: the `GINsim-data/initialState` entry of the archive.
//!
//! GINsim stores initial states beside the graph document, in an entry of its own. Each state is
//! a named assignment of a level to every variable of the model, written `Name;level` pairs
//! separated by spaces; the entry can also hold *inputs*, the same shape, naming the values the
//! input variables take. Seven of the archives of the corpus hold an empty entry
//! (`<initialStates/>`), and some hold tokens the shape does not cover (a name with two level
//! parts, `CDH1;1;2`); those tokens are kept as written and reported, never dropped.

/// The initial states and inputs an archive's `initialState` entry holds.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct InitialConditions {
    pub(crate) states: Vec<InitialCondition>,
    pub(crate) inputs: Vec<InitialCondition>,
}

impl InitialConditions {
    /// The initial states, in document order.
    pub fn states(&self) -> &[InitialCondition] {
        &self.states
    }

    /// The inputs — the values the input variables take — in document order.
    pub fn inputs(&self) -> &[InitialCondition] {
        &self.inputs
    }
}

/// One named initial state (or input): an assignment of levels to variables.
///
/// `name` is the name the entry gives it (`None` when the element carries no name attribute);
/// `value` is the `value` attribute exactly as written; `assignments` are the pairs the value
/// holds in the shape the format uses; `malformed` holds the tokens of the value that are not in
/// that shape, exactly as written, so that nothing is lost.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct InitialCondition {
    pub(crate) name: Option<String>,
    pub(crate) value: String,
    pub(crate) assignments: Vec<LevelAssignment>,
    pub(crate) malformed: Vec<String>,
}

impl InitialCondition {
    /// The name the entry gives the state, or [`None`] when it carries none.
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// The `value` attribute exactly as written.
    pub fn value(&self) -> &str {
        &self.value
    }

    /// The assignments the value holds, in the order the value wrote them.
    pub fn assignments(&self) -> &[LevelAssignment] {
        &self.assignments
    }

    /// The tokens of the value that are not a variable name and a level, exactly as written.
    pub fn malformed_tokens(&self) -> &[String] {
        &self.malformed
    }
}

/// One `variable;level` pair of an initial state.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LevelAssignment {
    pub(crate) variable: String,
    pub(crate) level: u32,
}

impl LevelAssignment {
    /// The id of the variable the pair names.
    pub fn variable(&self) -> &str {
        &self.variable
    }

    /// The level the pair assigns.
    pub fn level(&self) -> u32 {
        self.level
    }
}
