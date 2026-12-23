//! Conversions between [`LogicalModel`] and the format of GINsim (`.zginml` and `.ginml`), which is
//! supported by the crate `biodivine-lib-io-ginsim`.
//!
//! # Example
//!
//! This example reads a model in which `B` needs the level 2 of `A`, and then writes it again.
//!
//! ```
//! use biodivine_lib_io_ginsim::GinsimModel;
//! use biodivine_lib_io_logical::{ConversionOptions, Level, ginsim};
//!
//! let file = r#"<gxl><graph class="regulatory" id="default_name" nodeorder="A B">
//!     <node id="A" maxvalue="2" input="true"/>
//!     <node id="B" maxvalue="1"><value val="1"><exp str="!A"/></value></node>
//!     <edge id="A:B" from="A" to="B" minvalue="2" sign="negative"/>
//! </graph></gxl>"#;
//! let file: GinsimModel = file.parse().expect("valid");
//! let model = ginsim::to_logical(&file).expect("the functions are valid").into_value();
//! assert_eq!(model.regulations()[0].threshold(), Some(Level::new(2)));
//!
//! let options = ConversionOptions::default();
//! let written = ginsim::from_logical(&model, &options).expect("the names are valid");
//! let variable = written.value().find_variable("B").expect("it exists");
//! assert_eq!(variable.expression_terms().next(), file.variables()[1].expression_terms().next());
//! ```
//!
//! # From GINsim
//!
//! - A variable that is an input has no update function. If the file has an update function or edges
//!   for it, they have no effect, and they are not included.
//! - Expressions and logical parameters are translated to one update function, which selects the
//!   highest level that applies. See the documentation of the
//!   [format](biodivine_lib_io_ginsim#update-functions) for their meaning.
//! - A variable that is not an input and has no update function gets none in the common model
//!   either. GINsim keeps it at the level 0.
//! - When a level of an update function is above the maximum level of the variable, the maximum is
//!   raised.
//! - Edges are regulations, and `minvalue` is the threshold. An edge with different effects for its
//!   levels has the sign [`Sign::Dual`], or [`Sign::Unknown`] if one of the effects is unknown.
//! - Links are annotations with the qualifier `link`, and comments are notes. The common model has
//!   no annotations of regulations, so they are added to the annotations of the target.
//! - A variable has an initial level when the file has only one initial state, and this state has
//!   one level for it. There is a separate state for inputs.
//!
//! # To GINsim
//!
//! **Edges.** A reference such as `A:2` in an expression selects an edge, and not a level. The edges
//! between two variables divide the levels of the source into ranges, and `A:2` is the range from 2
//! to the start of the next edge. For this reason, there must be an edge for every level at which a
//! condition changes its value:
//!
//! | condition for `B`, where `A` has the maximum level 3 | edges from `A` to `B` | expression |
//! | --- | --- | --- |
//! | `A >= 2` | from 2 | `A` |
//! | `A < 2` | from 2 | `!A` |
//! | `A = 1` | from 1 to 1, from 2 | `A:1` |
//! | `A = 1`, and `A >= 3` elsewhere in the function | from 1 to 1, from 2 to 2, from 3 | `A:1` and `A:3` |
//!
//! These edges are created from the update functions and the regulations together:
//!
//! - A regulation without a threshold gets the thresholds that the update function needs, and all
//!   edges have its sign. When the only one is 1, the edge has no `minvalue`.
//! - An edge for which there is no regulation has an unknown sign.
//! - Regulations with the same source, target and threshold are merged. The result has an unknown
//!   sign unless all of them have the same one.
//!
//! **Update functions.** They are written as expressions. GINsim does not define which level is used
//! when expressions for several levels hold; version 3.1 uses the level 0. The conditions are
//! therefore changed so that at most one of them holds. Expressions have no constants, so a variable
//! that always has the same level has it as the base level (`basevalue`), or an expression such as
//! `A | !A` when it has regulators. Update functions with more than 1000 parts are written as logical
//! parameters if this is shorter, because GINsim needs very long to read such expressions. A variable
//! with 15 or more regulators can still be a problem, because GINsim considers all combinations of
//! them.
//!
//! **Other content.** The initial levels are written as one initial state. All links are written,
//! but without their qualifiers. Several notes are one comment, with empty lines between them.
//!
//! **Names.** The names can have ASCII letters, digits, `_` and `-`. They cannot begin with a digit
//! or `-`. When a name is changed, the original one becomes the display name if there is none. Many
//! other formats do not allow `-`, so a model from GINsim may need [`Renaming::Allow`].
//!
//! # Codes
//!
//! | code | kind | meaning |
//! | --- | --- | --- |
//! | `annotations-dropped` | report | the format cannot express an annotation |
//! | `annotations-moved` | report | annotations of edges are added to the target |
//! | `archive-files-dropped` | report | the archive has other files, such as perturbations or simulation settings |
//! | `display-names-dropped` | report | an XML file cannot contain a display name |
//! | `effects-dropped` | report | an edge has a list of effects, which is replaced by one sign |
//! | `essentiality-dropped` | report | the format does not say if a regulation is essential |
//! | `initial-levels-dropped` | report | an initial state has several levels for a variable, a level that is too high, or an unknown variable |
//! | `initial-state-names-dropped` | report | the common model has no name of the initial state |
//! | `initial-states-dropped` | report | there are several initial states, so none is used |
//! | `input-functions-dropped` | report | inputs have update functions, which have no effect |
//! | `layout-dropped` | report | the common model has no positions and styles |
//! | `maximum-level-raised` | report | an update function uses levels above the maximum level |
//! | `missing-update-function` | report | GINsim keeps a variable without an update function at the level 0 |
//! | `model-id-dropped` | report | the common model has no identifier of the model |
//! | `notes-merged` | report | several notes are one comment |
//! | `qualifiers-dropped` | report | the format has only links without a qualifier |
//! | `regulations-added` | report | an update function depends on a level for which there is no regulation |
//! | `regulations-dropped` | report | inputs have edges, which have no effect |
//! | `regulations-merged` | report | several regulations are written as one edge |
//! | `renamed` | report | the format does not allow a name |
//! | `thresholds-changed` | report | a regulation gets the thresholds from the update function |
//! | `thresholds-dropped` | report | a threshold is above the maximum level of the source |
//! | `unknown-content-dropped` | report | an element or an attribute is not a part of the format, or it is a style |
//! | `upper-thresholds-dropped` | report | an edge is not active at high levels of the source |
//! | `cancelled` | error | a trigger of the crate [`cancel_this`] stopped the conversion |
//! | `function-not-expressible` | error | the format cannot express an update function |
//! | `function-too-large` | error | an update function is too large after a necessary change |
//! | `invalid-function` | error | the update function in the file is not valid |
//! | `invalid-name` | error | the format does not allow a name, and [`Renaming::Allow`] is not set |
//! | `too-many-levels` | error | a level is above [`Variable::HIGHEST_MAX_LEVEL`] |
//!
//! The errors of [`ValidationIssue`](crate::ValidationIssue) are also possible.
//!
//! [`Renaming::Allow`]: crate::Renaming::Allow

