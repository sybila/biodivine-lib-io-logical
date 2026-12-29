mod parser;

use crate::comment::Comment;
use crate::dialect::config_dialect;
use crate::error::ModelError;
use crate::file_kind::{FileKind, is_number};
use biodivine_lib_io_core::{Expression, ParseError, Parsed};
use std::fmt::{self, Display};
use std::str::FromStr;

/// The content of a `.cfg` file: the parameters of a network and the settings of its simulation.
///
/// ```
/// use biodivine_lib_io_maboss::RunConfigModel;
///
/// let file = "$up = 0.5;\nmax_time = 100;\nA.istate = 1;\n[B].istate = 0.3 [1], 0.7 [0];\n";
/// let config = RunConfigModel::parse(file).expect("valid").into_value();
/// assert_eq!(config.parameters().next().unwrap().name(), "up");
/// assert_eq!(config.settings().next().unwrap().key(), "max_time");
/// assert_eq!(config.to_string(), file);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct RunConfigModel {
    elements: Vec<RunConfigElement>,
}

/// One element of a [`RunConfigModel`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum RunConfigElement {
    /// A value of a parameter, as in `$up = 0.5;`.
    Parameter(ParameterAssignment),
    /// A setting of the simulation, as in `max_time = 100;`.
    Setting(RunSetting),
    /// An attribute of a node, as in `A.istate = 1;`.
    NodeAttribute(NodeAttribute),
    /// An attribute of a node that changes in time, as in `A.schedule = 20: 1, 40: 0;`.
    NodeSchedule(NodeSchedule),
    /// The initial states of a group of nodes, as in `[A, B].istate = 0.5 [0, 1], 0.5 [1, 0];`.
    IStateGroup(IStateGroup),
    /// A comment.
    Comment(Comment),
}

impl RunConfigModel {
    /// Creates a configuration without content.
    pub fn new() -> Self {
        Self::default()
    }

    /// Parses a `.cfg` file.
    ///
    /// The names of settings and attributes are not checked, because they depend on the version of
    /// MaBoSS.
    ///
    /// # Errors
    ///
    /// Returns a [`ParseError`] with the problems of the whole file. The documentation of the
    /// [crate](crate) lists their codes.
    pub fn parse(input: &str) -> Result<Parsed<Self>, ParseError> {
        parser::parse(input)
    }

    /// The content, in the order of the file.
    pub fn elements(&self) -> &[RunConfigElement] {
        &self.elements
    }

    /// The parameters, in the order of the file. When there are several values for a parameter, the
    /// last one is valid. The method [`RunConfigModel::parameter_values`] computes the values.
    pub fn parameters(&self) -> impl Iterator<Item = &ParameterAssignment> {
        self.elements.iter().filter_map(|element| match element {
            RunConfigElement::Parameter(parameter) => Some(parameter),
            _ => None,
        })
    }

    /// The settings of the simulation, in the order of the file.
    pub fn settings(&self) -> impl Iterator<Item = &RunSetting> {
        self.elements.iter().filter_map(|element| match element {
            RunConfigElement::Setting(setting) => Some(setting),
            _ => None,
        })
    }

    /// The attributes of nodes, in the order of the file.
    pub fn node_attributes(&self) -> impl Iterator<Item = &NodeAttribute> {
        self.elements.iter().filter_map(|element| match element {
            RunConfigElement::NodeAttribute(attribute) => Some(attribute),
            _ => None,
        })
    }

    /// The attributes of nodes that change in time, in the order of the file.
    pub fn schedules(&self) -> impl Iterator<Item = &NodeSchedule> {
        self.elements.iter().filter_map(|element| match element {
            RunConfigElement::NodeSchedule(schedule) => Some(schedule),
            _ => None,
        })
    }

    /// The initial states of groups of nodes, in the order of the file.
    pub fn istate_groups(&self) -> impl Iterator<Item = &IStateGroup> {
        self.elements.iter().filter_map(|element| match element {
            RunConfigElement::IStateGroup(group) => Some(group),
            _ => None,
        })
    }

    /// Adds an element at the end.
    ///
    /// ```
    /// use biodivine_lib_io_core::parse_expression;
    /// use biodivine_lib_io_maboss::{
    ///     ParameterAssignment, RunConfigElement, RunConfigModel, config_dialect,
    /// };
    ///
    /// let mut config = RunConfigModel::new();
    /// let value = parse_expression(config_dialect(), "1 / 24").expect("valid").into_value();
    /// let parameter = ParameterAssignment::new("hour", value).expect("valid");
    /// config.add_element(RunConfigElement::Parameter(parameter));
    /// assert_eq!(config.to_string(), "$hour = 1 / 24;\n");
    /// ```
    pub fn add_element(&mut self, element: RunConfigElement) {
        self.elements.push(element);
    }

