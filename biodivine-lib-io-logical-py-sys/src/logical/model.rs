//! The model and its validation: [`PyLogicalModel`] and [`PyValidationIssue`].

use super::{PyAnnotations, PyFunctionSymbol, PyRegulation, PyUpdateFunction, PyVariable};
use crate::convert::{name, repr, wrap_all};
use crate::diagnostics::PySeverity;
use crate::errors::{at_index, model_error};
use crate::macros::class;
use biodivine_lib_io_logical::{LogicalModel, ModelError, ValidationIssue, VariableName};
use pyo3::prelude::*;
use std::collections::BTreeMap;

class! {
    /// A problem that `LogicalModel.validate` found.
    frozen "ValidationIssue", PyValidationIssue(ValidationIssue);
    repr |it| repr("ValidationIssue", it);
    properties {
        /// A stable identifier of the kind of the problem, such as `duplicate-variable`.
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
        /// The annotations of the model as a whole.
        annotations: PyAnnotations = |it| it.annotations().clone().into();
        /// The variables, in the order in which they were added.
        variables: Vec<PyVariable> = |it| wrap_all(it.variables());
        /// The regulations, in the order in which they were added.
        regulations: Vec<PyRegulation> = |it| wrap_all(it.regulations());
        /// The uninterpreted functions, in the order in which they were added.
        functions: Vec<PyFunctionSymbol> = |it| wrap_all(it.functions());
    }

    /// Creates an empty model.
    #[new]
    fn new() -> Self {
        LogicalModel::new().into()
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

    /// Replaces the variable that has the same name as the given one.
    fn set_variable(&mut self, variable: PyVariable) -> PyResult<()> {
        let name = variable.inner.name().clone();
        let old = self.inner.find_variable_mut(&name);
        *old.ok_or_else(|| unknown_variable(name))? = variable.into();
        Ok(())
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

    /// Adds a regulation to the end of the list.
    fn add_regulation(&mut self, regulation: PyRegulation) -> PyResult<()> {
        let result = self.inner.add_regulation(regulation.into());
        result.map_err(model_error)
    }

    /// Removes and returns the item of `regulations` at the given position.
    fn remove_regulation(&mut self, index: usize) -> PyResult<PyRegulation> {
        at_index(self.inner.remove_regulation(index), index)
    }

    /// The uninterpreted function with the given name, or `None`.
    fn find_function(&self, name: &str) -> Option<PyFunctionSymbol> {
        self.inner.find_function(name).cloned().map(Into::into)
    }

    /// Declares an uninterpreted function, which conditions can then use.
    fn add_function(&mut self, function: PyFunctionSymbol) -> PyResult<()> {
        let result = self.inner.add_function(function.into());
        result.map_err(model_error)
    }

    /// Removes the declaration of an uninterpreted function, and returns it. The update
    /// functions are not changed.
    fn remove_function(&mut self, name: &str) -> PyResult<PyFunctionSymbol> {
        let function = self.inner.remove_function(name).map(Into::into);
        let message = || format!("the model has no function `{name}`");
        function.ok_or_else(|| crate::errors::ModelError::new_err(message()))
    }

    /// Whether the variable has an update function that keeps its level.
    fn is_input(&self, name: &str) -> PyResult<bool> {
        Ok(self.inner.is_input(&self::name(name)?))
    }

    /// Whether the variable has no update function, or an update function that uses an uninterpreted
    /// function.
    fn is_partially_specified(&self, name: &str) -> PyResult<bool> {
        Ok(self.inner.is_partially_specified(&self::name(name)?))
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
    /// This can take long for large functions. Other threads can run, and Ctrl+C stops it.
    fn make_terms_disjoint(&mut self, py: Python<'_>) -> PyResult<()> {
        py.detach(|| cancel_this::on_python(|| self.inner.make_terms_disjoint()))?;
        Ok(())
    }

    /// Checks the model, and returns all problems that were found.
    ///
    /// This can take long for large functions. Other threads can run, and Ctrl+C stops it.
    fn validate(&self, py: Python<'_>) -> PyResult<Vec<PyValidationIssue>> {
        let issues = py.detach(|| cancel_this::on_python(|| self.inner.validate()))?;
        Ok(wrap_all(&issues))
    }
}

fn unknown_variable(name: VariableName) -> PyErr {
    model_error(ModelError::UnknownVariable { name })
}
