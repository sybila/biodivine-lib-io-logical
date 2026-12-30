//! Conversions between [`LogicalModel`] and the MaBoSS format, which is supported by the crate
//! `biodivine-lib-io-maboss`.
//!
//! A MaBoSS model is a network (a `.bnd` file) and a configuration (a `.cfg` file). When there are
//! several configurations, the caller chooses one of them, because its parameters can change the
//! behavior of the network. When a simulation needs several `.cfg` files together, add the elements
//! of all files to one [`RunConfigModel`].
//!
//! # Example
//!
//! This example reads a model with rates, and then writes it again.
//!
//! ```
//! use biodivine_lib_io_logical::{ConversionOptions, Level, maboss};
//! use biodivine_lib_io_maboss::{BndModel, RunConfigModel};
//!
//! let network = "node A {}\nnode B { rate_up = A ? $fast : 0; rate_down = A ? 0 : $fast / 2; }";
//! let network: BndModel = network.parse().expect("valid");
//! let config: RunConfigModel = "$fast = 10; A.istate = 1;".parse().expect("valid");
//! let model = maboss::to_logical(&network, &config).expect("the rates are valid").into_value();
//! assert!(model.variables()[0].is_input());
//! assert_eq!(model.variables()[0].initial_level(), Some(Level::ONE));
//!
//! let options = ConversionOptions::default();
//! let written = maboss::from_logical(&model, &options).expect("the model is Boolean");
//! let (network, config) = written.value();
//! assert_eq!(
//!     network.to_string(),
//!     "node A {\n}\n\
//!      node B {\n  logic = A;\n  rate_up = @logic ? $u_B : 0;\n  rate_down = @logic ? 0 : $d_B;\n}\n"
//! );
//! assert_eq!(config.to_string(), "$u_B = 1;\n$d_B = 1;\nA.istate = 1;\n");
//! ```
//!
//! To write all files of the model together, add both results to a
//! [`MaBoSSModel`](biodivine_lib_io_maboss::MaBoSSModel).
//!
//! # From MaBoSS
//!
//! - Every node is a Boolean variable. Its update function says which value the node can have after
//!   its next change: a node that is 0 can change when its `rate_up` is positive, and a node that is
//!   1 can change when its `rate_down` is positive. The size of the rates is lost.
//! - The attribute `logic` has no effect on this when it is different from the rates. When both are
//!   the same function, the update function has the form of `logic`.
//! - A node without `logic` and without rates never changes, so it is an input: its update function
//!   keeps its level. A node `x` with `logic = x` is the same.
//! - A part of a rate that computes with several nodes, such as `0.5 * A + 0.2 * B`, is evaluated in
//!   all states of these nodes. The size of this computation is limited.
//! - The initial levels are the values of `istate`, unless they are random. When a node has several
//!   ones, the last one is used.
//!
//! # To MaBoSS
//!
//! - The update function is the attribute `logic`. The rates are 1 when they change the node to the
//!   value of `logic`, and 0 otherwise. The parameters `$u_x` and `$d_x` in the configuration can
//!   change the rates of the node `x`.
//! - An input is a node without attributes. MaBoSS never changes such a node. A variable without
//!   regulators and without an update function is written in the same way, because the format cannot
//!   express that its function is not known. See
//!   [`LogicalModel::turn_unknown_constants_into_inputs`].
//! - MaBoSS chooses a random initial value for each variable without an initial level.
//!
//! # Annotations
//!
//! A comment that starts with `#!`, such as `//#!name:Toggle`, is an annotation as in an `.aeon` file.
//! In the network, the line can also start with `#!`, without the `//`.
//! The module [`aeon`](crate::aeon) describes how annotations are read and written. They are written
//! at the start of the network.
//!
//! # Codes
//!
//! | code | kind | meaning |
//! | --- | --- | --- |
//! | `annotations-dropped` | report | the format has no links and notes, or cannot express the keys of a property |
//! | `annotations-split` | report | a property has several lines, so it is written as several ones |
//! | `attributes-dropped` | report | nodes have other attributes than `logic` and the rates |
//! | `boolean-encoding` | report | Boolean variables replace a multi-valued one |
//! | `comments-dropped` | report | the common model has no comments |
//! | `display-names-dropped` | report | the format has no display names |
//! | `functions-dropped` | report | the format cannot declare an uninterpreted function that is not used |
//! | `history-dropped` | report | the format has no history of the model |
//! | `invalid-initial-values-dropped` | report | initial values are for unknown nodes, or cannot be computed |
//! | `logic-disagrees` | report | the attribute `logic` is not the same function as the rates |
//! | `logic-not-compared` | report | it is not known if `logic` is the same function as the rates |
//! | `model-name-dropped` | report | the name of the model has several lines |
//! | `operators-replaced` | report | a function has operators that the common model does not have |
//! | `parameters-dropped` | report | the common model has no parameters |
//! | `random-initial-values-dropped` | report | the common model has no random initial values |
//! | `rates-dropped` | report | the common model has no rates |
//! | `regulations-dropped` | report | the format has no regulations |
//! | `renamed` | report | the format does not allow a name |
//! | `settings-dropped` | report | the common model has no settings of a simulation, such as its time or a schedule |
//! | `unknown-annotation-target` | report | an annotation belongs to an object that is not in the model |
//! | `unknown-constant-as-input` | report | an unknown constant is written as an input, because the format has no unknown functions |
//! | `function-not-expressible` | error | the format cannot express an update function |
//! | `function-too-large` | error | a function is too large without the operators that the common model does not have |
//! | `invalid-name` | error | the format does not allow a name, and [`Renaming::Allow`] is not set |
//! | `invalid-parameter` | error | the value of a parameter cannot be computed |
//! | `invalid-rate` | error | a rate or `logic` cannot be computed; only the first one is reported |
//! | `missing-parameter` | error | a parameter of the network has no value in the configuration |
//! | `missing-update-function` | error | a variable is regulated, but has no update function |
//! | `multi-valued-variable` | error | the format is Boolean, and [`Dynamics::Change`] is not set |
//! | `repeated-target` | error | there are several nodes with the same name |
//!
//! The errors of [`ValidationIssue`](crate::ValidationIssue) are also possible.
//!
//! [`Renaming::Allow`]: crate::Renaming::Allow
//! [`Dynamics::Change`]: crate::Dynamics::Change

