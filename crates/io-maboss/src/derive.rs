use crate::config::RunConfigModel;
use crate::evaluate::{EvaluationError, Program, evaluate};
use crate::network::{BndModel, NodeDecl};
use biodivine_lib_io_core::{Expression, Span};
use std::collections::{BTreeMap, BTreeSet};

/// The number of values that are computed at most to compare the rates of a network with the
/// attributes `logic`. This takes less than a second.
const EVALUATION_LIMIT: u64 = 1 << 26;

/// The number of parts of expressions that references (`@name`) can add to the functions of a
/// network. It stops networks where the references grow exponentially.
const REFERENCE_LIMIT: usize = 4_000_000;

/// The Boolean function of a node, as the result of [`BndModel::derive_functions`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DerivedNode {
    name: String,
    source: DynamicsSource,
    rates: Option<[Expression; 2]>,
    function: Expression,
    logic_comparison: LogicComparison,
}

impl DerivedNode {
    /// The name of the node.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The attributes that define the function.
    pub fn source(&self) -> DynamicsSource {
        self.source
    }

    /// The rates of the changes to 1 and to 0, with the values of the parameters. A missing rate has
    /// its default value. The result is `None` when the node has none of them.
    pub fn rates(&self) -> Option<[&Expression; 2]> {
        self.rates.as_ref().map(<[Expression; 2]>::each_ref)
    }

    /// The function: whether the node can be 1 after its next change. It holds when the value is
    /// not 0.
    ///
    /// For a node `x` with rates, it is always `!x & up > 0 | x & !(down > 0)`, where `up` and
    /// `down` are the [`DerivedNode::rates`]. For a node that only has `logic`, it is this
    /// attribute, and for a node without all three, it is `x`.
    pub fn function(&self) -> &Expression {
        &self.function
    }

    /// Whether the attribute `logic` is the same function.
    pub fn logic_comparison(&self) -> LogicComparison {
        self.logic_comparison
    }
}

/// The attributes that define the function of a [`DerivedNode`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum DynamicsSource {
    /// The node has at least one of the attributes `rate_up` and `rate_down`. A missing one has a
    /// default value that depends on `logic`.
    Rates,
    /// The node only has the attribute `logic`.
    Logic,
    /// The node has none of the attributes, so it never changes.
    Neither,
}

/// The result of comparing the attribute `logic` with the function of a [`DerivedNode`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum LogicComparison {
    /// The node has no attribute `logic`.
    Absent,
    /// Both functions are equal.
    Agrees,
    /// The functions are different. MaBoSS only uses the rates.
    Disagrees,
    /// The functions were not compared, because there are too many states, or because `logic`
    /// has an unknown name or function.
    NotDecided,
}

/// Why [`BndModel::derive_functions`] or [`RunConfigModel::parameter_values`] failed.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum DerivationError {
    /// The value of a parameter cannot be computed, or it is not a finite number.
    #[error("the value of the parameter `${parameter}` is not valid: {reason}")]
    InvalidParameter {
        /// The name of the parameter, without the `$`.
        parameter: String,
        /// What is wrong.
        reason: String,
    },
    /// The network has several nodes with the same name.
    #[error("there are several nodes with the name `{name}`")]
    DuplicateNode {
        /// The name.
        name: String,
    },
    /// An attribute that the function of a node depends on has no defined value.
    #[error("the attribute `{attribute}` of `{node}` {problem}")]
    InvalidAttribute {
        /// The node.
        node: String,
        /// The attribute of the node: `rate_up`, `rate_down` or `logic`. The problem can also be
        /// in another attribute that this one refers to.
        attribute: String,
        /// What is wrong.
        problem: AttributeProblem,
    },
    /// The function of a node is too large or too deep, because the attributes of the node refer to
    /// each other many times.
    #[error("the function of `{node}` is too large")]
    FunctionTooLarge {
        /// The node.
        node: String,
    },
}