use crate::conversion::boolean::{Expansion, Syntax, TooLarge, no_span};
use crate::conversion::levels::{
    Reader, max_levels, normalize_functions, selected_levels, set_levels,
};
use crate::conversion::log::{Log, count_people_and_dates};
use crate::conversion::names::{keep_as_display_names, rename_variables};
use crate::{
    Annotation, Annotations, ComparisonOperator, Condition, Conversion, ConversionError,
    ConversionOptions, Level, LogicalModel, Regulation, Sign, Term, UpdateFunction, Variable,
    VariableName,
};
use biodivine_lib_io_core::Expression;
use biodivine_lib_io_ginsim as format;
use biodivine_lib_io_ginsim::{
    Edge, ExpressionTerm, GinsimModel, InitialState, Parameter, XmlElement, dialect,
};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// The qualifier of all links, because the format does not have qualifiers.
const LINK: &str = "link";
/// The name of the initial state that is written.
const INITIAL_STATE: &str = "initial_state";
/// An update function with more parts than this can be written as parameters.
const LARGE_FUNCTION: usize = 1000;
/// The identifier of a model that was not chosen by the user.
const DEFAULT_ID: &str = "default_name";

/// Converts a GINsim model to the common model. See the [module](self) for the details.
///
/// # Errors
///
/// Returns a [`ConversionError`] when an update function is not valid, or when a level is too high.
pub fn to_logical(model: &GinsimModel) -> Result<Conversion<LogicalModel>, ConversionError> {
    let mut log = Log::default();
    let mut result = LogicalModel::new();
    let mut positions = HashMap::new();
    let mut ignored_functions = 0;
    for (index, (source, function)) in model.update_functions().enumerate() {
        positions.insert(source.id(), index);
        let mut variable = Variable::new(name(source.id()));
        let display_name = source.name().filter(|it| *it != source.id());
        variable.set_display_name(display_name.map(str::to_owned));
        add_annotation(variable.annotations_mut(), &source.annotation());
        let function = match function {
            _ if source.is_input() => {
                ignored_functions += usize::from(!matches!(function, Ok(None)));
                None
            }
            Ok(Some(function)) => Some(read_function(&function)),
            Ok(None) => {
                report_missing_function(&variable, &mut log);
                None
            }
            Err(error) => {
                for problem in error.diagnostics() {
                    log.error("invalid-function", Some(variable.name()), problem.message());
                }
                None
            }
        };
        set_levels(&mut variable, source.max_level(), None, function, &mut log);
        result.variables.push(variable);
    }
    log.dropped(
        "input-functions-dropped",
        ignored_functions,
        "update function",
    );
    read_edges(model, &positions, &mut result, &mut log);
    read_initial_states(model, &positions, &mut result, &mut log);
    add_annotation(result.annotations_mut(), &model.annotation());
    report_dropped_content(model, &mut log);
    log.finish(result)
}

