//! The Boolean function of a node, derived from its rates.
//!
//! In MaBoSS the rates define the dynamics of a node, not its `logic` attribute: the reference
//! implementation flips a node according to the rates alone (`engine/src/engines/
//! StochasticSimulationEngine.cc` of MaBoSS: a node in state 0 offers the transition to 1 at
//! the rate `getRateUp` gives, a node in state 1 offers the transition to 0 at `getRateDown`),
//! and the `logic` attribute enters the dynamics only through the `@logic` alias of the rate
//! expressions. This module derives, for every node of a network, the Boolean function that the
//! rates denote, with the parameter values of the run configuration:
//!
//! ```text
//! next(x) = (!x & rate_up > 0) | (x & !(rate_down > 0))
//! ```
//!
//! — a node that is false becomes true when its upward rate can fire, and a node that is true
//! stays true while its downward rate cannot. The two rates are the ones the reference engine
//! evaluates (`engine/src/Node.cc`):
//!
//! - the `rate_up` attribute of the node, when the file writes one; otherwise the `logic`
//!   attribute `L` stands in — the engine gives the rate `(L != 0) ? 1 : 0` when there is no
//!   rate expression —; otherwise the rate is the number 0: the node never flips;
//! - the same for `rate_down`, with the fallback `(L != 0) ? 0 : 1`.
//!
//! An expression holds names of nodes, parameters `$name`, aliases `@name` of the attributes of
//! the node itself and numbers. The derivation resolves them all:
//!
//! - a parameter takes the value the [`ParameterValues`] holds; one without a value is the
//!   [`DerivationError::MissingParameter`] problem, naming the parameter;
//! - an alias `@name` takes the expression of the attribute `name` of the same node — `@logic`,
//!   `@rate_up`, `@rate_down` and every other attribute the file gives the node (the reference
//!   resolves an alias this way, `AliasExpression::getAliasExpression` calling
//!   `Node::getAttributeExpression`); one the node does not hold is the
//!   [`DerivationError::UnknownAlias`] problem; aliases that reference each other in a cycle
//!   are the [`DerivationError::AliasCycle`] problem;
//! - a call of a function is a function the user links into the simulation; its meaning is not
//!   in the file, and a rate holding one is the [`DerivationError::UnknownFunction`] problem;
//! - a bare name is a node of the network; one the network does not declare is the
//!   [`DerivationError::UnknownNode`] problem.
//!
//! # Decidability
//!
//! With concrete parameter values the sign of a rate is decided state by state — the zero
//! tests — unless the evaluation of the rate does not produce a number: the arithmetic of the
//! machine gives an infinity or a `NaN` on a division by zero, and such a rate is not
//! decidable from its zero tests; the [`DerivationError::RateNotDecidable`] problem names the
//! node, the rate and the state. The zero tests run when the state space — 2 to the power of
//! the number of nodes — fits in [`DerivationOptions::state_space_limit`]; beyond the limit the
//! function is still derived (it is an expression, not a truth table), the decidability of the
//! rates and the comparison with the `logic` attribute are simply not decided, and the
//! [`LogicComparison::NotDecided`] result says so.
//!
//! # The comparison with `logic`
//!
//! The `logic` attribute is checked against the derived function over every state, when the
//! state space fits in the limit and the attribute can be evaluated: the two functions agree,
//! differ — the [`LogicComparison::Disagrees`] result, the report entry of a conversion — or
//! the comparison is [`LogicComparison::NotDecided`]. A node without a `logic` attribute is
//! [`LogicComparison::Absent`]: the rates alone define its dynamics, and nothing is missing.
//!
//! # Example
//!
//! ```
//! use biodivine_lib_io_maboss::{
//!     BndModel, DerivationOptions, DynamicsSource, LogicComparison, ParameterValues,
//! };
//!
//! // A node whose `logic` attribute disagrees with its rates: the rates say the node stays
//! // true once it is true, the logic says it follows `p` alone.
//! let bnd = "\
//! node p { rate_up = 0; rate_down = 0; }
//! node x {
//!     logic = p;
//!     rate_up = p ? 1.0 : 0.0;
//!     rate_down = 0.0;
//! }
//! ";
//! let model = BndModel::parse(bnd).expect("the file is valid").into_value();
//! let values = ParameterValues::new();
//!
//! let derivation = model
//!     .derive_functions(&values, &DerivationOptions::new())
//!     .expect("the derivation");
//!
//! let x = derivation.find("x").expect("the node");
//! assert_eq!(x.source(), DynamicsSource::Rates);
//! // The derived function follows the rates: once true, `x` stays true (`rate_down` is 0),
//! // while `logic = p` would let it fall. The disagreement is report data, not an error.
//! assert_eq!(x.logic_comparison(), LogicComparison::Disagrees);
//! ```

use std::collections::HashMap;

use biodivine_lib_io_core::{Expression, Span};

use crate::bnd::{BndModel, Element, NodeDecl, NodeItem, ShorthandNode};
use crate::eval::{self, EvalIssue};
use crate::runconfig::RunConfigModel;