/// What is wrong with an attribute, see [`DerivationError::InvalidAttribute`].
///
/// The text continues a sentence that starts with the name of the attribute.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum AttributeProblem {
    /// A parameter has no value.
    #[error("uses `${parameter}`, which has no value")]
    MissingParameter {
        /// The name of the parameter, without the `$`.
        parameter: String,
    },
    /// There is a reference `@name`, but the node has no expression with this name.
    #[error("uses `@{reference}`, which does not exist")]
    UnknownReference {
        /// The name of the reference, without the `@`.
        reference: String,
    },
    /// The attributes of the node refer to each other in a cycle.
    #[error("has a cycle: {}", cycle.join(" -> "))]
    ReferenceCycle {
        /// The names in the cycle. The first and the last one are the same.
        cycle: Vec<String>,
    },
    /// An expression uses a name that is not a node of the network.
    #[error("uses `{name}`, which is not a node")]
    UnknownNode {
        /// The unknown name.
        name: String,
    },
    /// An expression uses a function or a symbol that has no known meaning.
    #[error("cannot be evaluated: {0}")]
    Evaluation(#[from] EvaluationError),
    /// A rate is infinite or not a number in some state, for example after a division by zero.
    #[error("has the value {value} when {}", print_state(state))]
    InvalidRate {
        /// The nodes that the function depends on, with their values.
        state: BTreeMap<String, bool>,
        /// The value of the rate.
        value: f64,
    },
}

fn print_state(state: &BTreeMap<String, bool>) -> String {
    let values = state.iter();
    let values = values.map(|(name, value)| format!("{name} = {}", u8::from(*value)));
    values.collect::<Vec<_>>().join(", ")
}

impl RunConfigModel {
    /// Computes the values of all parameters.
    ///
    /// The parameters are evaluated in the order of the file. Each value can use the parameters
    /// before it, and the last value of a parameter is valid.
    ///
    /// ```
    /// use biodivine_lib_io_maboss::RunConfigModel;
    ///
    /// let config: RunConfigModel = "$a = 2; $b = $a / 4; $a = 3;".parse().expect("valid");
    /// let values = config.parameter_values().expect("all values are known");
    /// assert_eq!((values["a"], values["b"]), (3.0, 0.5));
    /// ```
    ///
    /// # Errors
    ///
    /// Returns [`DerivationError::InvalidParameter`] when a value uses an unknown parameter or
    /// function.
    pub fn parameter_values(&self) -> Result<BTreeMap<String, f64>, DerivationError> {
        let mut values: BTreeMap<String, f64> = BTreeMap::new();
        for parameter in self.parameters() {
            let resolve = |name: &str| values.get(name.strip_prefix('$')?).copied();
            let value = evaluate(parameter.value(), resolve).map_err(|error| {
                DerivationError::InvalidParameter {
                    parameter: parameter.name().to_owned(),
                    reason: error.to_string(),
                }
            })?;
            values.insert(parameter.name().to_owned(), value);
        }
        Ok(values)
    }
}

