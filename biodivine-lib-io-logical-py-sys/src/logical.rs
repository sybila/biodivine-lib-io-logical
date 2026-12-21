//! The common intermediate model: [`PyLogicalModel`] and the classes of its variables, update
//! functions, conditions, regulations and annotations.
//!
//! Names, levels and positions are flattened to Python `str` and `int`: the Rust types
//! `VariableName`, `Level` and `Position` are newtypes over a validated string or integer, and a
//! Python caller passes the string or integer directly — every entry point that takes one
//! validates it as the Rust constructor does and raises [`FormatError`](crate::PyFormatError)
//! when it is invalid.

use biodivine_lib_io_logical::{
    AnalysisOptions, Annotation, Annotations, ComparisonOperator, Condition, Essentiality, Level,
    LogicalModel, ModelError, Person, Position, Regulation, Sign, Term, UpdateFunction, Variable,
    VariableName,
};
use pyo3::Py;
use pyo3::prelude::*;
use pyo3::types::PyAny;

use crate::conversion::PyNameRewriting;
use crate::errors::{Result, format_error};

/// Builds the Rust variable name from a Python string.
pub(crate) fn variable_name(name: &str) -> Result<VariableName> {
    VariableName::new(name).map_err(format_error)
}

/// The common intermediate model: an ordered list of variables and an ordered list of
/// regulations between them, with annotations.
///
/// The mirror of `biodivine_lib_io_logical::LogicalModel`. Variables keep the order of their
/// source; a variable's update function is either unknown (an input when nothing regulates it,
/// partially specified otherwise) or an ordered list of terms and a default level, where the
/// first term whose condition holds wins.
#[pyclass(
    module = "biodivine_sys.io_logical",
    from_py_object,
    name = "LogicalModel"
)]
#[derive(Debug, Clone, Default)]
pub struct PyLogicalModel {
    inner: LogicalModel,
}

impl PyLogicalModel {
    /// The Rust model behind the wrapper.
    ///
    /// The Rust bridge: code in another crate that holds a wrapped model (the aggregate
    /// extension's conversions between the BMA wrapper and the common model) reaches the Rust
    /// value through it.
    pub fn inner(&self) -> &LogicalModel {
        &self.inner
    }

    /// Wraps a Rust model.
    ///
    /// The Rust bridge: code in another crate that converts to the common model (the aggregate
    /// extension's conversions between the BMA wrapper and the common model) wraps the Rust value
    /// through it.
    pub fn from_inner(inner: LogicalModel) -> Self {
        PyLogicalModel { inner }
    }
}

#[pymethods]
impl PyLogicalModel {
    /// An empty model.
    #[new]
    fn new() -> Self {
        Self::default()
    }

    /// The annotations of the model as a whole.
    #[getter]
    fn annotations(&self) -> PyAnnotations {
        PyAnnotations {
            inner: self.inner.annotations().clone(),
        }
    }

    /// Sets the annotations of the model as a whole.
    fn set_annotations(&mut self, annotations: &PyAnnotations) {
        self.inner.set_annotations(annotations.inner.clone());
    }

    /// The variables, in source order.
    #[getter]
    fn variables(&self) -> Vec<PyVariable> {
        self.inner
            .variables()
            .iter()
            .map(|variable| PyVariable {
                inner: variable.clone(),
            })
            .collect()
    }

    /// The number of variables.
    fn __len__(&self) -> usize {
        self.inner.variables().len()
    }

    /// Two models are equal when every variable, level, term and regulation is equal.
    fn __eq__(&self, other: &Bound<'_, PyAny>) -> bool {
        other
            .extract::<Self>()
            .is_ok_and(|other| self.inner == other.inner)
    }

    /// The variable named `name`, or `None`.
    fn find_variable(&self, name: &str) -> Result<Option<PyVariable>> {
        let name = variable_name(name)?;
        Ok(self.inner.find_variable(&name).map(|variable| PyVariable {
            inner: variable.clone(),
        }))
    }

    /// Adds a variable. Fails when its name is taken or invalid.
    fn add_variable(&mut self, variable: &PyVariable) -> Result<()> {
        self.inner
            .add_variable(variable.inner.clone())
            .map_err(format_error)
    }

