//! The `.cfg` file: [`PyRunConfigModel`] and its parts.

use super::PyMaBoSSComment;
use crate::convert::{expression, repr, unwrap_all, wrap_all};
use crate::diagnostics::{PyParsed, parsed};
use crate::errors::{at_index, derivation_error, model_error};
use crate::macros::{class, items};
use biodivine_lib_io_maboss::{
    Expression, IStateGroup, IStateTerm, NodeAttribute, NodeSchedule, ParameterAssignment,
    RunConfigElement, RunConfigModel, RunSetting, ScheduleEntry, config_dialect,
};
use pyo3::prelude::*;
use std::collections::BTreeMap;

fn parse(text: &str) -> PyResult<Expression> {
    expression(config_dialect(), text)
}

fn print(expression: &Expression) -> String {
    config_dialect().print_expression(expression)
}

class! {
    /// The value of a parameter, such as `$rate = 0.5;`.
    frozen "ParameterAssignment", PyParameterAssignment(ParameterAssignment);
    repr |it| format!("ParameterAssignment({:?}, {:?})", it.name(), print(it.value()));
    properties {
        /// The name of the parameter, without the `$`.
        name: &str;
        /// The expression as a text.
        value: String = |it| print(it.value());
    }

    /// Creates a value for the parameter with the given name, which does not include the `$`.
    #[new]
    fn new(name: &str, value: &str) -> PyResult<Self> {
        let parameter = ParameterAssignment::new(name, parse(value)?);
        Ok(parameter.map_err(model_error)?.into())
    }
}

class! {
    /// A setting of the simulation, such as `max_time = 10;`.
    frozen "RunSetting", PyRunSetting(RunSetting);
    repr |it| format!("RunSetting({:?}, {:?})", it.key(), print(it.value()));
    properties {
        key: &str;
        /// The expression as a text.
        value: String = |it| print(it.value());
    }

    #[new]
    fn new(key: &str, value: &str) -> PyResult<Self> {
        let setting = RunSetting::new(key, parse(value)?);
        Ok(setting.map_err(model_error)?.into())
    }
}

class! {
    /// An attribute of a node, such as `A.istate = 1;`.
    frozen "NodeAttribute", PyNodeAttribute(NodeAttribute);
    repr |it| {
        let (node, name, value) = (it.node(), it.name(), print(it.value()));
        format!("NodeAttribute({node:?}, {name:?}, {value:?})")
    };
    properties {
        /// The name of the node.
        node: &str;
        /// The name of the attribute.
        name: &str;
        /// The expression as a text.
        value: String = |it| print(it.value());
    }

    #[new]
    fn new(node: &str, name: &str, value: &str) -> PyResult<Self> {
        let attribute = NodeAttribute::new(node, name, parse(value)?);
        Ok(attribute.map_err(model_error)?.into())
    }
}

class! {
    /// A time and the value from this time on, as a part of a `NodeSchedule`.
    frozen "ScheduleEntry", PyScheduleEntry(ScheduleEntry);
    repr |it| format!("ScheduleEntry({:?}, {:?})", it.time(), print(it.value()));
    properties {
        /// The time, as it is written in the file.
        time: &str;
        /// The expression as a text.
        value: String = |it| print(it.value());
    }

    /// Creates an entry. The time is a text with a number, for example `"0.5"`.
    #[new]
    fn new(time: &str, value: &str) -> PyResult<Self> {
        let entry = ScheduleEntry::new(time, parse(value)?);
        Ok(entry.map_err(model_error)?.into())
    }
}

class! {
    /// An attribute of a node that changes in time.
    frozen "NodeSchedule", PyNodeSchedule(NodeSchedule);
    repr |it| format!("NodeSchedule({:?}, entries={})", it.node(), it.entries().len());
    properties {
        /// The name of the node.
        node: &str;
        /// The name of the attribute. MaBoSS only uses `schedule`.
        name: &str;
        entries: Vec<PyScheduleEntry> = |it| wrap_all(it.entries());
    }

    #[new]
    fn new(node: &str, name: &str, entries: Vec<PyScheduleEntry>) -> PyResult<Self> {
        let schedule = NodeSchedule::new(node, name, unwrap_all(entries));
        Ok(schedule.map_err(model_error)?.into())
    }
}

class! {
    /// A possible initial state of a group of nodes, with its probability.
    frozen "IStateTerm", PyIStateTerm(IStateTerm);
    repr |it| repr("IStateTerm", it);
    properties {
        /// The expression as a text. MaBoSS divides it by the sum of the probabilities in the
        /// group.
        probability: String = |it| print(it.probability());
        /// The states of the nodes, as texts with expressions.
        states: Vec<String> = |it| it.states().iter().map(print).collect();
    }

