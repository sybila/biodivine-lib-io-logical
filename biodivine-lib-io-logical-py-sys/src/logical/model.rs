//! The model and its validation: [`PyLogicalModel`] and [`PyValidationIssue`].

use super::{
    PyAnnotations, PyFunctionSymbol, PyModelHistory, PyRegulation, PyUpdateFunction, PyVariable,
};
use crate::convert::{name, repr, wrap_all};
use crate::diagnostics::PySeverity;
use crate::errors::model_error;
use crate::macros::class;
use biodivine_lib_io_logical::{
    Annotations, Level, LogicalModel, ModelError, ValidationIssue, VariableName,
};
use pyo3::prelude::*;
use std::collections::BTreeMap;

class! {
    /// A problem that `LogicalModel.validate` found.
    frozen "ValidationIssue", PyValidationIssue(ValidationIssue);
    repr |it| repr("ValidationIssue", it);
    properties {
        /// A stable identifier of the kind of the problem, such as `unknown-variable`.
        code: &'static str;
        severity: PySeverity;
        /// The name of the variable with the problem. For a regulation, it is the target.
        variable: &str = |it| it.variable().as_str();
        message: String = |it| it.to_string();
    }

    fn __str__(&self) -> String {
        self.inner.to_string()
    }
}

class! {
    /// The common model of Boolean and multi-valued networks. All conversions between file formats
    /// go through it.
    mutable "LogicalModel", PyLogicalModel(LogicalModel);
    repr |it| {
        let variables = it.variables().len();
        let regulations = it.regulations().len();
        format!("LogicalModel(variables={variables}, regulations={regulations})")
    };
    properties {
        /// The name of the model for people, or `None`.
        name: Option<&str>;
        /// Who created the model, and when.
        history: PyModelHistory = |it| it.history().clone().into();
        /// The annotations of the model as a whole.
        annotations: PyAnnotations = |it| it.annotations().clone().into();
        /// The variables, in the order in which they were added.
        variables: Vec<PyVariable> = |it| wrap_all(it.variables());
        /// The regulations, in the order in which they were added.
        regulations: Vec<PyRegulation> = |it| wrap_all(it.regulations());
        /// The uninterpreted functions, in the order in which they were added.
        functions: Vec<PyFunctionSymbol> = |it| wrap_all(it.functions());
        /// Whether all variables have an update function that uses no uninterpreted functions.
        is_fully_specified: bool;
    }

    /// Creates an empty model.
    #[new]
    fn new() -> Self {
        LogicalModel::new().into()
    }

    fn set_name(&mut self, name: Option<String>) {
        self.inner.set_name(name);
    }

    fn set_history(&mut self, history: PyModelHistory) {
        *self.inner.history_mut() = history.into();
    }

    fn set_annotations(&mut self, annotations: PyAnnotations) {
        *self.inner.annotations_mut() = annotations.into();
    }

    /// The variable with the given name, or `None`.
    fn find_variable(&self, name: &str) -> PyResult<Option<PyVariable>> {
        let variable = self.inner.find_variable(&self::name(name)?);
        Ok(variable.cloned().map(Into::into))
    }

    /// Adds a variable to the end of the list.
    fn add_variable(&mut self, variable: PyVariable) -> PyResult<()> {
        let result = self.inner.add_variable(variable.into());
        result.map_err(model_error)
    }

    /// Removes a variable and all of its regulations, and returns the variable.
    fn remove_variable(&mut self, name: &str) -> PyResult<PyVariable> {
        let name = self::name(name)?;
        let variable = self.inner.remove_variable(&name).map(Into::into);
        variable.ok_or_else(|| unknown_variable(name))
    }

    /// Changes the names of variables in the whole model. The dictionary gives the new name for
    /// each old one.
    fn rename_variables(&mut self, names: BTreeMap<String, String>) -> PyResult<()> {
        let names = names.iter().map(|(old, new)| Ok((name(old)?, name(new)?)));
        let names = names.collect::<PyResult<_>>()?;
        self.inner.rename_variables(&names).map_err(model_error)
    }

    /// Sets or removes the display name of a variable.
    fn set_display_name(&mut self, name: &str, display_name: Option<String>) -> PyResult<()> {
        let result = self.inner.set_display_name(&self::name(name)?, display_name);
        result.map_err(model_error)
    }

    /// Sets the highest level of a variable.
    fn set_max_level(&mut self, name: &str, max_level: u32) -> PyResult<()> {
        let result = self.inner.set_max_level(&self::name(name)?, max_level);
        result.map_err(model_error)
    }

    /// Sets or removes the initial level of a variable.
    fn set_initial_level(&mut self, name: &str, initial_level: Option<u32>) -> PyResult<()> {
        let level = initial_level.map(Level::new);
        let result = self.inner.set_initial_level(&self::name(name)?, level);
        result.map_err(model_error)
    }

    fn set_variable_annotations(&mut self, name: &str, annotations: PyAnnotations) -> PyResult<()> {
        let name = self::name(name)?;
        let old = self.inner.variable_annotations_mut(&name);
        replace(old, annotations, || unknown_variable(name))
    }

    /// Sets or removes the update function of a variable.
    fn set_update_function(
        &mut self,
        name: &str,
        update_function: Option<PyUpdateFunction>,
    ) -> PyResult<()> {
        let (name, function) = (self::name(name)?, update_function.map(Into::into));
        let result = self.inner.set_update_function(&name, function);
        result.map_err(model_error)
    }