    /// Removes the variable named `name` and returns it.
    fn remove_variable(&mut self, name: &str) -> Result<PyVariable> {
        let name = variable_name(name)?;
        let index = self
            .inner
            .find_variable(&name)
            .ok_or_else(|| format_error(ModelError::UnknownVariable { name: name.clone() }))?;
        let cloned = PyVariable {
            inner: index.clone(),
        };
        self.inner.remove_variable(&name).map_err(format_error)?;
        Ok(cloned)
    }

    /// The regulations, in source order.
    #[getter]
    fn regulations(&self) -> Vec<PyRegulation> {
        self.inner
            .regulations()
            .iter()
            .map(|regulation| PyRegulation::from_inner(regulation.clone()))
            .collect()
    }

    /// The regulations whose target is `name`, in source order.
    fn regulations_of(&self, name: &str) -> Result<Vec<PyRegulation>> {
        let name = variable_name(name)?;
        Ok(self
            .inner
            .regulations_of(&name)
            .map(|regulation| PyRegulation::from_inner(regulation.clone()))
            .collect())
    }

    /// Adds a regulation. Fails when an endpoint is not a variable of the model.
    fn add_regulation(&mut self, regulation: &PyRegulation) -> Result<()> {
        self.inner
            .add_regulation(regulation.inner.clone())
            .map_err(format_error)
    }

    /// Whether any regulation has `name` as its target.
    fn has_regulators(&self, name: &str) -> Result<bool> {
        let name = variable_name(name)?;
        Ok(self.inner.has_regulators(&name))
    }

    /// Whether `name` is an input: no regulations and no update function.
    fn is_input(&self, name: &str) -> Result<bool> {
        let name = variable_name(name)?;
        Ok(self.inner.is_input(&name))
    }

    /// Whether `name` has regulations but no update function.
    fn is_partially_specified(&self, name: &str) -> Result<bool> {
        let name = variable_name(name)?;
        Ok(self.inner.is_partially_specified(&name))
    }

    /// Sets the update function of `name`. Fails when the variable does not exist.
    fn set_update_function(&mut self, name: &str, function: &PyUpdateFunction) -> Result<()> {
        let name = variable_name(name)?;
        self.inner
            .set_update_function(&name, function.inner.clone())
            .map_err(format_error)
    }

    /// Turns every input into a variable whose update function is its identity.
    fn turn_inputs_into_identities(&mut self) {
        self.inner.turn_inputs_into_identities();
    }

    /// Turns every identity update function that nothing but the variable itself references
    /// back into an input.
    fn turn_identities_into_inputs(&mut self) {
        self.inner.turn_identities_into_inputs();
    }

    /// The Boolean encoding of the model: every multi-valued variable `x` with maximum `m`
    /// becomes the Boolean variables `x_b1` to `x_bm`, and the value of a state is its highest
    /// active bit. Boolean models are unchanged.
    fn boolean_encoding(&self) -> PyLogicalModel {
        PyLogicalModel {
            inner: self.inner.boolean_encoding(),
        }
    }

    /// The model with every update function made disjoint: each condition conjoined with the
    /// negation of the earlier ones.
    fn disjoint_update_functions(&self) -> PyLogicalModel {
        PyLogicalModel {
            inner: self.inner.disjoint_update_functions(),
        }
    }

    /// The validation of the model with the default options.
    fn validate(&self) -> PyValidationReport {
        PyValidationReport {
            inner: self.inner.validate(),
        }
    }

    /// The validation of the model with `options`.
    fn validate_with_options(&self, options: &PyAnalysisOptions) -> PyValidationReport {
        PyValidationReport {
            inner: self.inner.validate_with_options(&options.inner),
        }
    }

    /// Rewrites the names for which `is_valid(name)` is false, proposing `propose(name)` as the
    /// replacement, injectively and deterministically. Both arguments are callables taking the
    /// name as a `str`.
    ///
    /// Fails when no injective rewriting exists within the proposal.
    fn rename_invalid_names(
        &self,
        py: Python<'_>,
        is_valid: &Bound<'_, PyAny>,
        propose: &Bound<'_, PyAny>,
    ) -> Result<PyNameRewriting> {
        let is_valid_impl = |name: &str| -> bool {
            is_valid
                .call1((name,))
                .and_then(|value| value.extract::<bool>())
                .unwrap_or(false)
        };
        let propose_impl = |name: &str| -> String {
            propose
                .call1((name,))
                .and_then(|value| value.extract::<String>())
                .unwrap_or_else(|_| name.to_owned())
        };
        match self.inner.rename_invalid_names(is_valid_impl, propose_impl) {
            Ok(rewriting) => {
                let model: Py<PyAny> = PyLogicalModel::from_inner(rewriting.model().clone())
                    .into_pyobject(py)
                    .expect("a model converts to an object")
                    .into_any()
                    .into();
                Ok(PyNameRewriting::new(
                    model,
                    rewriting.mapping(),
                    rewriting.report(),
                ))
            }
            Err(error) => Err(format_error(error)),
        }
    }
}