/// The concrete values of the parameters of a network: a name and the number it takes.
///
/// The rate expressions of a `.bnd` file read the parameters of the model with `$name`; a run
/// configuration assigns them with `$name = expr;`. This type holds the numbers those
/// assignments denote, in the order the configuration writes them; a name is stored without its
/// `$`. The reference implementation gives a parameter a value when it reads the configuration
/// (`RunConfigGrammar.y`: `var_decl` evaluates its expression at once), so an expression may
/// read the parameters an earlier assignment defines — [`ParameterValues::from_config`]
/// evaluates in that order.
///
/// # Example
///
/// ```
/// use biodivine_lib_io_maboss::{ParameterValues, RunConfigModel};
///
/// let config = RunConfigModel::parse("$rate = 2;\n$half = $rate / 2;\n")
///     .expect("the configuration is valid")
///     .into_value();
/// let values = ParameterValues::from_config(&config).expect("the values");
/// assert_eq!(values.find("rate"), Some(2.0));
/// assert_eq!(values.find("half"), Some(1.0));
/// ```
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ParameterValues {
    entries: Vec<(String, f64)>,
}

impl ParameterValues {
    /// No values at all.
    pub fn new() -> Self {
        Self::default()
    }

    /// The values the parameter assignments of a run configuration denote, in the order the
    /// configuration writes them; an assignment to a name an earlier one defined replaces the
    /// earlier value, as the reference implementation does.
    ///
    /// # Errors
    ///
    /// Returns [`DerivationError::UnresolvableParameter`] naming the parameter when one of the
    /// assignments does not denote a finite number: it reads a parameter no earlier assignment
    /// defines (the reference implementation throws `symbol … is not defined`), calls a
    /// function, holds something its evaluator cannot read, or evaluates to an infinity or a
    /// `NaN` — the derivation writes the value into the expressions it derives, and a value
    /// that is not a finite number is written as the division that produces it, so that a rate
    /// reading it fails its zero tests with a name rather than with a broken expression.
    pub fn from_config(config: &RunConfigModel) -> Result<Self, DerivationError> {
        let mut values = Self::new();
        for assignment in config.parameters() {
            let name = assignment.name();
            let lookup = |leaf: &str| -> Option<f64> {
                leaf.strip_prefix('$')
                    .and_then(|parameter| values.find(parameter))
            };
            let value = eval::evaluate(assignment.expression(), &lookup).map_err(|issue| {
                DerivationError::UnresolvableParameter {
                    parameter: name.to_owned(),
                    detail: describe_issue(&issue),
                }
            })?;
            values.insert(name, value);
        }
        Ok(values)
    }

    /// Gives the parameter `name` — without its `$` — the value `value`, replacing the value an
    /// earlier call gave it. A value that is not a finite number is accepted; the derivation
    /// writes it as the division that produces it, and a rate reading it fails its zero tests.
    pub fn insert(&mut self, name: impl Into<String>, value: f64) {
        let name = name.into();
        match self
            .entries
            .iter_mut()
            .find(|(existing, _)| *existing == name)
        {
            Some((_, slot)) => *slot = value,
            None => self.entries.push((name, value)),
        }
    }

    /// The value of the parameter `name` — without its `$`, as the configuration writes the
    /// name after it — when the values hold one.
    pub fn find(&self, name: &str) -> Option<f64> {
        self.entries
            .iter()
            .find(|(existing, _)| existing == name)
            .map(|(_, value)| *value)
    }

    /// The parameters and their values, in the order they were inserted.
    pub fn iter(&self) -> impl Iterator<Item = (&str, f64)> + '_ {
        self.entries
            .iter()
            .map(|(name, value)| (name.as_str(), *value))
    }
}

/// The options of a derivation.
///
/// # Example
///
/// ```
/// use biodivine_lib_io_maboss::DerivationOptions;
///
/// let options = DerivationOptions::new().with_state_space_limit(1 << 24);
/// assert_eq!(options.state_space_limit(), 1 << 24);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct DerivationOptions {
    state_space_limit: usize,
}

/// The state space the zero tests and the comparison with `logic` range over by default:
/// 2^20 states, 20 nodes. Beyond it the derivation still produces the function — an
/// expression, not a truth table — and reports [`LogicComparison::NotDecided`].
const DEFAULT_STATE_SPACE_LIMIT: usize = 1 << 20;

impl Default for DerivationOptions {
    fn default() -> Self {
        Self {
            state_space_limit: DEFAULT_STATE_SPACE_LIMIT,
        }
    }
}

impl DerivationOptions {
    /// The default options.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the number of states the zero tests and the comparison range over. A network of
    /// `n` nodes has `2^n` states; the check runs when that many fits in the limit.
    pub fn with_state_space_limit(mut self, limit: usize) -> Self {
        self.state_space_limit = limit;
        self
    }

    /// The number of states the zero tests and the comparison range over.
    pub fn state_space_limit(&self) -> usize {
        self.state_space_limit
    }
}

/// The Boolean functions of every node of a network, derived from its rates.
///
/// The result of [`BndModel::derive_functions`]; see that method for the derivation and the
/// module documentation for its rules.
#[derive(Debug, Clone, PartialEq)]
pub struct Derivation {
    nodes: Vec<DerivedNode>,
}

impl Derivation {
    /// The derived node of every node of the network, in the order the file declares them.
    pub fn nodes(&self) -> &[DerivedNode] {
        &self.nodes
    }