    /// Removes the element at the given index of [`RunConfigModel::elements`], and returns it.
    /// Returns `None` when there is no such element.
    pub fn remove_element(&mut self, index: usize) -> Option<RunConfigElement> {
        (index < self.elements.len()).then(|| self.elements.remove(index))
    }
}

impl FromStr for RunConfigModel {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s).map(Parsed::into_value)
    }
}

impl Display for RunConfigModel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.elements
            .iter()
            .try_for_each(|element| writeln!(f, "{element}"))
    }
}

impl Display for RunConfigElement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let print = |expression: &Expression| config_dialect().print_expression(expression);
        match self {
            RunConfigElement::Parameter(parameter) => {
                write!(f, "${} = {};", parameter.name, print(&parameter.value))
            }
            RunConfigElement::Setting(setting) => {
                write!(f, "{} = {};", setting.key, print(&setting.value))
            }
            RunConfigElement::NodeAttribute(attribute) => {
                let NodeAttribute { node, name, value } = attribute;
                write!(f, "{node}.{name} = {};", print(value))
            }
            RunConfigElement::NodeSchedule(schedule) => {
                let print_entry = |ScheduleEntry { time, value }: &ScheduleEntry| {
                    format!("{time}: {}", print(value))
                };
                let entries: Vec<String> = schedule.entries.iter().map(print_entry).collect();
                let NodeSchedule { node, name, .. } = schedule;
                write!(f, "{node}.{name} = {};", entries.join(", "))
            }
            RunConfigElement::IStateGroup(group) => {
                let terms: Vec<String> = group.terms.iter().map(IStateTerm::to_string).collect();
                let nodes = group.nodes.join(", ");
                write!(f, "[{nodes}].istate = {};", terms.join(", "))
            }
            RunConfigElement::Comment(comment) => comment.fmt(f),
        }
    }
}

/// A value of a parameter, as in `$up = 0.5;`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ParameterAssignment {
    name: String,
    value: Expression,
}

impl ParameterAssignment {
    /// Creates a value for the parameter with the given name, which does not include the `$`.
    ///
    /// # Errors
    ///
    /// Returns a [`ModelError`] when the name or the expression is not valid in a `.cfg` file.
    pub fn new(name: &str, value: Expression) -> Result<Self, ModelError> {
        Ok(Self {
            name: FileKind::Config.check_name(name)?,
            value: FileKind::Config.check_expression(value)?,
        })
    }

    /// The name of the parameter, without the `$`.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The value. It can use the parameters before this one.
    pub fn value(&self) -> &Expression {
        &self.value
    }
}

/// A setting of the simulation, as in `max_time = 100;`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RunSetting {
    key: String,
    value: Expression,
}

impl RunSetting {
    /// Creates a setting.
    ///
    /// # Errors
    ///
    /// Returns a [`ModelError`] when the key or the expression is not valid in a `.cfg` file. The
    /// key `custom_pop_output` is not valid, because it is only for models with a population.
    pub fn new(key: &str, value: Expression) -> Result<Self, ModelError> {
        if key == parser::POPULATION_SETTING {
            let name = key.to_owned();
            return Err(ModelError::InvalidName { name });
        }
        Ok(Self {
            key: FileKind::Config.check_name(key)?,
            value: FileKind::Config.check_expression(value)?,
        })
    }

    /// The name of the setting.
    pub fn key(&self) -> &str {
        &self.key
    }

    /// The value.
    pub fn value(&self) -> &Expression {
        &self.value
    }
}

/// An attribute of a node, as in `A.istate = 1;`.
///
/// The most common ones are `istate`, the initial state of the node, and `is_internal`, which hides
/// the node in the results.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct NodeAttribute {
    node: String,
    name: String,
    value: Expression,
}

impl NodeAttribute {
    /// Creates an attribute of the node with the given name.
    ///
    /// # Errors
    ///
    /// Returns a [`ModelError`] when a name or the expression is not valid in a `.cfg` file.
    pub fn new(node: &str, name: &str, value: Expression) -> Result<Self, ModelError> {
        Ok(Self {
            node: FileKind::Config.check_name(node)?,
            name: FileKind::Config.check_name(name)?,
            value: FileKind::Config.check_expression(value)?,
        })
    }

    /// The name of the node.
    pub fn node(&self) -> &str {
        &self.node
    }

    /// The name of the attribute.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The value.
    pub fn value(&self) -> &Expression {
        &self.value
    }
}

/// An attribute of a node that changes in time, as in `A.schedule = 20: 1, 40: 0;`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct NodeSchedule {
    node: String,
    name: String,
    entries: Vec<ScheduleEntry>,
}