/// One variable of the common model.
///
/// The mirror of `biodivine_lib_io_logical::Variable`. The setters that can break an invariant
/// (a level above the maximum, an initial level above it) fail with
/// [`FormatError`](crate::PyFormatError).
#[pyclass(module = "biodivine_sys.io_logical", from_py_object, name = "Variable")]
#[derive(Debug, Clone)]
pub struct PyVariable {
    inner: Variable,
}

#[pymethods]
impl PyVariable {
    /// A variable with the identifier `identifier` and nothing else.
    #[new]
    fn new(identifier: &str) -> Result<Self> {
        Ok(PyVariable {
            inner: Variable::new(variable_name(identifier)?),
        })
    }

    /// The identifier of the variable.
    #[getter]
    fn identifier(&self) -> &str {
        self.inner.identifier().as_str()
    }

    /// The display name, or `None`.
    #[getter]
    fn display_name(&self) -> Option<&str> {
        self.inner.display_name()
    }

    /// Sets the display name.
    fn set_display_name(&mut self, display_name: &str) {
        self.inner.set_display_name(display_name);
    }

    /// The highest level the variable takes.
    #[getter]
    fn max_level(&self) -> u32 {
        self.inner.max_level().value()
    }

    /// Sets the highest level. Fails when the initial level exceeds it.
    fn set_max_level(&mut self, max_level: u32) -> Result<()> {
        self.inner
            .set_max_level(Level::new(max_level))
            .map_err(format_error)
    }

    /// The initial level, or `None`.
    #[getter]
    fn initial_level(&self) -> Option<u32> {
        self.inner.initial_level().map(Level::value)
    }

    /// Sets the initial level. Fails when it exceeds the maximum level.
    fn set_initial_level(&mut self, initial_level: u32) -> Result<()> {
        self.inner
            .set_initial_level(Level::new(initial_level))
            .map_err(format_error)
    }

    /// The position of the variable in its source's order, or `None`.
    #[getter]
    fn position(&self) -> Option<u32> {
        self.inner.position().map(Position::value)
    }

    /// Sets the position.
    fn set_position(&mut self, position: u32) {
        self.inner.set_position(Position::new(position));
    }

    /// The annotations of the variable.
    #[getter]
    fn annotations(&self) -> PyAnnotations {
        PyAnnotations {
            inner: self.inner.annotations().clone(),
        }
    }

    /// Sets the annotations of the variable.
    fn set_annotations(&mut self, annotations: &PyAnnotations) {
        self.inner.set_annotations(annotations.inner.clone());
    }

    /// The update function of the variable.
    #[getter]
    fn update_function(&self) -> PyUpdateFunction {
        PyUpdateFunction {
            inner: self.inner.update_function().clone(),
        }
    }

    /// Sets the update function of the variable.
    fn set_update_function(&mut self, function: &PyUpdateFunction) -> Result<()> {
        self.inner
            .set_update_function(function.inner.clone())
            .map_err(format_error)
    }
}

/// One regulation: `source` regulates `target`.
///
/// The mirror of `biodivine_lib_io_logical::Regulation`. The `with_*` methods return the new
/// regulation, as in Rust.
#[pyclass(
    module = "biodivine_sys.io_logical",
    from_py_object,
    name = "Regulation"
)]
#[derive(Debug, Clone)]
pub struct PyRegulation {
    inner: Regulation,
}

impl PyRegulation {
    /// Wraps a Rust regulation.
    pub(crate) fn from_inner(inner: Regulation) -> Self {
        PyRegulation { inner }
    }
}