    /// Creates a possible state. There is one item of `states` for each node of the group.
    #[new]
    fn new(probability: &str, states: Vec<String>) -> PyResult<Self> {
        let states = states.iter().map(|state| parse(state));
        let term = IStateTerm::new(parse(probability)?, states.collect::<PyResult<_>>()?);
        Ok(term.map_err(model_error)?.into())
    }

    fn __str__(&self) -> String {
        self.inner.to_string()
    }
}

class! {
    /// The initial states of a group of nodes.
    frozen "IStateGroup", PyIStateGroup(IStateGroup);
    repr |it| format!("IStateGroup({:?}, terms={})", it.nodes(), it.terms().len());
    properties {
        /// The names of the nodes.
        nodes: Vec<String> = |it| it.nodes().to_vec();
        terms: Vec<PyIStateTerm> = |it| wrap_all(it.terms());
    }

    #[new]
    fn new(nodes: Vec<String>, terms: Vec<PyIStateTerm>) -> PyResult<Self> {
        let nodes: Vec<&str> = nodes.iter().map(String::as_str).collect();
        let group = IStateGroup::new(&nodes, unwrap_all(terms));
        Ok(group.map_err(model_error)?.into())
    }
}

items! {
    /// An item of a configuration.
    PyRunConfigElement(RunConfigElement) {
        /// The value of a parameter.
        Parameter(PyParameterAssignment),
        /// A setting of the simulation.
        Setting(PyRunSetting),
        /// An attribute of a node.
        NodeAttribute(PyNodeAttribute),
        /// An attribute of a node that changes in time.
        NodeSchedule(PyNodeSchedule),
        /// The initial states of a group of nodes.
        IStateGroup(PyIStateGroup),
        /// A comment.
        Comment(PyMaBoSSComment),
    }
}

class! {
    /// The content of a `.cfg` file. `str(config)` gives the text of the file.
    mutable "RunConfigModel", PyRunConfigModel(RunConfigModel);
    repr |it| format!("RunConfigModel(elements={})", it.elements().len());
    properties {
        /// The parameters. When there are several values for a parameter, the last one is used.
        parameters: Vec<PyParameterAssignment> = |it| wrap_all(it.parameters());
        /// The settings of the simulation.
        settings: Vec<PyRunSetting> = |it| wrap_all(it.settings());
        node_attributes: Vec<PyNodeAttribute> = |it| wrap_all(it.node_attributes());
        /// The attributes of nodes that change in time.
        schedules: Vec<PyNodeSchedule> = |it| wrap_all(it.schedules());
        /// The initial states of groups of nodes.
        istate_groups: Vec<PyIStateGroup> = |it| wrap_all(it.istate_groups());
    }

    /// Creates a configuration without content.
    #[new]
    fn new() -> Self {
        RunConfigModel::new().into()
    }

    /// Reads the text of a `.cfg` file.
    #[staticmethod]
    fn parse(py: Python<'_>, input: &str) -> PyResult<PyParsed> {
        parsed::<_, Self>(py.detach(|| RunConfigModel::parse(input)))
    }

    /// All items, in the order of the file. The classes are `ParameterAssignment`, `RunSetting`,
    /// `NodeAttribute`, `NodeSchedule`, `IStateGroup` and `MaBoSSComment`.
    #[getter]
    fn elements(&self) -> PyResult<Vec<PyRunConfigElement>> {
        let elements = self.inner.elements().iter().cloned();
        elements.map(PyRunConfigElement::try_from).collect()
    }

    /// Adds an item at the end.
    fn add_element(&mut self, element: PyRunConfigElement) {
        self.inner.add_element(element.into());
    }

    /// Removes and returns the item of `elements` at the given position.
    fn remove_element(&mut self, index: usize) -> PyResult<PyRunConfigElement> {
        at_index::<_, RunConfigElement>(self.inner.remove_element(index), index)?.try_into()
    }

    /// Computes the values of all parameters, as a dictionary with their names.
    fn parameter_values(&self) -> PyResult<BTreeMap<String, f64>> {
        self.inner.parameter_values().map_err(derivation_error)
    }

    fn __str__(&self, py: Python<'_>) -> String {
        py.detach(|| self.inner.to_string())
    }
}

/// Adds the content of this file to the Python module.
pub(super) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<PyRunConfigModel>()?;
    module.add_class::<PyParameterAssignment>()?;
    module.add_class::<PyRunSetting>()?;
    module.add_class::<PyNodeAttribute>()?;
    module.add_class::<PyNodeSchedule>()?;
    module.add_class::<PyScheduleEntry>()?;
    module.add_class::<PyIStateGroup>()?;
    module.add_class::<PyIStateTerm>()
}