fn name(id: &str) -> VariableName {
    VariableName::new(id).expect("identifiers are not empty")
}

fn report_missing_function(variable: &Variable, log: &mut Log) {
    let message = "the variable has no update function, so GINsim keeps it at the level 0";
    log.report("missing-update-function", Some(variable.name()), message);
}

/// Adds the links and the comment to the annotations. Returns the number of added items.
fn add_annotation(annotations: &mut Annotations, added: &format::Annotation) -> usize {
    let links = added.links().iter().map(|link| Annotation::new(LINK, link));
    annotations.links.extend(links);
    if !added.comment().is_empty() {
        annotations.notes.push(added.comment().to_owned());
    }
    added.links().len() + usize::from(!added.comment().is_empty())
}

fn read_function(function: &format::UpdateFunction) -> UpdateFunction {
    let mut reader = Reader {
        variable: &name,
        expansion: &mut Expansion::new(),
        is_changed: false,
    };
    let terms = function.terms().iter().map(|term| {
        let condition = reader.read(term.condition());
        let condition = condition.expect("no operators of the format are expanded");
        Term::new(Level::new(term.level()), condition)
    });
    UpdateFunction::new(terms.collect(), Level::ZERO)
}

fn read_edges(
    model: &GinsimModel,
    positions: &HashMap<&str, usize>,
    result: &mut LogicalModel,
    log: &mut Log,
) {
    let mut thresholds: HashMap<(&str, &str), BTreeSet<u32>> = HashMap::new();
    for edge in model.edges() {
        let levels = thresholds
            .entry((edge.source(), edge.target()))
            .or_default();
        levels.insert(threshold(edge).unwrap_or(1));
    }
    let (mut of_inputs, mut too_high, mut upper, mut effects, mut moved) = (0, 0, 0, 0, 0);
    for edge in model.edges() {
        let target = positions[edge.target()];
        if model.variables()[target].is_input() {
            of_inputs += 1;
            continue;
        }
        let annotations = result.variables[target].annotations_mut();
        moved += add_annotation(annotations, &edge.annotation());

        let source = &result.variables[positions[edge.source()]];
        let highest = source.max_level().value();
        let mut regulation = Regulation::new(source.name().clone(), name(edge.target()));
        match threshold(edge) {
            Some(level) if level > highest => too_high += 1,
            Some(level) => regulation = regulation.with_threshold(Level::new(level)),
            None => {}
        }
        // An edge usually ends where the next one begins.
        let first = threshold(edge).unwrap_or(1).saturating_add(1);
        let mut later = thresholds[&(edge.source(), edge.target())].range(first..);
        let next = later.next().map_or(highest, |next| highest.min(next - 1));
        upper += usize::from(edge.max_level().is_some_and(|it| it.min(highest) != next));

        let mut signs = edge.effects().map(|(_, sign)| read_sign(sign));
        let sign = match (edge.sign(), signs.next()) {
            (Some(sign), _) => read_sign(sign),
            (None, None) => Sign::Unknown,
            (None, Some(first)) => {
                effects += 1;
                signs.fold(first, |all, sign| match (all, sign) {
                    (Sign::Unknown, _) | (_, Sign::Unknown) => Sign::Unknown,
                    _ if all == sign => sign,
                    _ => Sign::Dual,
                })
            }
        };
        result.regulations.push(regulation.with_sign(sign));
    }
    log.dropped("regulations-dropped", of_inputs, "regulation");
    log.dropped("thresholds-dropped", too_high, "threshold");
    log.dropped("upper-thresholds-dropped", upper, "upper threshold");
    log.dropped("effects-dropped", effects, "effect list");
    if moved > 0 {
        let message = format!("annotations of edges are added to their targets ({moved})");
        log.report("annotations-moved", None, message);
    }
}