/// One time of a [`NodeSchedule`], with the value that starts at this time.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ScheduleEntry {
    time: String,
    value: Expression,
}

impl NodeSchedule {
    /// Creates a schedule for an attribute of the node with the given name.
    ///
    /// # Errors
    ///
    /// Returns a [`ModelError`] when a name is not valid in a `.cfg` file, or there are no entries.
    pub fn new(node: &str, name: &str, entries: Vec<ScheduleEntry>) -> Result<Self, ModelError> {
        Ok(Self {
            node: FileKind::Config.check_name(node)?,
            name: FileKind::Config.check_name(name)?,
            entries: not_empty("entries", entries)?,
        })
    }

    /// The name of the node.
    pub fn node(&self) -> &str {
        &self.node
    }

    /// The name of the attribute. MaBoSS only uses `schedule`.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The times and values. There is at least one.
    pub fn entries(&self) -> &[ScheduleEntry] {
        &self.entries
    }
}

impl ScheduleEntry {
    /// Creates an entry. The time is a number without a sign, for example `20` or `0.5`.
    ///
    /// # Errors
    ///
    /// Returns a [`ModelError`] when the time is not such a number, or the expression is not valid
    /// in a `.cfg` file.
    pub fn new(time: &str, value: Expression) -> Result<Self, ModelError> {
        let time = time.to_owned();
        if !is_number(&time) {
            return Err(ModelError::InvalidTime { time });
        }
        let value = FileKind::Config.check_expression(value)?;
        Ok(Self { time, value })
    }

    /// The time, as it is written in the file.
    pub fn time(&self) -> &str {
        &self.time
    }

    /// The value from this time on.
    pub fn value(&self) -> &Expression {
        &self.value
    }
}

/// The initial states of a group of nodes, as in `[A, B].istate = 0.5 [0, 1], 0.5 [1, 0];`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct IStateGroup {
    nodes: Vec<String>,
    terms: Vec<IStateTerm>,
}

/// One possible initial state of an [`IStateGroup`], with its probability.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct IStateTerm {
    probability: Expression,
    states: Vec<Expression>,
}

impl IStateGroup {
    /// Creates the initial states of the nodes with the given names.
    ///
    /// # Errors
    ///
    /// Returns a [`ModelError`] when a name is not valid in a `.cfg` file, or a list is empty.
    pub fn new(nodes: &[&str], terms: Vec<IStateTerm>) -> Result<Self, ModelError> {
        let nodes = nodes.iter().map(|name| FileKind::Config.check_name(name));
        Ok(Self {
            nodes: not_empty("nodes", nodes.collect::<Result<_, _>>()?)?,
            terms: not_empty("terms", terms)?,
        })
    }

    /// The names of the nodes. There is at least one.
    pub fn nodes(&self) -> &[String] {
        &self.nodes
    }

    /// The possible states. There is at least one.
    pub fn terms(&self) -> &[IStateTerm] {
        &self.terms
    }
}

impl IStateTerm {
    /// Creates a possible state from its probability and from the state of each node.
    ///
    /// The number of states is not compared with the number of nodes in the group.
    ///
    /// # Errors
    ///
    /// Returns a [`ModelError`] when an expression is not valid in a `.cfg` file, or there are no
    /// states.
    pub fn new(probability: Expression, states: Vec<Expression>) -> Result<Self, ModelError> {
        let states = states.into_iter();
        let states = states.map(|state| FileKind::Config.check_expression(state));
        Ok(Self {
            probability: FileKind::Config.check_expression(probability)?,
            states: not_empty("states", states.collect::<Result<_, _>>()?)?,
        })
    }

    /// The probability. MaBoSS divides it by the sum of all probabilities of the group.
    pub fn probability(&self) -> &Expression {
        &self.probability
    }

    /// The states of the nodes, in the order of [`IStateGroup::nodes`].
    pub fn states(&self) -> &[Expression] {
        &self.states
    }
}

impl Display for IStateTerm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // The grammar of MaBoSS needs parentheses around everything that has an operator or a call.
        let print = |expression: &Expression| {
            let text = config_dialect().print_expression(expression);
            match expression {
                Expression::Identifier { .. } | Expression::Literal { .. } => text,
                _ => format!("({text})"),
            }
        };
        let states: Vec<String> = self.states.iter().map(print).collect();
        write!(f, "{} [{}]", print(&self.probability), states.join(", "))
    }
}

fn not_empty<T>(what: &'static str, list: Vec<T>) -> Result<Vec<T>, ModelError> {
    match list.is_empty() {
        true => Err(ModelError::EmptyList { what }),
        false => Ok(list),
    }
}