mod reader;

use crate::conversion::annotations;
use crate::conversion::boolean::{self, Syntax, TooLarge, no_span};
use crate::conversion::log::Log;
use crate::{
    Condition, Conversion, ConversionError, ConversionOptions, Level, LogicalModel, UpdateFunction,
    Variable, VariableName,
};
use biodivine_lib_io_core::Expression;
use biodivine_lib_io_maboss::{
    Attribute, AttributeProblem, BndModel, Comment, DerivationError, DerivedNode, DynamicsSource,
    Element, IStateGroup, LogicComparison, ModelError, NodeAttribute, NodeDecl, NodeItem,
    ParameterAssignment, RunConfigElement, RunConfigModel, evaluate,
};
use reader::Reader;
use std::collections::{BTreeMap, HashSet};

/// The start of a comment that is an annotation.
const ANNOTATION: &str = "#!";
const LOGIC: &str = "logic";
const RATE_UP: &str = "rate_up";
const RATE_DOWN: &str = "rate_down";
const INITIAL_STATE: &str = "istate";

/// Converts a MaBoSS network to the common model. The configuration gives the values of the
/// parameters and the initial levels. See the [module](self) for the details.
///
/// For a network without parameters, the configuration can be empty.
///
/// # Errors
///
/// Returns a [`ConversionError`] when the functions of the nodes are not defined, for example
/// because a parameter has no value, or when they are too large.
pub fn to_logical(
    network: &BndModel,
    config: &RunConfigModel,
) -> Result<Conversion<LogicalModel>, ConversionError> {
    let mut log = Log::default();
    let mut names = HashSet::new();
    for node in network.nodes() {
        if !names.insert(node.name()) {
            let message = "there are several nodes with this name";
            log.error("repeated-target", Some(&name(node.name())), message);
        }
    }
    let parameters = config.parameter_values().unwrap_or_else(|error| {
        log.error("invalid-parameter", None, error.to_string());
        BTreeMap::new()
    });
    log.check()?;
    let derived = network
        .derive_functions(&parameters)
        .unwrap_or_else(|error| {
            report_derivation_error(network, &parameters, &error, &mut log);
            Vec::new()
        });
    log.check()?;

    let initial_levels = read_initial_levels(&names, config, &parameters, &mut log);
    let mut result = LogicalModel::new();
    let reader = Reader::new();
    for (node, derived) in network.nodes().zip(&derived) {
        let mut variable = Variable::new(name(node.name()));
        let level = initial_levels.get(node.name()).copied().flatten();
        variable
            .set_initial_level(level)
            .expect("the level is Boolean");
        if derived.source() == DynamicsSource::Neither {
            variable
                .set_update_function(Some(variable.identity()))
                .expect("the variable is Boolean");
        } else {
            match read_function(node, derived, variable.name(), &reader, &mut log) {
                Ok(condition) => variable
                    .set_update_function(Some(UpdateFunction::boolean(condition)))
                    .expect("the variable is Boolean"),
                Err(TooLarge) => {
                    log.error(TooLarge::CODE, Some(variable.name()), TooLarge::MESSAGE);
                }
            }
        }
        result.variables.push(variable);
    }
    report_dropped(network, config, &mut log);
    let comments = find_comments(network, config);
    annotations::read_comments(comments.into_iter(), ANNOTATION, &mut result, &mut log);
    log.finish(result)
}