    /// The derived node of the node called `name`.
    pub fn find(&self, name: &str) -> Option<&DerivedNode> {
        self.nodes.iter().find(|node| node.name == name)
    }
}

/// The derived node of one node of the network: its function, where the dynamics came from,
/// and what the `logic` attribute says about them.
#[derive(Debug, Clone, PartialEq)]
pub struct DerivedNode {
    name: String,
    source: DynamicsSource,
    function: Expression,
    logic: Option<Expression>,
    logic_comparison: LogicComparison,
}

impl DerivedNode {
    /// The name of the node, as the file declares it.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Where the dynamics of the node came from: its own rates, its `logic` attribute, or
    /// neither.
    pub fn source(&self) -> DynamicsSource {
        self.source
    }

    /// The derived update function: a Boolean expression over the names of the nodes of the
    /// network, with every parameter and alias resolved — the value the node takes in the next
    /// step, given the values of this one. The spans of the tree are empty: the tree is
    /// derived, not read from a file.
    pub fn function(&self) -> &Expression {
        &self.function
    }

    /// The `logic` attribute of the node, as the file writes it, when the file gives one.
    pub fn logic(&self) -> Option<&Expression> {
        self.logic.as_ref()
    }

    /// Whether the `logic` attribute agrees with the derived function.
    pub fn logic_comparison(&self) -> LogicComparison {
        self.logic_comparison
    }
}

/// Where the dynamics of a node came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum DynamicsSource {
    /// The node writes a rate expression; the rates define the dynamics, and the `logic`
    /// attribute — when the file gives one — enters them only through the `@logic` alias. A
    /// conversion to a Boolean model loses the rates: the report entry of the conversion.
    Rates,
    /// The node writes no rate; its `logic` attribute defines the dynamics, as the fallback of
    /// the reference engine does (`Node::getRateUp`: `(L != 0) ? 1 : 0`).
    Logic,
    /// The node writes neither a rate nor a logic: it never changes — an input of the network
    /// in the reference implementation (`Node::isInputNode`) — and its function is the
    /// identity.
    Neither,
}

/// Whether the `logic` attribute of a node agrees with the function derived from its rates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum LogicComparison {
    /// The node has no `logic` attribute; there is nothing to compare.
    Absent,
    /// The two functions give the same value in every state, with the given parameter values.
    Agrees,
    /// A state in which the two functions differ. The dynamics follow the rates; this is the
    /// report entry of a conversion.
    Disagrees,
    /// The comparison was not run: the state space exceeds the limit of the options, or the
    /// `logic` attribute cannot be evaluated with the given values. The rates alone still
    /// define the dynamics.
    NotDecided,
}

/// Why the derivation of a network failed.
///
/// Every problem names what it is about: the node, the attribute of the node whose expression
/// holds the problem, and the name it holds — a parameter, an alias, a function, a node.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum DerivationError {
    /// An expression of a rate references a parameter the values do not hold.
    #[error(
        "the {attribute} of node `{node}` references the parameter `${parameter}`, which the values do not hold"
    )]
    MissingParameter {
        /// The node whose attribute holds the expression.
        node: String,
        /// The attribute of the node: `rate_up`, `rate_down` or `logic`.
        attribute: String,
        /// The parameter, without its `$`.
        parameter: String,
    },
    /// An expression of a rate references an attribute the node does not hold.
    #[error(
        "the {attribute} of node `{node}` references the alias `@{alias}`, which the node does not define"
    )]
    UnknownAlias {
        /// The node whose attribute holds the expression.
        node: String,
        /// The attribute of the node: `rate_up`, `rate_down` or `logic`.
        attribute: String,
        /// The alias, without its `@`.
        alias: String,
    },
    /// The attributes of a node reference each other in a cycle, so the rate has no value.
    #[error(
        "the {attribute} of node `{node}` references the aliases in a cycle: {}",
        cycle.join(" -> ")
    )]
    AliasCycle {
        /// The node whose attribute holds the expression.
        node: String,
        /// The attribute of the node: `rate_up`, `rate_down` or `logic`.
        attribute: String,
        /// The aliases of the cycle, in the order they reference each other; the first and the
        /// last are the same name.
        cycle: Vec<String>,
    },
    /// A rate calls a function whose meaning is not in the file: the user links the functions
    /// into the simulation at run time.
    #[error(
        "the {attribute} of node `{node}` calls the function `{function}`, whose meaning the derivation does not know"
    )]
    UnknownFunction {
        /// The node whose attribute holds the expression.
        node: String,
        /// The attribute of the node: `rate_up`, `rate_down` or `logic`.
        attribute: String,
        /// The name of the function.
        function: String,
    },
    /// An expression of a rate references a node the network does not declare. The reference
    /// implementation refuses it too (`Network::compile`: `node … used but not defined`).
    #[error(
        "the {attribute} of node `{node}` references the node `{name}`, which the network does not declare"
    )]
    UnknownNode {
        /// The node whose attribute holds the expression.
        node: String,
        /// The attribute of the node: `rate_up`, `rate_down` or `logic`.
        attribute: String,
        /// The name the expression holds.
        name: String,
    },
    /// A rate is not decidable from its zero tests: with the given parameter values it
    /// evaluates to an infinity or a `NaN` — the arithmetic of the machine on a division by
    /// zero — in some state, and its sign there is not a number.
    #[error(
        "the {attribute} of node `{node}` is not decidable from zero tests: it evaluates to {value} in the state {}",
        state.iter().map(|bit| if *bit { '1' } else { '0' }).collect::<String>()
    )]
    RateNotDecidable {
        /// The node whose attribute holds the expression.
        node: String,
        /// The attribute of the node: `rate_up` or `rate_down`.
        attribute: String,
        /// The state in which the rate does not evaluate to a number, one entry per node of
        /// the network in the order the file declares them.
        state: Vec<bool>,
        /// The value the rate evaluated to: infinite or `NaN`.
        value: f64,
    },
    /// Expanding the aliases of a rate multiplies faster than the file is long: the expansion
    /// exceeds the limit of the derivation.
    #[error(
        "expanding the aliases of the {attribute} of node `{node}` produces more than {limit} expressions"
    )]
    AliasExpansionTooLarge {
        /// The node whose attribute holds the expression.
        node: String,
        /// The attribute of the node: `rate_up`, `rate_down` or `logic`.
        attribute: String,
        /// The limit the expansion exceeded.
        limit: usize,
    },
    /// The network declares the same node twice; the reference implementation refuses it too
    /// (`NodeDecl`: `node … already defined`).
    #[error("the network declares the node `{name}` twice")]
    DuplicateNode {
        /// The name of the node.
        name: String,
    },
    /// A parameter assignment of a configuration does not denote a number: it reads a
    /// parameter no earlier assignment defines, calls a function, or holds something its
    /// evaluator cannot read. The reference implementation throws on an undefined symbol
    /// (`Symbols.h`: `symbol … is not defined`).
    #[error("the configuration cannot give the parameter `${parameter}` a value: {detail}")]
    UnresolvableParameter {
        /// The parameter, without its `$`.
        parameter: String,
        /// What the assignment holds that cannot be read.
        detail: String,
    },
}

