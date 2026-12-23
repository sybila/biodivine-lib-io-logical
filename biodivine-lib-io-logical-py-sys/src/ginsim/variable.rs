//! The variables of a GINsim model: [`PyGinsimVariable`], and the parts that define its levels.

use super::{PyGinsimAnnotation, PyGinsimXmlElement};
use crate::convert::{repr, texts, unwrap_all, wrap_all};
use crate::errors::model_error;
use crate::macros::class;
use biodivine_lib_io_ginsim::{ExpressionTerm, Parameter, UpdateFunction, UpdateTerm, Variable};
use pyo3::exceptions::PyKeyError;
use pyo3::prelude::*;
use std::cell::Cell;
use std::collections::BTreeMap;

class! {
    /// A level of a variable, and the interactions that are active when it is selected.
    frozen "GinsimParameter", PyGinsimParameter(Parameter);
    repr |it| format!("GinsimParameter({}, {:?})", it.level(), it.interactions());
    properties {
        level: u32;
        /// The active interactions, in the order of the file.
        interactions: Vec<String> = |it| it.interactions().to_vec();
    }

    /// Creates a parameter from the level and the identifiers of the active edges.
    #[new]
    fn new(level: u32, interactions: Vec<String>) -> PyResult<Self> {
        let parameter = Parameter::new(level, interactions);
        Ok(parameter.map_err(model_error)?.into())
    }
}

class! {
    /// A level of a variable, and the expressions that select it.
    frozen "GinsimExpressionTerm", PyGinsimExpressionTerm(ExpressionTerm);
    repr |it| format!("GinsimExpressionTerm({}, {:?})", it.level(), it.expressions());
    properties {
        level: u32;
        /// The expressions as texts. When the term was read from a file, they can be invalid.
        expressions: Vec<String> = |it| it.expressions().to_vec();
    }

    #[new]
    fn new(level: u32, expressions: Vec<String>) -> PyResult<Self> {
        let term = ExpressionTerm::new(level, expressions);
        Ok(term.map_err(model_error)?.into())
    }
}

class! {
    /// A level of an update function, and the condition that selects it.
    frozen "GinsimUpdateTerm", PyGinsimUpdateTerm(UpdateTerm);
    repr |it| repr("GinsimUpdateTerm", it);
    properties {
        level: u32;
    }

    /// The condition as a text, for example `A >= 1 & !(B == 2)`.
    #[getter]
    fn condition(&self) -> String {
        // The library only prints the condition together with the level.
        let text = self.inner.to_string();
        let condition = text
            .split_once(": ")
            .map(|(_, condition)| condition.to_owned());
        condition.unwrap_or(text)
    }

    fn __str__(&self) -> String {
        self.inner.to_string()
    }
}

class! {
    /// The update function of a variable. Its value is the level of the first term that holds, and
    /// 0 when there is none.
    frozen "GinsimUpdateFunction", PyGinsimUpdateFunction(UpdateFunction);
    repr |it| format!("GinsimUpdateFunction({:?})", texts(it.terms()));
    properties {
        /// The terms, from the highest level to the lowest one.
        terms: Vec<PyGinsimUpdateTerm> = |it| wrap_all(it.terms());
    }

    /// Computes the value of the function in the state that is given by a dictionary with the level
    /// of each variable. A missing variable is a `KeyError`.
    fn evaluate(&self, levels: BTreeMap<String, u32>) -> PyResult<u32> {
        let missing = Cell::new(None);
        let value = self.inner.evaluate(|name| {
            levels.get(name).copied().unwrap_or_else(|| {
                missing.set(Some(name.to_owned()));
                0
            })
        });
        missing
            .take()
            .map_or(Ok(value), |name| Err(PyKeyError::new_err(name)))
    }
}

class! {
    /// A variable of a GINsim model.
    mutable "GinsimVariable", PyGinsimVariable(Variable);
    repr |it| repr("GinsimVariable", it.id());
    properties {
        /// The identifier, which expressions and edges use.
        id: &str;
        /// The name for users, or `None`.
        name: Option<&str>;
        max_level: u32;
        /// The level that the variable gets when none of its regulators is active, or `None`.
        base_level: Option<u32>;
        /// Whether the variable is an input, which keeps its level.
        is_input: bool;
        parameters: Vec<PyGinsimParameter> = |it| it.parameters().map(Into::into).collect();
        expression_terms: Vec<PyGinsimExpressionTerm> =
            |it| it.expression_terms().map(Into::into).collect();
        annotation: PyGinsimAnnotation;
        /// The coordinates `x` and `y` in the drawing of the model, or `None`.
        position: Option<(i32, i32)>;
        /// The whole content of the variable in the file.
        element: PyGinsimXmlElement = |it| it.element().clone().into();
        /// The elements in this variable that the format does not define.
        unknown_elements: Vec<PyGinsimXmlElement> = |it| wrap_all(it.unknown_elements());
    }

    /// Creates a variable with the levels 0 and 1 and without an update function.
    #[new]
    fn new(id: &str) -> PyResult<Self> {
        Ok(Variable::new(id).map_err(model_error)?.into())
    }

    /// Sets the name for users. An empty text removes it.
    fn set_name(&mut self, name: &str) -> PyResult<()> {
        self.inner.set_name(name).map_err(model_error)
    }

    fn set_max_level(&mut self, level: u32) {
        self.inner.set_max_level(level);
    }

    fn set_base_level(&mut self, level: Option<u32>) {
        self.inner.set_base_level(level);
    }

    /// Makes the variable an input.
    fn make_input(&mut self) {
        self.inner.make_input();
    }

    /// Makes the variable a normal variable, which is not an input.
    fn make_internal(&mut self) {
        self.inner.make_internal();
    }

    fn set_parameters(&mut self, parameters: Vec<PyGinsimParameter>) {
        let parameters: Vec<Parameter> = unwrap_all(parameters);
        self.inner.set_parameters(parameters);
    }

    fn set_expression_terms(&mut self, terms: Vec<PyGinsimExpressionTerm>) {
        let terms: Vec<ExpressionTerm> = unwrap_all(terms);
        self.inner.set_expression_terms(terms);
    }

    fn set_annotation(&mut self, annotation: PyGinsimAnnotation) {
        self.inner.set_annotation(annotation.into());
    }

    fn set_position(&mut self, x: i32, y: i32) {
        self.inner.set_position(x, y);
    }
}