/// The lowest level of the source at which the edge has an effect, if the file gives it.
fn threshold(edge: &Edge) -> Option<u32> {
    let effects = edge.effects().map(|(level, _)| level);
    edge.min_level().or(effects.min())
}

fn read_sign(sign: format::Sign) -> Sign {
    match sign {
        format::Sign::Positive => Sign::Positive,
        format::Sign::Negative => Sign::Negative,
        format::Sign::Dual => Sign::Dual,
        format::Sign::Unknown => Sign::Unknown,
    }
}

fn read_initial_states(
    model: &GinsimModel,
    positions: &HashMap<&str, usize>,
    result: &mut LogicalModel,
    log: &mut Log,
) {
    let of_variables: Vec<_> = model.initial_states().collect();
    let of_inputs: Vec<_> = model.initial_input_states().collect();
    let (mut dropped_states, mut dropped_levels, mut names) = (0, 0, 0);
    for states in [of_variables, of_inputs] {
        let [state] = states.as_slice() else {
            dropped_states += states.len();
            continue;
        };
        names += usize::from(!["", INITIAL_STATE].contains(&state.name()));
        for (id, levels) in state.levels() {
            let variable = positions.get(id).map(|index| &mut result.variables[*index]);
            let is_set = match (variable, levels) {
                (Some(variable), [level]) => {
                    let level = Some(Level::new(*level));
                    variable.set_initial_level(level).is_ok()
                }
                _ => false,
            };
            dropped_levels += usize::from(!is_set);
        }
    }
    log.dropped("initial-states-dropped", dropped_states, "initial state");
    log.dropped("initial-levels-dropped", dropped_levels, "initial level");
    log.dropped("initial-state-names-dropped", names, "initial state name");
}

/// Reports the content that the common model cannot express.
fn report_dropped_content(model: &GinsimModel, log: &mut Log) {
    const VARIABLE: [&str; 5] = ["id", "name", "maxvalue", "basevalue", "input"];
    const EDGE: [&str; 7] = [
        "id", "from", "to", "minvalue", "maxvalue", "sign", "effects",
    ];
    let is_unknown = |known: &[&str], element: &XmlElement| {
        let attributes = element.attributes();
        attributes.filter(|(name, _)| !known.contains(name)).count()
    };
    let has_layout = |name, element: &XmlElement| usize::from(element.find_child(name).is_some());
    let mut unknown = model.unknown_elements().count();
    let mut layout = 0;
    for variable in model.variables() {
        unknown += variable.unknown_elements().count() + is_unknown(&VARIABLE, variable.element());
        layout += has_layout("nodevisualsetting", variable.element());
    }
    for edge in model.edges() {
        unknown += edge.unknown_elements().count() + is_unknown(&EDGE, edge.element());
        layout += has_layout("edgevisualsetting", edge.element());
    }
    log.dropped("layout-dropped", layout, "layout setting");
    log.dropped("unknown-content-dropped", unknown, "other element");
    let files = model.other_entries().len();
    log.dropped("archive-files-dropped", files, "file");
    let has_id = model.id().is_some_and(|id| id != DEFAULT_ID);
    log.dropped("model-id-dropped", usize::from(has_id), "model identifier");
}