fn name(name: &str) -> VariableName {
    VariableName::new(name).expect("names in the format are not empty")
}

/// Reports why the functions of the nodes are not defined. A missing configuration is a likely
/// reason, so all missing parameters are reported and not only the first.
fn report_derivation_error(
    network: &BndModel,
    parameters: &BTreeMap<String, f64>,
    error: &DerivationError,
    log: &mut Log,
) {
    let (code, node) = match error {
        DerivationError::InvalidAttribute {
            problem: AttributeProblem::MissingParameter { .. },
            ..
        } => {
            let mut seen = HashSet::new();
            for node in network.nodes() {
                let values = node.attributes().map(Attribute::value);
                for expression in values.filter_map(|it| it.as_expression()) {
                    reader::find_names(expression, &mut |name| {
                        if let Some(parameter) = name.strip_prefix('$')
                            && !parameters.contains_key(parameter)
                            && seen.insert(parameter)
                        {
                            let message = format!("the parameter `{name}` has no value");
                            let node = self::name(node.name());
                            log.error("missing-parameter", Some(&node), message);
                        }
                    });
                }
            }
            return;
        }
        DerivationError::FunctionTooLarge { node } => (TooLarge::CODE, Some(node)),
        DerivationError::InvalidAttribute { node, .. } => ("invalid-rate", Some(node)),
        _ => ("invalid-rate", None),
    };
    let node = node.map(|it| name(it));
    log.error(code, node.as_ref(), error.to_string());
}

/// Reads the initial values, where `None` is a random one.
fn read_initial_levels<'a>(
    nodes: &HashSet<&str>,
    config: &'a RunConfigModel,
    parameters: &BTreeMap<String, f64>,
    log: &mut Log,
) -> BTreeMap<&'a str, Option<Level>> {
    let value = |expression: &Expression| {
        let resolve = |name: &str| parameters.get(name.strip_prefix('$')?).copied();
        evaluate(expression, resolve)
            .ok()
            .filter(|it| it.is_finite())
    };
    let mut levels = BTreeMap::new();
    let mut invalid = 0;
    for element in config.elements() {
        let (names, values) = match element {
            RunConfigElement::NodeAttribute(attribute) if is_initial_state(attribute) => {
                let level = value(attribute.value()).map(|it| (it >= 0.0).then(|| level(it)));
                (vec![attribute.node()], level.map(|it| vec![it]))
            }
            RunConfigElement::IStateGroup(group) => {
                let names = group.nodes().iter().map(String::as_str);
                (names.collect(), read_group(group, value))
            }
            _ => continue,
        };
        // There are no values when one of them cannot be computed.
        let mut values = values.unwrap_or_default().into_iter();
        for name in names {
            match values.next() {
                Some(level) if nodes.contains(name) => {
                    levels.insert(name, level);
                }
                _ => invalid += 1,
            }
        }
    }
    let random = levels.values().filter(|it| it.is_none()).count();
    log.dropped(
        "random-initial-values-dropped",
        random,
        "random initial value",
    );
    let item = "invalid initial value";
    log.dropped("invalid-initial-values-dropped", invalid, item);
    levels
}

/// MaBoSS accepts the names of these attributes in upper and lower case.
fn is_initial_state(attribute: &NodeAttribute) -> bool {
    attribute.name().eq_ignore_ascii_case(INITIAL_STATE)
}

fn level(value: f64) -> Level {
    if value == 0.0 {
        Level::ZERO
    } else {
        Level::ONE
    }
}