    /// The regulations with the given target.
    fn regulations_of(&self, target: &str) -> PyResult<Vec<PyRegulation>> {
        Ok(wrap_all(self.inner.regulations_of(&name(target)?)))
    }

    /// The regulation with the given source and target, or `None`.
    fn find_regulation(&self, source: &str, target: &str) -> PyResult<Option<PyRegulation>> {
        let regulation = self.inner.find_regulation(&name(source)?, &name(target)?);
        Ok(regulation.cloned().map(Into::into))
    }

    /// Adds a regulation to the end of the list. The model must not have another one with the same
    /// source and target.
    fn add_regulation(&mut self, regulation: PyRegulation) -> PyResult<()> {
        let result = self.inner.add_regulation(regulation.into());
        result.map_err(model_error)
    }

    /// Removes the regulation with the given source and target, and returns it.
    fn remove_regulation(&mut self, source: &str, target: &str) -> PyResult<PyRegulation> {
        let regulation = self.inner.remove_regulation(&name(source)?, &name(target)?);
        let regulation = regulation.map(Into::into);
        regulation.ok_or_else(|| unknown_regulation(source, target))
    }

    fn set_regulation_annotations(
        &mut self,
        source: &str,
        target: &str,
        annotations: PyAnnotations,
    ) -> PyResult<()> {
        let old = self.inner.regulation_annotations_mut(&name(source)?, &name(target)?);
        replace(old, annotations, || unknown_regulation(source, target))
    }

    /// The uninterpreted function with the given name, or `None`.
    fn find_function(&self, name: &str) -> PyResult<Option<PyFunctionSymbol>> {
        let function = self.inner.find_function(&self::name(name)?);
        Ok(function.cloned().map(Into::into))
    }

    /// Declares an uninterpreted function, which conditions can then use.
    fn add_function(&mut self, function: PyFunctionSymbol) -> PyResult<()> {
        let result = self.inner.add_function(function.into());
        result.map_err(model_error)
    }

    /// Removes the declaration of an uninterpreted function, and returns it. The update
    /// functions are not changed.
    fn remove_function(&mut self, name: &str) -> PyResult<PyFunctionSymbol> {
        let function = self.inner.remove_function(&self::name(name)?).map(Into::into);
        function.ok_or_else(|| unknown_function(name))
    }

    fn set_function_annotations(&mut self, name: &str, annotations: PyAnnotations) -> PyResult<()> {
        let old = self.inner.function_annotations_mut(&self::name(name)?);
        replace(old, annotations, || unknown_function(name))
    }

    /// Gives every variable without an update function and without regulators a function that keeps its
    /// level.
    fn turn_unknown_constants_into_inputs(&mut self) {
        self.inner.turn_unknown_constants_into_inputs();
    }

    /// Removes the update functions that only keep the level of their variable, and the regulations of
    /// these variables that are not inessential.
    fn turn_inputs_into_unknown_constants(&mut self) {
        self.inner.turn_inputs_into_unknown_constants();
    }

    /// Gives every variable without an update function a function that uses a new uninterpreted function
    /// of its regulators.
    fn turn_unknown_functions_into_symbols(&mut self) {
        self.inner.turn_unknown_functions_into_symbols();
    }

    /// Creates a Boolean model that behaves similarly to this one.
    fn boolean_encoding(&self, py: Python<'_>) -> Self {
        py.detach(|| self.inner.boolean_encoding()).into()
    }

    /// Changes the conditions of all update functions so that at most one term of a function holds
    /// in each state. The behavior of the model stays the same.
    ///
    /// The analysis of each update function stops after `max_steps`, and its remaining terms are then
    /// changed even if it is not necessary. Without this argument, it takes at most a few seconds for
    /// each function. Other threads can run, and Ctrl+C stops it.
    #[pyo3(signature = (*, max_steps = LogicalModel::DEFAULT_ANALYSIS_LIMIT))]
    fn make_terms_disjoint(&mut self, py: Python<'_>, max_steps: usize) -> PyResult<()> {
        let model = &mut self.inner;
        py.detach(|| cancel_this::on_python(|| model.make_terms_disjoint_with_limit(max_steps)))?;
        Ok(())
    }

    /// Checks the model, and returns all problems that were found.
    ///
    /// The analysis of each update function stops after `max_steps`, which is then one of the results.
    /// Without this argument, it takes at most a few seconds for each function. Other threads can run,
    /// and Ctrl+C stops it.
    #[pyo3(signature = (*, max_steps = LogicalModel::DEFAULT_ANALYSIS_LIMIT))]
    fn validate(&self, py: Python<'_>, max_steps: usize) -> PyResult<Vec<PyValidationIssue>> {
        let model = &self.inner;
        let issues =
            py.detach(|| cancel_this::on_python(|| model.validate_with_limit(max_steps)))?;
        Ok(wrap_all(&issues))
    }
}

fn unknown_variable(name: VariableName) -> PyErr {
    model_error(ModelError::UnknownVariable { name })
}

fn unknown_regulation(source: &str, target: &str) -> PyErr {
    model_error(format!(
        "the model has no regulation of `{target}` by `{source}`"
    ))
}

fn unknown_function(name: &str) -> PyErr {
    model_error(format!("the model has no function `{name}`"))
}

/// Replaces the annotations of a part of the model. It is an error when the part does not exist.
fn replace(
    old: Option<&mut Annotations>,
    annotations: PyAnnotations,
    error: impl FnOnce() -> PyErr,
) -> PyResult<()> {
    *old.ok_or_else(error)? = annotations.into();
    Ok(())
}