/// Converts the common model to a GINsim model. See the [module](self) for the details.
///
/// # Errors
///
/// Returns a [`ConversionError`] when the format cannot express the model, and the options do not
/// allow the necessary changes.
pub fn from_logical(
    model: &LogicalModel,
    options: &ConversionOptions,
) -> Result<Conversion<GinsimModel>, ConversionError> {
    let mut log = Log::default();
    log.check_structure(model)?;
    let mut model = model.clone();
    keep_as_display_names(&mut model, is_valid_name);
    rename_variables(&mut model, options.renaming(), is_valid_name, &mut log);
    let mut expansion = Expansion::new();
    normalize_functions(
        &mut model,
        |terms| terms.len() > 1,
        &mut expansion,
        &mut log,
    );
    log.check()?;

    let max_levels = max_levels(&model);
    let connections = connect(&model, &max_levels, &mut log);
    let mut incoming: HashMap<&VariableName, BTreeMap<&VariableName, &Connection>> = HashMap::new();
    for connection in &connections {
        let sources = incoming.entry(connection.target).or_default();
        sources.insert(connection.source, connection);
    }
    let mut result = GinsimModel::new();
    let mut losses = Losses::default();
    let mut inputs = HashSet::new();
    let no_edges = BTreeMap::new();
    for variable in model.variables() {
        let mut written = write_variable(variable, &mut losses);
        let edges = incoming.get(variable.name()).unwrap_or(&no_edges);
        if let Some(function) = variable.update_function() {
            let writer = FunctionWriter {
                edges,
                max_levels: &max_levels,
            };
            if let Err((code, message)) = writer.write(function, &mut written, &mut expansion) {
                log.error(code, Some(variable.name()), message);
            }
        } else if edges.is_empty() {
            inputs.insert(variable.name());
            written.make_input();
        } else {
            report_missing_function(variable, &mut log);
        }
        result.add_variable(written).expect("the names are unique");
    }
    for connection in &connections {
        for edge in connection.write() {
            result.add_edge(edge).expect("the variables exist");
        }
    }
    write_initial_levels(&model, &inputs, &mut result);
    result.set_annotation(losses.write_annotation(model.annotations()));
    log.dropped_essentiality(&model);
    losses.report(&mut log);
    log.finish(result)
}

fn is_valid_name(name: &str) -> bool {
    format::Variable::new(name).is_ok()
}

/// Counts the descriptions that the format cannot express.
#[derive(Default)]
struct Losses {
    annotations: usize,
    display_names: usize,
    merged_notes: usize,
    qualifiers: usize,
}

impl Losses {
    fn write_annotation(&mut self, annotations: &Annotations) -> format::Annotation {
        let mut result = format::Annotation::new();
        for link in &annotations.links {
            match result.clone().with_link(link.resource()) {
                Ok(added) => {
                    self.qualifiers += usize::from(link.qualifier() != LINK);
                    result = added;
                }
                Err(_) => self.annotations += 1,
            }
        }
        let comment = annotations.notes.join("\n\n");
        match result.clone().with_comment(comment) {
            Ok(added) => {
                result = added;
                if annotations.notes.len() > 1 {
                    self.merged_notes += annotations.notes.len();
                }
            }
            Err(_) => self.annotations += annotations.notes.len(),
        }
        self.annotations += count_people_and_dates(annotations);
        result
    }

    fn report(&self, log: &mut Log) {
        log.dropped("annotations-dropped", self.annotations, "annotation");
        log.dropped("display-names-dropped", self.display_names, "display name");
        log.dropped("qualifiers-dropped", self.qualifiers, "qualifier");
        if self.merged_notes > 0 {
            let message = format!("{} notes are merged into comments", self.merged_notes);
            log.report("notes-merged", None, message);
        }
    }
}

/// Writes a variable without its update function.
fn write_variable(variable: &Variable, losses: &mut Losses) -> format::Variable {
    let name = variable.name().as_str();
    let mut written = format::Variable::new(name).expect("invalid names were changed");
    written.set_max_level(variable.max_level().value());
    if let Some(display_name) = variable.display_name()
        && written.set_name(display_name).is_err()
    {
        losses.display_names += 1;
    }
    written.set_annotation(losses.write_annotation(variable.annotations()));
    written
}