/// The initial level of each node of a group, or `None` when the group is not valid. A level is
/// random unless it is the same in all states that are possible.
fn read_group(
    group: &IStateGroup,
    value: impl Fn(&Expression) -> Option<f64>,
) -> Option<Vec<Option<Level>>> {
    let mut possible: Vec<Vec<Level>> = Vec::new();
    for term in group.terms() {
        let state = |it| value(it).filter(|it| *it >= 0.0).map(level);
        let states = term.states().iter().map(state);
        let states: Vec<Level> = states.collect::<Option<_>>()?;
        if states.len() != group.nodes().len() {
            return None;
        }
        // The probability of a single state has no effect.
        let probability = value(term.probability())?;
        let is_single = group.terms().len() == 1;
        if probability < 0.0 && !is_single {
            return None;
        }
        if probability > 0.0 || is_single {
            possible.push(states);
        }
    }
    let first = possible.first()?;
    let nodes = 0..group.nodes().len();
    let levels = nodes.map(|index| {
        let first = first[index];
        let is_same = possible.iter().all(|states| states[index] == first);
        is_same.then_some(first)
    });
    Some(levels.collect())
}

/// Reads the update function of a node, and compares it with the attribute `logic`.
fn read_function(
    node: &NodeDecl,
    derived: &DerivedNode,
    variable: &VariableName,
    reader: &Reader,
    log: &mut Log,
) -> Result<Condition, TooLarge> {
    // A function with parameters or references is only available as a part of the rates.
    let is_node = |name: &str| (!name.starts_with(['$', '@'])).then_some(0.0);
    let logic = node.expression(LOGIC);
    let logic = logic.filter(|it| evaluate(it, is_node).is_ok());

    let comparison = derived.logic_comparison();
    let condition = match (derived.rates(), comparison, logic) {
        (None, ..) => reader.read_logic(derived.function())?,
        (Some(_), LogicComparison::Agrees, Some(logic)) => reader.read_logic(logic)?,
        (Some([up, down]), ..) => reader.read_rates(variable, up, down)?,
    };
    if reader.is_changed.take() {
        let message = "`and`, `or` and `not` replace the other operators";
        log.report("operators-replaced", Some(variable), message);
    }
    match comparison {
        LogicComparison::Disagrees => {
            let message = "the update function is from the rates, because the attribute `logic` is a \
                           different function";
            log.report("logic-disagrees", Some(variable), message);
        }
        LogicComparison::NotDecided => {
            let logic = logic.and_then(|logic| reader.read_logic(logic).ok());
            if logic.as_ref() != Some(&condition) {
                let message = "the update function is from the rates, and the attribute `logic` can be \
                               a different function";
                log.report("logic-not-compared", Some(variable), message);
            }
            reader.is_changed.set(false);
        }
        _ => {}
    }
    Ok(condition)
}

/// Reports everything that the common model cannot express.
fn report_dropped(network: &BndModel, config: &RunConfigModel, log: &mut Log) {
    let attributes = || network.nodes().flat_map(NodeDecl::attributes);
    // MaBoSS does not use these attributes when they have a text.
    let has_name = |it: &Attribute, names: &[&str]| {
        it.value().as_expression().is_some() && names.contains(&it.name())
    };
    let rates = attributes().filter(|it| has_name(it, &[RATE_UP, RATE_DOWN]));
    log.dropped("rates-dropped", rates.count(), "rate");
    let others = attributes().filter(|it| !has_name(it, &[LOGIC, RATE_UP, RATE_DOWN]));
    log.dropped("attributes-dropped", others.count(), "attribute");
    let parameters = config.parameters().count();
    log.dropped("parameters-dropped", parameters, "parameter");
    let of_nodes = config.node_attributes().filter(|it| !is_initial_state(it));
    let settings = config.settings().count() + of_nodes.count() + config.schedules().count();
    log.dropped("settings-dropped", settings, "setting");
}

/// The texts of all comments.
fn find_comments<'a>(network: &'a BndModel, config: &'a RunConfigModel) -> Vec<&'a str> {
    let mut comments = Vec::new();
    for element in network.elements() {
        match element {
            Element::Comment(comment) => comments.push(comment.text()),
            Element::Node(node) => comments.extend(node.items().iter().filter_map(|it| match it {
                NodeItem::Comment(comment) => Some(comment.text()),
                _ => None,
            })),
            _ => {}
        }
    }
    comments.extend(config.elements().iter().filter_map(|it| match it {
        RunConfigElement::Comment(comment) => Some(comment.text()),
        _ => None,
    }));
    comments
}