/// The limit on the number of expressions an alias expansion may produce. The expansion of an
/// attribute that references two other attributes doubles the size at every level, so the
/// expansion of a file of a hundred small attributes can be astronomical; the limit keeps the
/// work proportional to a model rather than to the doubling. No reference model comes near it.
const ALIAS_EXPANSION_LIMIT: usize = 1_000_000;

impl DerivationError {
    /// The stable kebab-case diagnostic code of this problem.
    ///
    /// The mapping from a problem to its code lives here, at the definition of the problem: the
    /// match is exhaustive over the variants of this crate, so a variant added later cannot go
    /// out without a code chosen at its definition. Consumers (the converter of
    /// `biodivine-lib-io-logical`, Python bindings) report this code verbatim.
    pub fn code(&self) -> &'static str {
        match self {
            DerivationError::MissingParameter { .. } => "missing-parameter",
            DerivationError::UnknownAlias { .. } => "unknown-alias",
            DerivationError::AliasCycle { .. } => "alias-cycle",
            DerivationError::UnknownFunction { .. } => "unknown-function",
            DerivationError::UnknownNode { .. } => "unknown-node",
            DerivationError::RateNotDecidable { .. } => "rate-not-decidable",
            DerivationError::AliasExpansionTooLarge { .. } => "alias-expansion-too-large",
            DerivationError::DuplicateNode { .. } => "duplicate-node",
            DerivationError::UnresolvableParameter { .. } => "unresolvable-parameter",
        }
    }
}