#[pymethods]
impl PyRegulation {
    /// The regulation `source` → `target`, with an unknown sign and essentiality and no
    /// threshold.
    #[new]
    fn new(source: &str, target: &str) -> Result<Self> {
        Ok(PyRegulation {
            inner: Regulation::new(variable_name(source)?, variable_name(target)?),
        })
    }

    /// The variable the regulation starts at.
    #[getter]
    fn source(&self) -> &str {
        self.inner.source().as_str()
    }

    /// The variable the regulation ends at.
    #[getter]
    fn target(&self) -> &str {
        self.inner.target().as_str()
    }

    /// The threshold level, or `None`.
    #[getter]
    fn threshold(&self) -> Option<u32> {
        self.inner.threshold().map(Level::value)
    }

    /// The sign of the regulation.
    #[getter]
    fn sign(&self) -> PySign {
        PySign::from(self.inner.sign())
    }

    /// The essentiality of the regulation.
    #[getter]
    fn essentiality(&self) -> PyEssentiality {
        PyEssentiality::from(self.inner.essentiality())
    }

    /// The regulation with the threshold set.
    fn with_threshold(&self, threshold: u32) -> Self {
        PyRegulation {
            inner: self.inner.clone().with_threshold(Level::new(threshold)),
        }
    }

    /// The regulation with the sign set.
    fn with_sign(&self, sign: PySign) -> Self {
        PyRegulation {
            inner: self.inner.clone().with_sign(sign.into()),
        }
    }

    /// The regulation with the essentiality set.
    fn with_essentiality(&self, essentiality: PyEssentiality) -> Self {
        PyRegulation {
            inner: self.inner.clone().with_essentiality(essentiality.into()),
        }
    }
}

/// The sign of a regulation.
///
/// The mirror of `biodivine_lib_io_logical::Sign`.
#[pyclass(
    module = "biodivine_sys.io_logical",
    eq,
    eq_int,
    frozen,
    from_py_object,
    name = "Sign"
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PySign {
    /// The source increases the target's level.
    Positive,
    /// The source decreases the target's level.
    Negative,
    /// The source both increases and decreases the target's level.
    Dual,
    /// The sign is not known from the source.
    #[default]
    Unknown,
}

impl From<Sign> for PySign {
    fn from(value: Sign) -> Self {
        match value {
            Sign::Positive => PySign::Positive,
            Sign::Negative => PySign::Negative,
            Sign::Dual => PySign::Dual,
            Sign::Unknown => PySign::Unknown,
        }
    }
}

impl From<PySign> for Sign {
    fn from(value: PySign) -> Self {
        match value {
            PySign::Positive => Sign::Positive,
            PySign::Negative => Sign::Negative,
            PySign::Dual => Sign::Dual,
            PySign::Unknown => Sign::Unknown,
        }
    }
}

/// The essentiality of a regulation.
///
/// The mirror of `biodivine_lib_io_logical::Essentiality`.
#[pyclass(
    module = "biodivine_sys.io_logical",
    eq,
    eq_int,
    frozen,
    from_py_object,
    name = "Essentiality"
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PyEssentiality {
    /// The regulation is essential.
    Yes,
    /// The regulation is not essential.
    No,
    /// Whether the regulation is essential is not known from the source.
    #[default]
    Unknown,
}

impl From<Essentiality> for PyEssentiality {
    fn from(value: Essentiality) -> Self {
        match value {
            Essentiality::Yes => PyEssentiality::Yes,
            Essentiality::No => PyEssentiality::No,
            Essentiality::Unknown => PyEssentiality::Unknown,
        }
    }
}

impl From<PyEssentiality> for Essentiality {
    fn from(value: PyEssentiality) -> Self {
        match value {
            PyEssentiality::Yes => Essentiality::Yes,
            PyEssentiality::No => Essentiality::No,
            PyEssentiality::Unknown => Essentiality::Unknown,
        }
    }
}

/// The update function of a variable: unknown, or an ordered list of terms and a default level.
///
/// The mirror of `biodivine_lib_io_logical::UpdateFunction`. Build one with `unknown()` or
/// `specified(terms, default_level)`.
#[pyclass(
    module = "biodivine_sys.io_logical",
    frozen,
    from_py_object,
    name = "UpdateFunction"
)]
#[derive(Debug, Clone)]
pub struct PyUpdateFunction {
    inner: UpdateFunction,
}