impl BndModel {
    /// Computes the Boolean function of each node, in the order of the file.
    ///
    /// In MaBoSS, a node that is 0 changes to 1 with the rate `rate_up`, and a node that is 1
    /// changes to 0 with the rate `rate_down`. The function of a node `x` is therefore
    ///
    /// ```text
    /// (!x & rate_up > 0) | (x & !(rate_down > 0))
    /// ```
    ///
    /// The attribute `logic` has no effect, unless a rate uses it as `@logic` or a rate is missing.
    /// Without `rate_up`, the rate is 1 when `logic` holds and 0 otherwise. Without `rate_down`, it
    /// is the opposite. When a node with only one of the rates has no `logic`, the other rate is 0.
    /// The function of a node without both rates is therefore the same as `logic`.
    ///
    /// The argument contains the values of the parameters without the `$`, for example from
    /// [`RunConfigModel::parameter_values`]. In the functions, all parameters and references are
    /// replaced by their values.
    ///
    /// The method also compares each function with `logic`, and checks that the rates are finite, by
    /// computing them in all states of the nodes that they use. When this would take too long, it
    /// is not done, and the result is [`LogicComparison::NotDecided`].
    ///
    /// # Example
    ///
    /// The node `A` stays active after its input `B` disappears, although its `logic` says something
    /// else.
    ///
    /// ```
    /// use biodivine_lib_io_maboss::{BndModel, LogicComparison, dialect};
    /// use std::collections::BTreeMap;
    ///
    /// let file = "node A { logic = B; rate_up = @logic ? $up : 0; rate_down = 0; }\nnode B {}";
    /// let network: BndModel = file.parse().expect("valid");
    /// let parameters = BTreeMap::from([("up".to_owned(), 0.5)]);
    ///
    /// let functions = network.derive_functions(&parameters).expect("all names are known");
    /// assert_eq!(
    ///     dialect().print_expression(functions[0].function()),
    ///     "!A & (B ? 0.5 : 0) > 0 | A & !(0 > 0)"
    /// );
    /// assert_eq!(functions[0].logic_comparison(), LogicComparison::Disagrees);
    /// ```
    ///
    /// # Errors
    ///
    /// Returns a [`DerivationError`] for the first node whose function is not defined.
    pub fn derive_functions(
        &self,
        parameters: &BTreeMap<String, f64>,
    ) -> Result<Vec<DerivedNode>, DerivationError> {
        let mut names = BTreeSet::new();
        for node in self.nodes() {
            if !names.insert(node.name()) {
                let name = node.name().to_owned();
                return Err(DerivationError::DuplicateNode { name });
            }
        }
        let mut derivation = Derivation {
            names,
            parameters,
            references_left: REFERENCE_LIMIT,
            evaluations_left: EVALUATION_LIMIT,
        };
        self.nodes().map(|node| derivation.derive(node)).collect()
    }
}

/// The data for the functions of one network.
struct Derivation<'a> {
    names: BTreeSet<&'a str>,
    parameters: &'a BTreeMap<String, f64>,
    /// See [`REFERENCE_LIMIT`].
    references_left: usize,
    /// See [`EVALUATION_LIMIT`].
    evaluations_left: u64,
}