impl BndModel {
    /// Derives the Boolean function of every node from its rates, with the parameter values
    /// `values` — the ones of a run configuration, [`ParameterValues::from_config`] — and the
    /// `options` of the derivation.
    ///
    /// The rates define the dynamics of the format; the `logic` attribute does not (see the
    /// module documentation for the derivation and its evidence). The result holds, per node
    /// in file order, the derived function — a Boolean expression over the names of the nodes
    /// — where the dynamics came from, and whether the `logic` attribute agrees with the
    /// function.
    ///
    /// # Errors
    ///
    /// Returns the [`DerivationError`] that names the offender: a parameter without a value, a
    /// rate whose sign is not a number in some state, an alias or a node or a function the
    /// derivation cannot resolve, a node declared twice. The problems of the `logic` attribute
    /// alone — one no rate reaches — do not fail the derivation: the comparison is then
    /// [`LogicComparison::NotDecided`], because the dynamics do not depend on it.
    ///
    /// # Example
    ///
    /// ```
    /// use biodivine_lib_io_maboss::{BndModel, DerivationOptions, ParameterValues};
    ///
    /// let model = BndModel::parse("node x { rate_up = $k; rate_down = 0; }\n")
    ///     .expect("the file is valid")
    ///     .into_value();
    /// let mut values = ParameterValues::new();
    /// values.insert("k", 1.0);
    /// let derivation = model
    ///     .derive_functions(&values, &DerivationOptions::new())
    ///     .expect("the derivation");
    /// assert_eq!(derivation.nodes().len(), 1);
    /// ```
    pub fn derive_functions(
        &self,
        values: &ParameterValues,
        options: &DerivationOptions,
    ) -> Result<Derivation, DerivationError> {
        let nodes = collect_nodes(self)?;
        let names: Vec<&str> = nodes.iter().map(|node| node.name).collect();
        let index: HashMap<&str, usize> = names
            .iter()
            .enumerate()
            .map(|(position, name)| (*name, position))
            .collect();

        // The effective rates and the function of every node, with the parameters and the
        // aliases resolved.
        let prepared: Vec<PreparedNode> = nodes
            .iter()
            .map(|node| prepare_node(node, &index, values))
            .collect::<Result<Vec<_>, _>>()?;

        // The zero tests and the comparison with `logic` run when the state space fits in the
        // limit; beyond it neither is decided.
        let decidable =
            state_count(names.len()).is_some_and(|count| count <= options.state_space_limit);

        let mut derivations = Vec::with_capacity(prepared.len());
        for (node, prepared_node) in nodes.iter().zip(&prepared) {
            let mut comparison = if !prepared_node.logic_declared {
                LogicComparison::Absent
            } else if !decidable || prepared_node.logic.is_none() {
                LogicComparison::NotDecided
            } else {
                LogicComparison::Agrees
            };

            if decidable {
                let count = state_count(names.len()).expect("checked above");
                let mut state = vec![false; names.len()];
                for step in 0..count {
                    for (bit, slot) in state.iter_mut().enumerate() {
                        *slot = ((step >> bit) & 1) == 1;
                    }
                    // The zero tests: every rate of the node evaluates to a finite number.
                    evaluate_rates(node.name, prepared_node, &names, &state)?;
                    // The comparison, when the attribute can be evaluated in this state.
                    if comparison == LogicComparison::Agrees
                        && let (Some(function), Some(logic)) = (
                            prepared_node.function.as_ref(),
                            prepared_node.logic.as_ref(),
                        )
                    {
                        let derived = evaluate_tree(function, &names, &state);
                        let declared = evaluate_tree(logic, &names, &state);
                        match (derived, declared) {
                            (Ok(derived), Ok(declared)) => {
                                if (derived != 0.0) != (declared != 0.0) {
                                    comparison = LogicComparison::Disagrees;
                                    break;
                                }
                            }
                            // A problem with the attribute alone leaves the comparison
                            // undecided; the derived function evaluates the same rates the
                            // zero tests ran, so a problem with it cannot happen — the arm
                            // keeps the match total.
                            _ => {
                                comparison = LogicComparison::NotDecided;
                                break;
                            }
                        }
                    }
                }
            }

            let function = prepared_node.function.clone().unwrap_or_else(|| {
                // A node with neither rates nor logic never changes: the identity.
                Expression::identifier(node.name, Span::new(0, 0))
            });
            derivations.push(DerivedNode {
                name: node.name.to_owned(),
                source: prepared_node.source,
                function,
                logic: prepared_node.logic_expression.clone(),
                logic_comparison: comparison,
            });
        }

        Ok(Derivation { nodes: derivations })
    }
}

/// The number of states `nodes` nodes have, or [`None`] when it does not fit in a `usize`.
fn state_count(nodes: usize) -> Option<usize> {
    if nodes >= usize::BITS as usize {
        return None;
    }
    Some(1usize << nodes)
}

/// The attributes of a declared node, as the reference engine reads them: the last assignment
/// of an expression attribute wins, and a string assignment never replaces an expression
/// (`Node::setAttributeExpression` writes the field, `setAttributeString` writes another map).
enum Attributes<'a> {
    /// A `node NAME { … }` declaration.
    Declared(&'a NodeDecl),
    /// A compact declaration `NAME : expr`: a node whose logic is its expression and nothing
    /// else — as in the reference, where the declaration creates a node with the single item
    /// `logic`.
    Shorthand(&'a ShorthandNode),
}

impl Attributes<'_> {
    /// The expression of the attribute called `name`, the last one when the file writes one
    /// twice.
    fn expression(&self, name: &str) -> Option<&Expression> {
        match self {
            Attributes::Declared(decl) => last_expression(decl, name),
            Attributes::Shorthand(node) => {
                if name == "logic" {
                    Some(node.logic())
                } else {
                    None
                }
            }
        }
    }
}

/// One node of the network as the file declares it.
struct DeclaredNode<'a> {
    name: &'a str,
    attributes: Attributes<'a>,
}

/// The declared nodes of a network, in file order; a node declared twice is the
/// [`DerivationError::DuplicateNode`] problem.
fn collect_nodes(model: &BndModel) -> Result<Vec<DeclaredNode<'_>>, DerivationError> {
    let mut nodes: Vec<DeclaredNode<'_>> = Vec::new();
    for element in model.elements() {
        match element {
            Element::Node(decl) => {
                refuse_duplicate(&mut nodes, decl.name())?;
                nodes.push(DeclaredNode {
                    name: decl.name(),
                    attributes: Attributes::Declared(decl),
                });
            }
            Element::Shorthand(decl) => {
                refuse_duplicate(&mut nodes, decl.name())?;
                nodes.push(DeclaredNode {
                    name: decl.name(),
                    attributes: Attributes::Shorthand(decl),
                });
            }
            // A single expression, the `targets , factors` header and a comment are not nodes.
            _ => {}
        }
    }
    Ok(nodes)
}