impl From<&UpdateFunction> for PyUpdateFunction {
    fn from(value: &UpdateFunction) -> Self {
        PyUpdateFunction {
            inner: value.clone(),
        }
    }
}

#[pymethods]
impl PyUpdateFunction {
    /// The update function the source does not give.
    #[staticmethod]
    fn unknown() -> Self {
        PyUpdateFunction {
            inner: UpdateFunction::Unknown,
        }
    }

    /// The update function `terms` followed by `default_level`: the first term whose condition
    /// holds selects its level.
    #[staticmethod]
    fn specified(terms: Vec<PyTerm>, default_level: u32) -> Self {
        PyUpdateFunction {
            inner: UpdateFunction::Specified {
                terms: terms.into_iter().map(PyTerm::into_inner).collect(),
                default_level: Level::new(default_level),
            },
        }
    }

    /// Whether the source gives no update function.
    #[getter]
    fn is_unknown(&self) -> bool {
        self.inner.is_unknown()
    }

    /// The terms in source order, or `None` when the update function is unknown.
    #[getter]
    fn terms(&self) -> Option<Vec<PyTerm>> {
        self.inner.terms().map(|terms| {
            terms
                .iter()
                .map(|term| PyTerm {
                    inner: term.clone(),
                })
                .collect()
        })
    }

    /// The default level, or `None` when the update function is unknown.
    #[getter]
    fn default_level(&self) -> Option<u32> {
        self.inner.default_level().map(Level::value)
    }
}

/// One term of an update function: a level and the condition that selects it.
///
/// The mirror of `biodivine_lib_io_logical::Term`.
#[pyclass(
    module = "biodivine_sys.io_logical",
    frozen,
    from_py_object,
    name = "Term"
)]
#[derive(Debug, Clone)]
pub struct PyTerm {
    inner: Term,
}

impl PyTerm {
    /// The Rust term behind the wrapper.
    pub(crate) fn into_inner(self) -> Term {
        self.inner
    }
}

#[pymethods]
impl PyTerm {
    /// The term with the level `level` under the condition `condition`.
    #[new]
    fn new(level: u32, condition: &PyCondition) -> Self {
        PyTerm {
            inner: Term::new(Level::new(level), condition.inner.clone()),
        }
    }

    /// The level the term selects.
    #[getter]
    fn level(&self) -> u32 {
        self.inner.level().value()
    }

    /// The condition under which the term holds.
    #[getter]
    fn condition(&self) -> PyCondition {
        PyCondition {
            inner: self.inner.condition().clone(),
        }
    }
}

/// The comparison operators of conditions.
///
/// The mirror of `biodivine_lib_io_logical::ComparisonOperator`.
#[pyclass(
    module = "biodivine_sys.io_logical",
    eq,
    eq_int,
    frozen,
    from_py_object,
    name = "ComparisonOperator"
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PyComparisonOperator {
    /// `<`
    Less,
    /// `<=`
    LessOrEqual,
    /// `==`
    Equal,
    /// `>=`
    GreaterOrEqual,
    /// `>`
    Greater,
}

impl From<ComparisonOperator> for PyComparisonOperator {
    fn from(value: ComparisonOperator) -> Self {
        match value {
            ComparisonOperator::Less => PyComparisonOperator::Less,
            ComparisonOperator::LessOrEqual => PyComparisonOperator::LessOrEqual,
            ComparisonOperator::Equal => PyComparisonOperator::Equal,
            ComparisonOperator::GreaterOrEqual => PyComparisonOperator::GreaterOrEqual,
            ComparisonOperator::Greater => PyComparisonOperator::Greater,
        }
    }
}

impl From<PyComparisonOperator> for ComparisonOperator {
    fn from(value: PyComparisonOperator) -> Self {
        match value {
            PyComparisonOperator::Less => ComparisonOperator::Less,
            PyComparisonOperator::LessOrEqual => ComparisonOperator::LessOrEqual,
            PyComparisonOperator::Equal => ComparisonOperator::Equal,
            PyComparisonOperator::GreaterOrEqual => ComparisonOperator::GreaterOrEqual,
            PyComparisonOperator::Greater => ComparisonOperator::Greater,
        }
    }
}