fn write_initial_levels(
    model: &LogicalModel,
    inputs: &HashSet<&VariableName>,
    result: &mut GinsimModel,
) {
    let (mut of_variables, mut of_inputs) = (Vec::new(), Vec::new());
    for variable in model.variables() {
        if let Some(level) = variable.initial_level() {
            let is_input = inputs.contains(variable.name());
            let levels = if is_input {
                &mut of_inputs
            } else {
                &mut of_variables
            };
            levels.push((variable.name().as_str(), vec![level.value()]));
        }
    }
    let state = |levels: Vec<_>| {
        let has_levels = !levels.is_empty();
        let state = InitialState::new(INITIAL_STATE, levels);
        has_levels.then_some(state.expect("each variable has one level"))
    };
    result
        .set_initial_states(state(of_variables))
        .and_then(|()| result.set_initial_input_states(state(of_inputs)))
        .expect("the variables exist");
}

/// All edges between two variables.
struct Connection<'a> {
    source: &'a VariableName,
    target: &'a VariableName,
    /// The first level and the sign of each edge. An edge ends where the next one begins.
    edges: BTreeMap<u32, Sign>,
    /// The sign of the regulations without a threshold.
    general: Option<Sign>,
    /// Whether the file has to contain the first levels.
    is_explicit: bool,
}

impl<'a> Connection<'a> {
    fn new(source: &'a VariableName, target: &'a VariableName) -> Self {
        Self {
            source,
            target,
            edges: BTreeMap::new(),
            general: None,
            is_explicit: false,
        }
    }

    fn edge_id(&self, index: usize) -> String {
        let Self { source, target, .. } = self;
        if self.edges.len() > 1 {
            format!("{source}:{target}:{}", index + 1)
        } else {
            format!("{source}:{target}")
        }
    }

    fn write(&self) -> Vec<Edge> {
        let mut result = Vec::new();
        let [source, target] = [self.source, self.target].map(VariableName::as_str);
        let ends = self.edges.keys().skip(1).map(|next| Some(next - 1));
        for ((start, sign), end) in self.edges.iter().zip(ends.chain([None])) {
            let mut edge = Edge::new(source, target).expect("invalid names were changed");
            edge.set_id(self.edge_id(result.len()))
                .expect("the names have no spaces");
            edge.set_min_level(self.is_explicit.then_some(*start));
            edge.set_max_level(end);
            edge.set_sign(Some(match sign {
                Sign::Positive => format::Sign::Positive,
                Sign::Negative => format::Sign::Negative,
                Sign::Dual => format::Sign::Dual,
                Sign::Unknown => format::Sign::Unknown,
            }));
            result.push(edge);
        }
        result
    }
}

/// Finds the edges that are necessary for the regulations and the update functions.
fn connect<'a>(
    model: &'a LogicalModel,
    max_levels: &HashMap<VariableName, Level>,
    log: &mut Log,
) -> Vec<Connection<'a>> {
    let mut result = Vec::new();
    let mut positions = HashMap::new();
    let mut find = |source: &'a VariableName, target: &'a VariableName, result: &mut Vec<_>| {
        *positions.entry((source, target)).or_insert_with(|| {
            result.push(Connection::new(source, target));
            result.len() - 1
        })
    };
    let mut merged = BTreeSet::new();
    for regulation in model.regulations() {
        let position = find(regulation.source(), regulation.target(), &mut result);
        let connection = &mut result[position];
        let old = match regulation.threshold() {
            Some(threshold) => {
                connection.is_explicit = true;
                let level = threshold.value();
                connection.edges.insert(level, regulation.sign())
            }
            None => connection.general.replace(regulation.sign()),
        };
        if let Some(old) = old {
            merged.insert(position);
            if old != regulation.sign() {
                match regulation.threshold() {
                    Some(level) => _ = connection.edges.insert(level.value(), Sign::Unknown),
                    None => connection.general = Some(Sign::Unknown),
                }
            }
        }
    }
    for (position, connection) in result.iter().enumerate() {
        if merged.contains(&position) || (connection.is_explicit && connection.general.is_some()) {
            let message = format!("regulations by `{}` are merged", connection.source);
            log.report("regulations-merged", Some(connection.target), message);
        }
    }

    for variable in model.variables() {
        let mut comparisons = Vec::new();
        for term in variable
            .update_function()
            .into_iter()
            .flat_map(|it| it.terms())
        {
            find_comparisons(term.condition(), &mut comparisons);
        }
        // The first and the last level + 1 of each comparison is the start of an edge.
        let mut needed: BTreeMap<usize, BTreeSet<u32>> = BTreeMap::new();
        for (source, operator, level) in comparisons {
            let maximum = max_levels[source];
            let (first, last) = selected(operator, level, maximum);
            let position = find(source, variable.name(), &mut result);
            let starts = [first, last + 1].into_iter();
            let starts = starts.filter(|it| (1..=maximum.value()).contains(it));
            needed.entry(position).or_default().extend(starts);
        }
        for (position, starts) in needed {
            let connection = &mut result[position];
            let is_new = |level: &u32| !connection.edges.contains_key(level);
            let new: Vec<u32> = starts.into_iter().filter(is_new).collect();
            connection.add(&new, log);
        }
    }
    for connection in &mut result {
        if connection.edges.is_empty() {
            let sign = connection.general.unwrap_or_default();
            connection.edges.insert(1, sign);
        }
    }
    result
}