/// Refuses a node whose name the network already declares.
fn refuse_duplicate<'a>(
    nodes: &mut Vec<DeclaredNode<'a>>,
    name: &str,
) -> Result<(), DerivationError> {
    if nodes.iter().any(|node| node.name == name) {
        return Err(DerivationError::DuplicateNode {
            name: name.to_owned(),
        });
    }
    Ok(())
}

/// The expression of the last attribute called `name` whose value is an expression.
fn last_expression<'a>(decl: &'a NodeDecl, name: &str) -> Option<&'a Expression> {
    decl.items()
        .iter()
        .rev()
        .filter_map(|item| match item {
            NodeItem::Attribute(attribute) => Some(attribute),
            _ => None,
        })
        .filter(|attribute| attribute.name() == name)
        .find_map(|attribute| attribute.value().as_expression())
}

/// The prepared node: the source of its dynamics, the effective rates and the function, with
/// every parameter and alias resolved.
struct PreparedNode {
    source: DynamicsSource,
    /// The effective upward rate; [`None`] for a node with neither rates nor logic.
    rate_up: Option<Expression>,
    /// The effective downward rate, as [`PreparedNode::rate_up`].
    rate_down: Option<Expression>,
    /// The derived function; [`None`] for a node with neither rates nor logic (the identity).
    function: Option<Expression>,
    /// The `logic` attribute as the file writes it, for the report.
    logic_expression: Option<Expression>,
    /// Whether the file gives a `logic` attribute at all.
    logic_declared: bool,
    /// The `logic` attribute, prepared; [`None`] when the preparation failed and no rate
    /// reaches it — the comparison is then [`LogicComparison::NotDecided`].
    logic: Option<Expression>,
}

/// The effective rates and the function of one declared node.
fn prepare_node(
    node: &DeclaredNode<'_>,
    index: &HashMap<&str, usize>,
    values: &ParameterValues,
) -> Result<PreparedNode, DerivationError> {
    let source = if node.attributes.expression("rate_up").is_some()
        || node.attributes.expression("rate_down").is_some()
    {
        DynamicsSource::Rates
    } else if node.attributes.expression("logic").is_some() {
        DynamicsSource::Logic
    } else {
        DynamicsSource::Neither
    };

    let logic_expression = node.attributes.expression("logic").cloned();
    let logic_declared = logic_expression.is_some();

    // The `logic` attribute, prepared when it is there. When the rates reach it — through the
    // `@logic` alias — a problem with it fails the derivation (the reference engine evaluates
    // it then, and throws); when no rate reaches it, a problem leaves the comparison
    // undecided: the dynamics do not depend on it.
    let mut logic: Option<Expression> = None;
    let mut logic_error: Option<DerivationError> = None;
    if let Some(declared_logic) = node.attributes.expression("logic") {
        match prepare(
            declared_logic,
            node.name,
            "logic",
            index,
            values,
            &node.attributes,
        ) {
            Ok(prepared) => logic = Some(prepared),
            Err(error) => logic_error = Some(error),
        }
    }

    // The fallback rate of the engine, per rate: a rate the file does not write reads the
    // `logic` attribute — `(L != 0) ? 1 : 0` upward, `(L != 0) ? 0 : 1` downward — and with no
    // logic either, the number 0. The fallback needs the prepared logic, so a logic the
    // derivation cannot prepare fails here when a rate is missing and the fallback stands in:
    // the reference engine evaluates the attribute then, and throws.
    let fallback = |on_true: &str, on_false: &str| -> Result<Option<Expression>, DerivationError> {
        match logic.clone() {
            Some(prepared) => Ok(Some(Expression::conditional(
                prepared,
                literal(on_true),
                literal(on_false),
            ))),
            // The file declares a logic the derivation cannot prepare: the engine evaluates
            // the attribute for the fallback rate, and throws — so the derivation fails, and
            // names the problem. (A logic no rate reaches never comes here: the rates are
            // written, and the fallback stands in only for a rate the file does not write.)
            None if logic_declared => Err(logic_error
                .clone()
                .unwrap_or_else(|| unreachable!("a declared logic was prepared above"))),
            None if source == DynamicsSource::Rates => Ok(Some(literal("0"))),
            None => Ok(None),
        }
    };

    let rate_up = match node.attributes.expression("rate_up") {
        Some(rate) => Some(prepare(
            rate,
            node.name,
            "rate_up",
            index,
            values,
            &node.attributes,
        )?),
        None => fallback("1", "0")?,
    };
    let rate_down = match node.attributes.expression("rate_down") {
        Some(rate) => Some(prepare(
            rate,
            node.name,
            "rate_down",
            index,
            values,
            &node.attributes,
        )?),
        None => fallback("0", "1")?,
    };

    // next(x) = (!x & rate_up > 0) | (x & !(rate_down > 0))
    let function = if source == DynamicsSource::Neither {
        None
    } else {
        let x = Expression::identifier(node.name, Span::new(0, 0));
        let up = Expression::infix(rate_up.clone().expect("built above"), ">", literal("0"));
        let down = Expression::infix(rate_down.clone().expect("built above"), ">", literal("0"));
        Some(Expression::infix(
            Expression::infix(Expression::prefix("!", x.clone()), "&", up),
            "|",
            Expression::infix(x, "&", Expression::prefix("!", down)),
        ))
    };

    Ok(PreparedNode {
        source,
        rate_up,
        rate_down,
        function,
        logic_expression,
        logic_declared,
        logic,
    })
}