/// A Boolean condition over variable levels: the two constants, a comparison, a Boolean
/// combination of conditions, or a call of an uninterpreted function.
///
/// The mirror of `biodivine_lib_io_logical::Condition`. Build one with the static constructors
/// (`true_condition`, `false_condition`, `comparison`, `and_condition`, `or_condition`,
/// `not_condition`, `call` — the names avoid the Python keywords); `kind` says which one it is,
/// and the payload getters return `None` for the kinds they do not belong to.
#[pyclass(
    module = "biodivine_sys.io_logical",
    frozen,
    from_py_object,
    name = "Condition"
)]
#[derive(Debug, Clone)]
pub struct PyCondition {
    inner: Condition,
}

impl PyCondition {
    /// Wraps a Rust condition.
    pub(crate) fn from_inner(inner: Condition) -> Self {
        PyCondition { inner }
    }
}

#[pymethods]
impl PyCondition {
    /// The condition that is always true.
    #[staticmethod]
    fn true_condition() -> Self {
        PyCondition {
            inner: Condition::True,
        }
    }

    /// The condition that is always false.
    #[staticmethod]
    fn false_condition() -> Self {
        PyCondition {
            inner: Condition::False,
        }
    }

    /// The comparison `variable operator level`.
    #[staticmethod]
    fn comparison(variable: &str, operator: PyComparisonOperator, level: u32) -> Result<Self> {
        Ok(PyCondition {
            inner: Condition::comparison(
                variable_name(variable)?,
                operator.into(),
                Level::new(level),
            ),
        })
    }

    /// The condition that is true when every condition of the list is true.
    #[staticmethod]
    fn and_condition(conditions: Vec<PyCondition>) -> Self {
        PyCondition {
            inner: Condition::and(
                conditions
                    .into_iter()
                    .map(|condition| condition.inner)
                    .collect(),
            ),
        }
    }

    /// The condition that is true when at least one condition of the list is true.
    #[staticmethod]
    fn or_condition(conditions: Vec<PyCondition>) -> Self {
        PyCondition {
            inner: Condition::or(
                conditions
                    .into_iter()
                    .map(|condition| condition.inner)
                    .collect(),
            ),
        }
    }

    /// The condition that is true when the condition is false.
    #[staticmethod]
    fn not_condition(condition: &PyCondition) -> Self {
        PyCondition {
            inner: Condition::Not(Box::new(condition.inner.clone())),
        }
    }

    /// The result of calling the uninterpreted function `function` with the arguments.
    #[staticmethod]
    fn call(function: &str, arguments: Vec<PyCondition>) -> Self {
        PyCondition {
            inner: Condition::call(
                function,
                arguments
                    .into_iter()
                    .map(|condition| condition.inner)
                    .collect(),
            ),
        }
    }

    /// Which kind of condition this is: `"true"`, `"false"`, `"comparison"`, `"and"`, `"or"`,
    /// `"not"` or `"call"`.
    #[getter]
    fn kind(&self) -> &'static str {
        match &self.inner {
            Condition::True => "true",
            Condition::False => "false",
            Condition::Comparison { .. } => "comparison",
            Condition::And(_) => "and",
            Condition::Or(_) => "or",
            Condition::Not(_) => "not",
            Condition::Call { .. } => "call",
        }
    }

    /// The compared variable, for a comparison.
    #[getter]
    fn variable(&self) -> Option<String> {
        match &self.inner {
            Condition::Comparison { variable, .. } => Some(variable.as_str().to_owned()),
            _ => None,
        }
    }

    /// The comparison operator, for a comparison.
    #[getter]
    fn operator(&self) -> Option<PyComparisonOperator> {
        match &self.inner {
            Condition::Comparison { operator, .. } => Some((*operator).into()),
            _ => None,
        }
    }

    /// The compared level, for a comparison.
    #[getter]
    fn level(&self) -> Option<u32> {
        match &self.inner {
            Condition::Comparison { level, .. } => Some(level.value()),
            _ => None,
        }
    }

    /// The conditions of a conjunction, disjunction or call, or the condition of a negation.
    #[getter]
    fn operands(&self) -> Option<Vec<PyCondition>> {
        match &self.inner {
            Condition::And(conditions) | Condition::Or(conditions) => Some(
                conditions
                    .iter()
                    .map(|condition| PyCondition::from_inner(condition.clone()))
                    .collect(),
            ),
            Condition::Call { arguments, .. } => Some(
                arguments
                    .iter()
                    .map(|condition| PyCondition::from_inner(condition.clone()))
                    .collect(),
            ),
            Condition::Not(condition) => Some(vec![PyCondition::from_inner((**condition).clone())]),
            Condition::True | Condition::False | Condition::Comparison { .. } => None,
        }
    }

    /// The function name, for a call.
    #[getter]
    fn function(&self) -> Option<String> {
        match &self.inner {
            Condition::Call { function, .. } => Some(function.clone()),
            _ => None,
        }
    }
}