impl Connection<'_> {
    /// Adds edges that the update function of the target needs.
    fn add(&mut self, starts: &[u32], log: &mut Log) {
        if starts.is_empty() {
            return;
        }
        let source = self.source;
        let sign = self.general.unwrap_or_default();
        self.edges.extend(starts.iter().map(|start| (*start, sign)));
        let is_default = !self.is_explicit && starts == [1];
        self.is_explicit = !is_default;
        let levels: Vec<String> = starts.iter().map(u32::to_string).collect();
        let levels = levels.join(", ");
        if self.general.is_none() {
            let message = format!(
                "the update function depends on `{source}` from the levels {levels} without a \
                 regulation"
            );
            log.report("regulations-added", Some(self.target), message);
        } else if !is_default {
            let message = format!(
                "the regulation by `{source}` gets the thresholds {levels} from the update function"
            );
            log.report("thresholds-changed", Some(self.target), message);
        }
    }
}

type Comparison<'a> = (&'a VariableName, ComparisonOperator, Level);

fn find_comparisons<'a>(condition: &'a Condition, found: &mut Vec<Comparison<'a>>) {
    if let Condition::Comparison {
        variable,
        operator,
        level,
    } = condition
    {
        found.push((variable, *operator, *level));
    }
    for child in condition.children() {
        find_comparisons(child, found);
    }
}

/// The first and the last level for which the comparison holds.
fn selected(operator: ComparisonOperator, level: Level, maximum: Level) -> (u32, u32) {
    let levels = selected_levels(operator, level, maximum);
    levels.expect("such comparisons were removed").into_inner()
}

struct FunctionWriter<'a> {
    /// The edges to the variable, by their source.
    edges: &'a BTreeMap<&'a VariableName, &'a Connection<'a>>,
    max_levels: &'a HashMap<VariableName, Level>,
}