/// A number literal at an empty span: the spans of a derived expression are empty, the tree is
/// derived, not read.
fn literal(text: &str) -> Expression {
    Expression::literal(text, Span::new(0, 0))
}

/// Resolves the parameters and the aliases of one expression of one node, into the expression
/// the derivation evaluates and prints.
fn prepare(
    expr: &Expression,
    node: &str,
    attribute: &str,
    index: &HashMap<&str, usize>,
    values: &ParameterValues,
    attributes: &Attributes<'_>,
) -> Result<Expression, DerivationError> {
    /// One step of the preparation walk.
    enum Work<'a> {
        /// Resolve this node of the tree.
        Enter(&'a Expression),
        /// An alias expansion opens: the name goes on the active chain.
        OpenAlias(&'a str),
        /// An alias expansion closes: the name leaves the active chain.
        CloseAlias,
        /// Build a prefix application from the operand on the result stack.
        BuildPrefix(&'a str),
        /// Build a binary application from the two operands on the result stack.
        BuildBinary(&'a str),
        /// Build a conditional from its three operands on the result stack.
        BuildConditional,
        /// Build a built-in call from its arguments on the result stack.
        BuildCall {
            /// The name of the function.
            name: &'a str,
            /// The number of arguments.
            count: usize,
            /// The span the call keeps.
            span: Span,
        },
    }

    let mut work: Vec<Work<'_>> = vec![Work::Enter(expr)];
    let mut out: Vec<Expression> = Vec::new();
    // The aliases open at this point of the walk, innermost last. The stack order keeps the
    // expansions nested — an expansion closes before anything opened inside it — so this list
    // is exactly the chain of aliases the walk is inside, and a name already in it is a cycle.
    let mut active: Vec<&str> = Vec::new();
    let mut produced = 0usize;

    while let Some(step) = work.pop() {
        match step {
            Work::Enter(entry) => match entry {
                Expression::Literal { text, span } => {
                    out.push(Expression::literal(text.clone(), *span));
                    produced += 1;
                }
                Expression::Identifier { name, span } => {
                    produced += 1;
                    if let Some(parameter) = name.strip_prefix('$') {
                        match values.find(parameter) {
                            Some(value) => out.push(parameter_leaf(value, *span)),
                            None => {
                                return Err(DerivationError::MissingParameter {
                                    node: node.to_owned(),
                                    attribute: attribute.to_owned(),
                                    parameter: parameter.to_owned(),
                                });
                            }
                        }
                    } else if let Some(alias) = name.strip_prefix('@') {
                        let target = attributes.expression(alias).ok_or_else(|| {
                            DerivationError::UnknownAlias {
                                node: node.to_owned(),
                                attribute: attribute.to_owned(),
                                alias: alias.to_owned(),
                            }
                        })?;
                        // The open marker goes under the expansion and the close marker above
                        // it, so the name is active exactly while the expansion is walked.
                        work.push(Work::CloseAlias);
                        work.push(Work::Enter(target));
                        work.push(Work::OpenAlias(alias));
                    } else if index.contains_key(name.as_str()) {
                        out.push(Expression::identifier(name.clone(), *span));
                    } else {
                        return Err(DerivationError::UnknownNode {
                            node: node.to_owned(),
                            attribute: attribute.to_owned(),
                            name: name.clone(),
                        });
                    }
                }
                Expression::Call {
                    name,
                    arguments,
                    span,
                } => {
                    // The two functions the reference implementation builds in
                    // (`engine/src/BuiltinFunctions.cc`): `log(value[, base])` and
                    // `exp(value[, base])`. Every other call is a function the user links into
                    // the simulation at run time; its meaning is not in the file.
                    if matches!(name.as_str(), "log" | "exp") && (1..=2).contains(&arguments.len())
                    {
                        work.push(Work::BuildCall {
                            name,
                            count: arguments.len(),
                            span: *span,
                        });
                        for argument in arguments.iter().rev() {
                            work.push(Work::Enter(argument));
                        }
                    } else {
                        return Err(DerivationError::UnknownFunction {
                            node: node.to_owned(),
                            attribute: attribute.to_owned(),
                            function: name.clone(),
                        });
                    }
                }
                Expression::Prefix { operator, operand } => {
                    work.push(Work::BuildPrefix(operator));
                    work.push(Work::Enter(operand));
                }
                Expression::Infix {
                    left,
                    operator,
                    right,
                } => {
                    work.push(Work::BuildBinary(operator));
                    work.push(Work::Enter(right));
                    work.push(Work::Enter(left));
                }
                Expression::Conditional {
                    condition,
                    on_true,
                    on_false,
                } => {
                    work.push(Work::BuildConditional);
                    work.push(Work::Enter(on_false));
                    work.push(Work::Enter(on_true));
                    work.push(Work::Enter(condition));
                }
            },
            Work::OpenAlias(name) => {
                if let Some(position) = active.iter().position(|open| *open == name) {
                    let mut cycle: Vec<String> = active[position..]
                        .iter()
                        .map(|name| (*name).to_owned())
                        .collect();
                    cycle.push(name.to_owned());
                    return Err(DerivationError::AliasCycle {
                        node: node.to_owned(),
                        attribute: attribute.to_owned(),
                        cycle,
                    });
                }
                active.push(name);
            }
            Work::CloseAlias => {
                active.pop();
            }
            Work::BuildPrefix(operator) => {
                let operand = out.pop().expect("the operand is on the stack");
                out.push(Expression::prefix(operator, operand));
                produced += 1;
                if produced > ALIAS_EXPANSION_LIMIT {
                    return Err(too_large(node, attribute));
                }
            }
            Work::BuildBinary(operator) => {
                let right = out.pop().expect("an operand is on the stack");
                let left = out.pop().expect("two operands are on the stack");
                out.push(Expression::infix(left, operator, right));
                produced += 1;
                if produced > ALIAS_EXPANSION_LIMIT {
                    return Err(too_large(node, attribute));
                }
            }
            Work::BuildConditional => {
                let on_false = out.pop().expect("an operand is on the stack");
                let on_true = out.pop().expect("an operand is on the stack");
                let condition = out.pop().expect("an operand is on the stack");
                out.push(Expression::conditional(condition, on_true, on_false));
                produced += 1;
                if produced > ALIAS_EXPANSION_LIMIT {
                    return Err(too_large(node, attribute));
                }
            }
            Work::BuildCall { name, count, span } => {
                let mut arguments = Vec::with_capacity(count);
                for _ in 0..count {
                    arguments.push(out.pop().expect("an argument is on the stack"));
                }
                arguments.reverse();
                out.push(Expression::call(name, arguments, span));
                produced += 1;
                if produced > ALIAS_EXPANSION_LIMIT {
                    return Err(too_large(node, attribute));
                }
            }
        }
    }

    Ok(out.pop().expect("the walk leaves one expression"))
}

/// The error of an alias expansion past [`ALIAS_EXPANSION_LIMIT`].
fn too_large(node: &str, attribute: &str) -> DerivationError {
    DerivationError::AliasExpansionTooLarge {
        node: node.to_owned(),
        attribute: attribute.to_owned(),
        limit: ALIAS_EXPANSION_LIMIT,
    }
}

/// The leaf a parameter value becomes: the number it writes when it is a finite number, and
/// the division that produces it otherwise — an infinity or a `NaN` has no decimal text, and
/// the division keeps the value exact and makes a rate reading it fail its zero tests with a
/// name.
fn parameter_leaf(value: f64, span: Span) -> Expression {
    if value.is_finite() {
        return Expression::literal(value.to_string(), span);
    }
    let zero = literal("0");
    if value.is_nan() {
        return Expression::infix(literal("0"), "/", zero);
    }
    let one = if value.is_sign_negative() {
        Expression::prefix("-", literal("1"))
    } else {
        literal("1")
    };
    Expression::infix(one, "/", zero)
}

/// A problem of the evaluation, as text for the error of a configuration parameter.
fn describe_issue(issue: &EvalIssue<'_>) -> String {
    match issue {
        EvalIssue::Leaf(name) => {
            format!("it references `{name}`, which no earlier assignment defines")
        }
        EvalIssue::Call(name) => format!("it calls the function `{name}`"),
        EvalIssue::Operator(operator) => format!("it holds the operator `{operator}`"),
        EvalIssue::Literal(text) => format!("it holds the number `{text}`"),
    }
}

/// Evaluates the two rates of a node in one state; a rate that does not evaluate to a finite
/// number is the [`DerivationError::RateNotDecidable`] problem.
fn evaluate_rates(
    node: &str,
    prepared: &PreparedNode,
    names: &[&str],
    state: &[bool],
) -> Result<(), DerivationError> {
    for (attribute, rate) in [
        ("rate_up", prepared.rate_up.as_ref()),
        ("rate_down", prepared.rate_down.as_ref()),
    ] {
        let Some(rate) = rate else { continue };
        let value = evaluate_tree(rate, names, state).map_err(|issue| {
            // A prepared expression holds only node names, numbers and the operators of the
            // table: an evaluation problem here is the division leaf of a parameter value that
            // is not a finite number, and the rate is not decidable.
            let _ = issue;
            DerivationError::RateNotDecidable {
                node: node.to_owned(),
                attribute: attribute.to_owned(),
                state: state.to_vec(),
                value: f64::NAN,
            }
        })?;
        if !value.is_finite() {
            return Err(DerivationError::RateNotDecidable {
                node: node.to_owned(),
                attribute: attribute.to_owned(),
                state: state.to_vec(),
                value,
            });
        }
    }
    Ok(())
}

/// The number a Boolean holds: 1 or 0, the way the C cast `(bool)` gives it back.
fn flag(value: bool) -> f64 {
    f64::from(u8::from(value))
}

/// Evaluates a prepared expression — one whose parameters and aliases are resolved — in a
/// state: every leaf but a number is the name of a node, and its value is the state of the
/// node.
fn evaluate_tree<'e>(
    expr: &'e Expression,
    names: &[&str],
    state: &[bool],
) -> Result<f64, EvalIssue<'e>> {
    eval::evaluate(expr, &|leaf| {
        names
            .iter()
            .position(|name| *name == leaf)
            .map(|position| flag(state[position]))
    })
}