/// One qualifier–resource pair of an annotation.
///
/// The mirror of `biodivine_lib_io_logical::Annotation`.
#[pyclass(
    module = "biodivine_sys.io_logical",
    frozen,
    from_py_object,
    name = "Annotation"
)]
#[derive(Debug, Clone)]
pub struct PyAnnotation {
    inner: Annotation,
}

#[pymethods]
impl PyAnnotation {
    /// The qualifier–resource pair.
    #[new]
    fn new(qualifier: &str, resource: &str) -> Self {
        PyAnnotation {
            inner: Annotation::new(qualifier, resource),
        }
    }

    /// The qualifier.
    #[getter]
    fn qualifier(&self) -> &str {
        self.inner.qualifier()
    }

    /// The resource.
    #[getter]
    fn resource(&self) -> &str {
        self.inner.resource()
    }
}

/// The annotations of a model or a variable: qualifier–resource pairs, notes, creators,
/// contributors and dates.
///
/// The mirror of `biodivine_lib_io_logical::Annotations`.
#[pyclass(
    module = "biodivine_sys.io_logical",
    from_py_object,
    name = "Annotations"
)]
#[derive(Debug, Clone, Default)]
pub struct PyAnnotations {
    inner: Annotations,
}

#[pymethods]
impl PyAnnotations {
    /// Empty annotations.
    #[new]
    fn new() -> Self {
        Self::default()
    }

    /// The qualifier–resource pairs, in order.
    #[getter]
    fn qualifiers(&self) -> Vec<PyAnnotation> {
        self.inner
            .qualifiers()
            .iter()
            .map(|annotation| PyAnnotation {
                inner: annotation.clone(),
            })
            .collect()
    }

    /// Appends a qualifier–resource pair.
    fn add_qualifier(&mut self, annotation: &PyAnnotation) {
        self.inner.add_qualifier(annotation.inner.clone());
    }

    /// The notes, in order.
    #[getter]
    fn notes(&self) -> Vec<String> {
        self.inner.notes().to_vec()
    }

    /// Appends a note.
    fn add_note(&mut self, note: &str) {
        self.inner.add_note(note);
    }

    /// The creators, in order.
    #[getter]
    fn creators(&self) -> Vec<PyPerson> {
        self.inner
            .creators()
            .iter()
            .map(|person| PyPerson {
                inner: person.clone(),
            })
            .collect()
    }

    /// The contributors, in order.
    #[getter]
    fn contributors(&self) -> Vec<PyPerson> {
        self.inner
            .contributors()
            .iter()
            .map(|person| PyPerson {
                inner: person.clone(),
            })
            .collect()
    }

    /// Appends a creator.
    fn add_creator(&mut self, person: &PyPerson) {
        self.inner.add_creator(person.inner.clone());
    }

    /// Appends a contributor.
    fn add_contributor(&mut self, person: &PyPerson) {
        self.inner.add_contributor(person.inner.clone());
    }

    /// The creation date, or `None`.
    #[getter]
    fn created(&self) -> Option<&str> {
        self.inner.created()
    }

    /// Sets the creation date.
    fn set_created(&mut self, created: Option<&str>) {
        self.inner.set_created(created);
    }

    /// The modification date, or `None`.
    #[getter]
    fn modified(&self) -> Option<&str> {
        self.inner.modified()
    }

    /// Sets the modification date.
    fn set_modified(&mut self, modified: Option<&str>) {
        self.inner.set_modified(modified);
    }

    /// Whether nothing is annotated.
    #[getter]
    fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }
}

/// One person of the annotations.
///
/// The mirror of `biodivine_lib_io_logical::Person`. The `with_*` methods return the new person,
/// as in Rust.
#[pyclass(
    module = "biodivine_sys.io_logical",
    frozen,
    from_py_object,
    name = "Person"
)]
#[derive(Debug, Clone, Default)]
pub struct PyPerson {
    inner: Person,
}