impl Derivation<'_> {
    fn derive(&mut self, node: &NodeDecl) -> Result<DerivedNode, DerivationError> {
        let name = node.name();
        let expressions = node.attributes().filter_map(|attribute| {
            let expression = attribute.value().as_expression()?;
            Some((attribute.name(), expression))
        });
        // The last expression of an attribute is the valid one.
        let expressions: BTreeMap<&str, &Expression> = expressions.collect();
        let mut resolve = |attribute: &'static str| {
            let expression = expressions.get(attribute)?;
            let mut resolver = Resolver {
                derivation: self,
                expressions: &expressions,
                node: name,
                attribute,
                open_references: Vec::new(),
            };
            Some(resolver.resolve(expression, 0))
        };
        let up = resolve("rate_up").transpose()?;
        let down = resolve("rate_down").transpose()?;
        // When both rates are present and do not use `logic`, a problem in it has no effect.
        let logic = resolve("logic");

        if up.is_none() && down.is_none() {
            let Some(logic) = logic else {
                return Ok(DerivedNode {
                    name: name.to_owned(),
                    source: DynamicsSource::Neither,
                    rates: None,
                    function: identifier(name),
                    logic_comparison: LogicComparison::Absent,
                });
            };
            let logic = logic?;
            // All names are known, so this only finds other problems.
            evaluate(&logic, |_| Some(0.0))
                .map_err(|error| invalid_attribute(name, "logic", error.into()))?;
            return Ok(DerivedNode {
                name: name.to_owned(),
                source: DynamicsSource::Logic,
                rates: None,
                function: logic,
                logic_comparison: LogicComparison::Agrees,
            });
        }
        let default_rate = |when_true: &str, when_false: &str| match &logic {
            Some(Ok(logic)) => Ok(Expression::conditional(
                logic.clone(),
                literal(when_true),
                literal(when_false),
            )),
            Some(Err(error)) => Err(error.clone()),
            None => Ok(literal("0")),
        };
        let up = up.map_or_else(|| default_rate("1", "0"), Ok)?;
        let down = down.map_or_else(|| default_rate("0", "1"), Ok)?;

        let logic_comparison = self.compare(name, &up, &down, logic.as_ref())?;
        let is_positive = |rate| Expression::infix(rate, ">", literal("0"));
        let is_inactive = Expression::prefix("!", identifier(name));
        let is_stable = Expression::prefix("!", is_positive(down.clone()));
        let function = nary(
            "|",
            [
                nary("&", [is_inactive, is_positive(up.clone())]),
                nary("&", [identifier(name), is_stable]),
            ],
        );
        if function.depth() > Expression::MAX_DEPTH {
            let node = name.to_owned();
            return Err(DerivationError::FunctionTooLarge { node });
        }
        Ok(DerivedNode {
            name: name.to_owned(),
            source: DynamicsSource::Rates,
            rates: Some([up, down]),
            function,
            logic_comparison,
        })
    }

    /// Checks that the rates are finite, and compares them with `logic`.
    fn compare(
        &mut self,
        node: &str,
        up: &Expression,
        down: &Expression,
        logic: Option<&Result<Expression, DerivationError>>,
    ) -> Result<LogicComparison, DerivationError> {
        let mut variables = BTreeMap::from([(node.to_owned(), 0)]);
        let mut size = 0u64;
        let mut prepare = |attribute: &str, expression: &Expression| {
            size += count_parts(expression);
            let mut resolve = |name: &str| {
                let next = variables.len();
                let index = *variables.entry(name.to_owned()).or_insert(next);
                Some(Program::Variable(index))
            };
            Program::new(expression, &mut resolve)
                .map_err(|error| invalid_attribute(node, attribute, error.into()))
        };
        let up = prepare("rate_up", up)?;
        let down = prepare("rate_down", down)?;
        let logic_is_present = logic.is_some();
        let logic = logic.and_then(|logic| prepare("logic", logic.as_ref().ok()?).ok());

        let states = u32::try_from(variables.len())
            .ok()
            .and_then(|count| 1u64.checked_shl(count));
        let evaluations = states.and_then(|states| states.checked_mul(size));
        let budget = evaluations.and_then(|count| self.evaluations_left.checked_sub(count));
        let (Some(states), Some(budget)) = (states, budget) else {
            return Ok(match logic_is_present {
                true => LogicComparison::NotDecided,
                false => LogicComparison::Absent,
            });
        };
        self.evaluations_left = budget;

        let mut agrees = true;
        let mut state = vec![false; variables.len()];
        for number in 0..states {
            for (index, value) in state.iter_mut().enumerate() {
                *value = (number >> index) & 1 == 1;
            }
            let rates = [("rate_up", up.run(&state)), ("rate_down", down.run(&state))];
            if let Some((attribute, value)) = rates.iter().find(|(_, value)| !value.is_finite()) {
                let state = variables.into_iter();
                let bit = |index: usize| (number >> index) & 1 == 1;
                let problem = AttributeProblem::InvalidRate {
                    state: state.map(|(name, index)| (name, bit(index))).collect(),
                    value: *value,
                };
                return Err(invalid_attribute(node, attribute, problem));
            }
            let [(_, up), (_, down)] = rates;
            let next = if state[0] { down <= 0.0 } else { up > 0.0 };
            if let Some(logic) = &logic {
                agrees &= next == (logic.run(&state) != 0.0);
            }
        }
        Ok(match (logic_is_present, logic) {
            (false, _) => LogicComparison::Absent,
            (true, None) => LogicComparison::NotDecided,
            (true, Some(_)) if agrees => LogicComparison::Agrees,
            (true, Some(_)) => LogicComparison::Disagrees,
        })
    }
}

/// Replaces the parameters and references in the expressions of one attribute.
struct Resolver<'a, 'b> {
    derivation: &'a mut Derivation<'b>,
    expressions: &'a BTreeMap<&'a str, &'a Expression>,
    node: &'a str,
    attribute: &'static str,
    /// The references that contain the current expression, the outermost first.
    open_references: Vec<&'a str>,
}