/// Converts the common model to a MaBoSS network and its configuration. See the [module](self) for
/// the details.
///
/// # Errors
///
/// Returns a [`ConversionError`] when the format cannot express the model, and the options do not
/// allow the necessary changes.
pub fn from_logical(
    model: &LogicalModel,
    options: &ConversionOptions,
) -> Result<Conversion<(BndModel, RunConfigModel)>, ConversionError> {
    let mut log = Log::default();
    let original = model;
    let replace_missing = boolean::require_functions;
    let model = boolean::prepare(original, options, is_valid_name, replace_missing, &mut log)?;
    boolean::drop_regulations(original.regulations(), &mut log);
    let annotations = annotations::write_comments(&model, original, ANNOTATION, &mut log);

    let mut network = BndModel::new();
    let mut config = RunConfigModel::new();
    for annotation in annotations {
        let comment = Comment::new(annotation).expect("an annotation has one line");
        network.add_element(Element::Comment(comment));
    }
    for variable in model.variables() {
        let name = variable.name().as_str();
        let mut node = NodeDecl::new(name).expect("invalid names were changed");
        // A variable with a single level is not an input here, because MaBoSS could activate it.
        let is_input = variable.max_level() == Level::ONE && variable.is_input();
        if !is_input && let Some(function) = variable.update_function() {
            match write_function(function) {
                Ok(logic) => add_function(&mut node, logic, &mut config),
                Err(message) => {
                    log.error("function-not-expressible", Some(variable.name()), message);
                }
            }
        }
        network.add_element(Element::Node(node));
    }
    for variable in model.variables() {
        if let Some(level) = variable.initial_level() {
            let value = literal(if level == Level::ZERO { "0" } else { "1" });
            let attribute = NodeAttribute::new(variable.name().as_str(), INITIAL_STATE, value);
            let attribute = attribute.expect("invalid names were changed");
            config.add_element(RunConfigElement::NodeAttribute(attribute));
        }
    }
    log.finish((network, config))
}

/// Whether both files can have a node with this name.
fn is_valid_name(name: &str) -> bool {
    NodeDecl::new(name).is_ok() && NodeAttribute::new(name, INITIAL_STATE, literal("0")).is_ok()
}

fn literal(text: &str) -> Expression {
    Expression::literal(text, no_span())
}

fn write_function(function: &UpdateFunction) -> Result<Attribute, String> {
    /// The function of a node has this many operators around `logic`, and it cannot be deeper than
    /// other expressions.
    const DEPTH_OF_RATES: usize = 5;

    let syntax = Syntax {
        not: "!",
        and: "&",
        or: "|",
        constant: |value| literal(if value { "1" } else { "0" }),
        has_functions: false,
    };
    let logic = syntax.write(function).map_err(|it| it.message())?;
    if logic.depth() + DEPTH_OF_RATES > Expression::MAX_DEPTH {
        return Err("the function has too many nested operators".to_owned());
    }
    Attribute::with_expression(LOGIC, logic).map_err(|error: ModelError| error.to_string())
}

/// Adds the attribute `logic` to a node, with rates that follow it.
fn add_function(node: &mut NodeDecl, logic: Attribute, config: &mut RunConfigModel) {
    let [up, down] = ["u", "d"].map(|prefix| format!("{prefix}_{}", node.name()));
    let is_active = Expression::identifier(format!("@{LOGIC}"), no_span());
    let rate = |parameter: &str| Expression::identifier(format!("${parameter}"), no_span());
    let rate_up = Expression::conditional(is_active.clone(), rate(&up), literal("0"));
    let rate_down = Expression::conditional(is_active, literal("0"), rate(&down));
    node.add_item(NodeItem::Attribute(logic));
    for (name, rate) in [(RATE_UP, rate_up), (RATE_DOWN, rate_down)] {
        let attribute = Attribute::with_expression(name, rate).expect("the rate is valid");
        node.add_item(NodeItem::Attribute(attribute));
    }
    for parameter in [up, down] {
        let parameter = ParameterAssignment::new(&parameter, literal("1"));
        let parameter = parameter.expect("the name is valid");
        config.add_element(RunConfigElement::Parameter(parameter));
    }
}