impl FunctionWriter<'_> {
    /// Adds the update function to a variable. An error has a code and a message.
    fn write(
        &self,
        function: &UpdateFunction,
        variable: &mut format::Variable,
        expansion: &mut Expansion,
    ) -> Result<(), (&'static str, String)> {
        let error = |message| ("function-not-expressible", message);
        let constant = match function.terms() {
            [] => Some(Level::ZERO),
            [term] if *term.condition() == Condition::True => Some(term.level()),
            _ => None,
        };
        if let Some(level) = constant {
            let source = self.edges.keys().next();
            match source.filter(|_| level > Level::ZERO) {
                None => variable.set_base_level(Some(level.value())),
                Some(source) => {
                    let always = format!("{source} | !{source}");
                    let term = ExpressionTerm::new(level.value(), [always]);
                    variable.set_expression_terms([term.expect("the expression is valid")]);
                }
            }
            return Ok(());
        }

        let size = function.terms().iter().map(|it| it.condition().size());
        if self.prefers_parameters(size.sum()) {
            let connections: Vec<_> = self.edges.values().copied().collect();
            let mut parameters = Vec::new();
            find_parameters(function.terms(), &connections, &mut vec![], &mut parameters);
            let is_base = |it: &Parameter| it.interactions().is_empty();
            let base = parameters
                .iter()
                .find(|it| is_base(it))
                .map(Parameter::level);
            variable.set_base_level(base);
            variable.set_parameters(parameters.into_iter().filter(|it| !is_base(it)));
            return Ok(());
        }

        let syntax = Syntax {
            not: "!",
            and: "&",
            or: "|",
            constant: |_| unreachable!("constants were removed"),
            function_name: &|_| None,
        };
        let write_comparison =
            |source: &VariableName, operator, level| self.write_comparison(source, operator, level);
        let mut terms = Vec::new();
        for group in function.terms().chunk_by(|a, b| a.level() == b.level()) {
            let mut expressions = Vec::new();
            for term in group {
                // A comparison can refer to all edges from its variable.
                let mut sources = Vec::new();
                term.condition().find_variables(&mut sources);
                let size = sources.iter().map(|it| self.edges[it].edges.len());
                if expansion.reserve(size.sum()).is_err() {
                    let message = "the update function needs too many references to edges";
                    return Err((TooLarge::CODE, message.to_owned()));
                }
                let expression = syntax.write_condition(term.condition(), &write_comparison);
                let expression = expression.map_err(|it| error(it.message()))?;
                expressions.push(dialect().print_expression(&expression));
            }
            let term = ExpressionTerm::new(group[0].level().value(), expressions);
            terms.push(term.map_err(|it| error(it.to_string()))?);
        }
        variable.set_expression_terms(terms);
        Ok(())
    }

    /// GINsim translates expressions to parameters when it reads a file. This can take hours when
    /// the expression is long, so a long one is only written when there would be more parameters.
    fn prefers_parameters(&self, size: usize) -> bool {
        let mut count = 1usize;
        for connection in self.edges.values() {
            count = count.saturating_mul(connection.edges.len() + 1);
        }
        size > LARGE_FUNCTION && count <= size
    }

    fn write_comparison(
        &self,
        source: &VariableName,
        operator: ComparisonOperator,
        level: Level,
    ) -> Expression {
        let maximum = self.max_levels[source];
        let (first, last) = selected(operator, level, maximum);
        let edges = &self.edges[source].edges;
        // No edge begins inside of the range of levels that the comparison accepts or rejects, so
        // the edges are either active only at accepted levels, or never.
        let is_all = |start: u32| edges.range(..start).next().is_none();
        let reference = |start: u32, end: u32| {
            if end == maximum.value() && is_all(start) {
                return Expression::identifier(source.as_str(), no_span());
            }
            let starts = edges.range(start..=end);
            let edges = starts
                .map(|(start, _)| Expression::identifier(format!("{source}:{start}"), no_span()));
            Expression::nary("|", edges).expect("there is an edge for the first level")
        };
        if first == 0 {
            Expression::prefix("!", reference(last + 1, maximum.value()))
        } else {
            reference(first, last)
        }
    }
}

/// Adds a parameter for every combination of active edges that selects a level above 0. The edges in
/// `active` were already chosen, and the terms were simplified for this choice.
fn find_parameters(
    terms: &[Term],
    connections: &[&Connection<'_>],
    active: &mut Vec<String>,
    result: &mut Vec<Parameter>,
) {
    let Some((connection, others)) = connections.split_first() else {
        let parameter = Parameter::new(terms[0].level().value(), active.iter().cloned());
        result.push(parameter.expect("the identifiers have no spaces"));
        return;
    };
    let edges = connection.edges.keys().enumerate();
    let edges = edges.map(|(index, start)| (*start, Some(connection.edge_id(index))));
    // No edge is active at the levels below the first one.
    let inactive = (!connection.edges.contains_key(&0)).then_some((0, None));
    for (start, id) in inactive.into_iter().chain(edges) {
        // The conditions do not change their value inside of the range of an edge.
        let choose = |variable: &VariableName, operator: ComparisonOperator, level| {
            if variable != connection.source {
                Condition::comparison(variable.clone(), operator, level)
            } else if operator.holds(Level::new(start), level) {
                Condition::True
            } else {
                Condition::False
            }
        };
        let terms = terms
            .iter()
            .map(|term| Term::new(term.level(), term.condition().map_comparisons(&choose)));
        let terms: Vec<_> = terms
            .filter(|it| *it.condition() != Condition::False)
            .collect();
        if !terms.is_empty() {
            let count = active.len();
            active.extend(id);
            find_parameters(&terms, others, active, result);
            active.truncate(count);
        }
    }
}