impl<'a> Resolver<'a, '_> {
    /// Returns the expression without parameters and references. The depth is the number of
    /// operators and calls around the expression.
    fn resolve(
        &mut self,
        expression: &'a Expression,
        depth: usize,
    ) -> Result<Expression, DerivationError> {
        if !self.open_references.is_empty() {
            let left = self.derivation.references_left.checked_sub(1);
            self.derivation.references_left = left.ok_or_else(|| self.too_large())?;
        }
        if depth > Expression::MAX_DEPTH {
            return Err(self.too_large());
        }
        if let Expression::Identifier { name, .. } = expression {
            return self.resolve_name(name, depth);
        }
        let mut parts = Vec::new();
        for child in expression.children() {
            parts.push(self.resolve(child, depth + 1)?);
        }
        let mut parts = parts.into_iter();
        let mut next = || parts.next().expect("there is a part for each child");
        Ok(match expression {
            Expression::Prefix { operator, .. } => Expression::prefix(operator, next()),
            Expression::Infix { operator, .. } => Expression::infix(next(), operator, next()),
            Expression::Conditional { .. } => Expression::conditional(next(), next(), next()),
            Expression::Nary { operator, .. } => nary(operator, parts),
            Expression::Call { name, span, .. } => Expression::call(name, parts.collect(), *span),
            Expression::Identifier { .. } | Expression::Literal { .. } => expression.clone(),
        })
    }

    fn resolve_name(&mut self, name: &'a str, depth: usize) -> Result<Expression, DerivationError> {
        let invalid = |problem| Err(invalid_attribute(self.node, self.attribute, problem));
        if let Some(parameter) = name.strip_prefix('$') {
            return match self.derivation.parameters.get(parameter) {
                Some(value) if value.is_finite() => Ok(number(*value)),
                Some(value) => Err(DerivationError::InvalidParameter {
                    parameter: parameter.to_owned(),
                    reason: format!("{value} is not a finite number"),
                }),
                None => invalid(AttributeProblem::MissingParameter {
                    parameter: parameter.to_owned(),
                }),
            };
        }
        if let Some(reference) = name.strip_prefix('@') {
            let Some(target) = self.expressions.get(reference) else {
                return invalid(AttributeProblem::UnknownReference {
                    reference: reference.to_owned(),
                });
            };
            if let Some(start) = self.open_references.iter().position(|r| *r == reference) {
                let cycle = self.open_references[start..].iter().chain([&reference]);
                return invalid(AttributeProblem::ReferenceCycle {
                    cycle: cycle.map(|name| (*name).to_owned()).collect(),
                });
            }
            self.open_references.push(reference);
            let result = self.resolve(target, depth + 1)?;
            self.open_references.pop();
            return Ok(result);
        }
        match self.derivation.names.contains(name) {
            true => Ok(identifier(name)),
            false => invalid(AttributeProblem::UnknownNode {
                name: name.to_owned(),
            }),
        }
    }

    fn too_large(&self) -> DerivationError {
        let node = self.node.to_owned();
        DerivationError::FunctionTooLarge { node }
    }
}

fn invalid_attribute(node: &str, attribute: &str, problem: AttributeProblem) -> DerivationError {
    DerivationError::InvalidAttribute {
        node: node.to_owned(),
        attribute: attribute.to_owned(),
        problem,
    }
}

/// The number of values that are needed to compute the value of an expression.
fn count_parts(expression: &Expression) -> u64 {
    1 + expression.children().map(count_parts).sum::<u64>()
}

fn nary(operator: &str, operands: impl IntoIterator<Item = Expression>) -> Expression {
    Expression::nary(operator, operands).expect("there is at least one operand")
}

fn identifier(name: &str) -> Expression {
    Expression::identifier(name, Span::new(0, 0))
}

fn literal(text: &str) -> Expression {
    Expression::literal(text, Span::new(0, 0))
}

/// The expression for a finite number. A literal has no sign, and the sign of 0 has an effect in a
/// division.
fn number(value: f64) -> Expression {
    // This format has an exponent when the number is very large or small.
    let text = format!("{:?}", value.abs());
    let literal = literal(text.strip_suffix(".0").unwrap_or(&text));
    match value.is_sign_negative() {
        true => Expression::prefix("-", literal),
        false => literal,
    }
}