#[pymethods]
impl PyPerson {
    /// An empty person.
    #[new]
    fn new() -> Self {
        Self::default()
    }

    /// The family name, or `None`.
    #[getter]
    fn family(&self) -> Option<&str> {
        self.inner.family()
    }

    /// The given name, or `None`.
    #[getter]
    fn given(&self) -> Option<&str> {
        self.inner.given()
    }

    /// The organization, or `None`.
    #[getter]
    fn organization(&self) -> Option<&str> {
        self.inner.organization()
    }

    /// The email address, or `None`.
    #[getter]
    fn email(&self) -> Option<&str> {
        self.inner.email()
    }

    /// The person with the family name set.
    fn with_family(&self, family: &str) -> Self {
        PyPerson {
            inner: self.inner.clone().with_family(family),
        }
    }

    /// The person with the given name set.
    fn with_given(&self, given: &str) -> Self {
        PyPerson {
            inner: self.inner.clone().with_given(given),
        }
    }

    /// The person with the organization set.
    fn with_organization(&self, organization: &str) -> Self {
        PyPerson {
            inner: self.inner.clone().with_organization(organization),
        }
    }

    /// The person with the email address set.
    fn with_email(&self, email: &str) -> Self {
        PyPerson {
            inner: self.inner.clone().with_email(email),
        }
    }
}

/// The options of a validation.
///
/// The mirror of `biodivine_lib_io_logical::AnalysisOptions`.
#[pyclass(
    module = "biodivine_sys.io_logical",
    from_py_object,
    name = "AnalysisOptions"
)]
#[derive(Debug, Clone, Default)]
pub struct PyAnalysisOptions {
    inner: AnalysisOptions,
}

#[pymethods]
impl PyAnalysisOptions {
    /// The default options.
    #[new]
    fn new() -> Self {
        Self::default()
    }

    /// How many states one satisfiability query may enumerate.
    #[getter]
    fn state_space_limit(&self) -> u64 {
        self.inner.state_space_limit()
    }

    /// The options with the state space limit set.
    fn with_state_space_limit(&self, state_space_limit: u64) -> Self {
        PyAnalysisOptions {
            inner: self.inner.clone().with_state_space_limit(state_space_limit),
        }
    }
}

/// One problem a validation found.
///
/// The mirror of `biodivine_lib_io_logical::ValidationIssue`.
#[pyclass(
    module = "biodivine_sys.io_logical",
    frozen,
    from_py_object,
    name = "ValidationIssue"
)]
#[derive(Debug, Clone)]
pub struct PyValidationIssue {
    code: String,
    variable: Option<String>,
    message: String,
}

#[pymethods]
impl PyValidationIssue {
    /// The stable kebab-case code of the issue.
    #[getter]
    fn code(&self) -> &str {
        &self.code
    }

    /// The variable the issue is about, or `None`.
    #[getter]
    fn variable(&self) -> Option<&str> {
        self.variable.as_deref()
    }

    /// What is wrong, in one sentence.
    #[getter]
    fn message(&self) -> &str {
        &self.message
    }
}

impl From<&biodivine_lib_io_logical::ValidationIssue> for PyValidationIssue {
    fn from(value: &biodivine_lib_io_logical::ValidationIssue) -> Self {
        PyValidationIssue {
            code: value.code().to_owned(),
            variable: value.variable().map(|name| name.as_str().to_owned()),
            message: value.message().to_owned(),
        }
    }
}

/// Everything a validation found.
///
/// The mirror of `biodivine_lib_io_logical::ValidationReport`.
#[pyclass(
    module = "biodivine_sys.io_logical",
    frozen,
    from_py_object,
    name = "ValidationReport"
)]
#[derive(Debug, Clone)]
pub struct PyValidationReport {
    inner: biodivine_lib_io_logical::ValidationReport,
}

#[pymethods]
impl PyValidationReport {
    /// The issues, in the order they were found.
    #[getter]
    fn issues(&self) -> Vec<PyValidationIssue> {
        self.inner
            .issues()
            .iter()
            .map(PyValidationIssue::from)
            .collect()
    }

    /// Whether nothing was found.
    #[getter]
    fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }
}
