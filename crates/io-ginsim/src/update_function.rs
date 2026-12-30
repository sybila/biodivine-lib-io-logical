use crate::edge::Edge;
use crate::expression::{self, split_reference};
use crate::model::{GinsimModel, quote};
use crate::variable::Variable;
use biodivine_lib_io_core::{
    Associativity, Diagnostic, Dialect, Expression, NumberSpec, Operator, ParseError, Position,
    Severity, Span, TextInput,
};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::{self, Display};
use std::sync::LazyLock;

/// The condition of each parameter mentions every regulator of the variable, so a small file can have
/// huge conditions. This limits the length of all these identifiers together.
const MAX_PARAMETER_BYTES: usize = 10_000_000;

/// The update function of a variable, as a list of levels with conditions.
///
/// The value of the function is the level of the first term whose condition holds, and 0 when there
/// is none. The terms are ordered from the highest level to the lowest one.
///
/// The function is computed by [`GinsimModel::update_function`]. Its conditions do not depend on
/// the edges of the model.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct UpdateFunction {
    terms: Vec<UpdateTerm>,
}

impl UpdateFunction {
    /// The terms, from the highest level to the lowest one.
    pub fn terms(&self) -> &[UpdateTerm] {
        &self.terms
    }

    /// Computes the value of the function in the state where `level_of` gives the level of each
    /// variable.
    pub fn evaluate(&self, level_of: impl Fn(&str) -> u32) -> u32 {
        let mut terms = self.terms.iter();
        let term = terms.find(|term| holds(&term.condition, &level_of));
        term.map_or(0, |term| term.level)
    }
}

/// A level of an [`UpdateFunction`] and its condition.
///
/// It is printed as the level and the condition, for example `1: A >= 1 & !(B >= 2)`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct UpdateTerm {
    level: u32,
    condition: Expression,
}

impl UpdateTerm {
    /// The level that the variable gets. It can be higher than [`Variable::max_level`] when the
    /// file is wrong.
    pub fn level(&self) -> u32 {
        self.level
    }

    /// The condition. It has only these parts:
    ///
    /// - comparisons of a variable with a level: an [`Expression::Infix`] with the operator `>=`,
    ///   `<=` or `=`, an [`Expression::Identifier`] on the left, and an [`Expression::Literal`]
    ///   on the right;
    /// - the constants true and false: an [`Expression::Literal`] with the text `1` or `0`;
    /// - the operators `&` and `|` ([`Expression::Nary`]) and `!` ([`Expression::Prefix`]).
    pub fn condition(&self) -> &Expression {
        &self.condition
    }
}

static CONDITIONS: LazyLock<Dialect> = LazyLock::new(|| {
    let comparison = |symbol| Operator::binary(symbol, 3, Associativity::NonAssociative);
    Dialect::builder()
        .with_operator(Operator::nary("|", 1))
        .with_operator(Operator::nary("&", 2))
        .with_operator(comparison(">="))
        .with_operator(comparison("<="))
        .with_operator(comparison("="))
        .with_operator(Operator::prefix("!", 4))
        .with_numbers(NumberSpec::Integer)
        .build()
        .expect("the dialect is valid")
});

impl Display for UpdateTerm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let condition = CONDITIONS.print_expression(&self.condition);
        write!(f, "{}: {condition}", self.level)
    }
}

fn holds(condition: &Expression, level_of: &impl Fn(&str) -> u32) -> bool {
    match condition {
        Expression::Literal { text, .. } => text == "1",
        Expression::Prefix { operand, .. } => !holds(operand, level_of),
        Expression::Nary { operator, .. } if operator == "&" => {
            condition.children().all(|child| holds(child, level_of))
        }
        Expression::Nary { .. } => condition.children().any(|child| holds(child, level_of)),
        Expression::Infix {
            left,
            operator,
            right,
        } => {
            let (Expression::Identifier { name, .. }, Expression::Literal { text, .. }) =
                (&**left, &**right)
            else {
                unreachable!("comparisons have a variable on the left and a level on the right")
            };
            let level: u32 = text.parse().expect("the literal is a level");
            match operator.as_str() {
                ">=" => level_of(name) >= level,
                "<=" => level_of(name) <= level,
                _ => level_of(name) == level,
            }
        }
        _ => unreachable!("conditions have no other parts"),
    }
}

/// Collects the edges to each variable.
pub(crate) fn incoming_edges(model: &GinsimModel) -> HashMap<&str, Vec<&Edge>> {
    let mut incoming: HashMap<&str, Vec<&Edge>> = HashMap::new();
    for edge in model.edges() {
        incoming.entry(edge.target()).or_default().push(edge);
    }
    incoming
}

/// Computes the update function of `variable`, which has the given incoming edges.
pub(crate) fn update_function(
    model: &GinsimModel,
    variable: &Variable,
    incoming: &[&Edge],
) -> Result<Option<UpdateFunction>, ParseError> {
    let mut reader = Reader::new(model, variable, incoming);
    let mut terms = Vec::new();
    for term in variable.expression_terms() {
        let expressions = term.expressions().iter();
        let conditions: Vec<_> = expressions
            .filter_map(|text| reader.read_expression(text))
            .collect();
        terms.push((term.level(), any(conditions)));
    }
    reader.read_parameters(&mut terms);

    // Deeper expressions are not expected by code that uses conditions.
    let is_too_deep = |condition: &Expression| condition.depth() > Expression::MAX_DEPTH;
    if terms.iter().any(|(_, condition)| is_too_deep(condition)) {
        reader.error("expression-too-deep", "a condition is too deep".to_owned());
    }
    if let Some(error) = ParseError::new(reader.problems) {
        return Err(error);
    }
    if terms.is_empty() {
        return Ok(None);
    }
    // The sort is stable, so terms with the same level keep their order.
    terms.sort_by_key(|(level, _)| std::cmp::Reverse(*level));
    let terms = terms
        .into_iter()
        .map(|(level, condition)| UpdateTerm { level, condition })
        .collect();
    Ok(Some(UpdateFunction { terms }))
}

/// The levels of a regulator between the start of an edge and the start of the next one. An edge with
/// a list of effects has a range for each of them.
struct Range<'a> {
    source: &'a str,
    start: u32,
    /// The last range does not have an end.
    end: Option<u32>,
}

impl Range<'_> {
    /// The condition that the level is in the range.
    fn is_active(&self, span: Span) -> Expression {
        if self.end == Some(self.start) {
            return compare(self.source, "=", self.start, span);
        }
        let start = compare(self.source, ">=", self.start, span);
        let end = self.end.map(|end| compare(self.source, "<=", end, span));
        all([Some(start), end].into_iter().flatten())
    }
}

/// What is known about the ranges that a text can refer to.
#[derive(Clone, Copy)]
enum Found {
    /// The index of the only range.
    One(usize),
    Many,
}

type Lookup<K> = HashMap<K, Found>;

struct Reader<'a> {
    model: &'a GinsimModel,
    variable: &'a Variable,
    ranges: Vec<Range<'a>>,
    by_id: Lookup<&'a str>,
    by_source: Lookup<&'a str>,
    by_level: Lookup<(&'a str, u32)>,
    /// The lowest level at which each regulator has an effect.
    thresholds: BTreeMap<&'a str, u32>,
    problems: Vec<Diagnostic>,
}

impl<'a> Reader<'a> {
    fn new(model: &'a GinsimModel, variable: &'a Variable, incoming: &[&'a Edge]) -> Self {
        let mut ranges = Vec::new();
        let mut by_id = Lookup::new();
        let mut by_source = Lookup::new();
        let mut by_level = Lookup::new();
        let mut starts: HashMap<&str, BTreeSet<u32>> = HashMap::new();
        for edge in incoming {
            let source = edge.source();
            for start in edge.active_from() {
                let index = ranges.len();
                if let Some(id) = edge.id() {
                    add(&mut by_id, id, index);
                }
                add(&mut by_source, source, index);
                add(&mut by_level, (source, start), index);
                starts.entry(source).or_default().insert(start);
                let end = None;
                ranges.push(Range { source, start, end });
            }
        }
        for range in &mut ranges {
            let mut later = starts[range.source].range(range.start..).skip(1);
            range.end = later.next().map(|next| next - 1);
        }
        let mut thresholds = BTreeMap::new();
        for range in &ranges {
            let lowest = thresholds.entry(range.source).or_insert(range.start);
            *lowest = range.start.min(*lowest);
        }
        Self {
            model,
            variable,
            ranges,
            by_id,
            by_source,
            by_level,
            thresholds,
            problems: Vec::new(),
        }
    }

    /// Adds an error that is not at a position in an expression.
    fn error(&mut self, code: &str, message: String) {
        self.error_at(code, Span::new(0, 0), Position::new(1, 1), message);
    }

    fn error_at(&mut self, code: &str, span: Span, position: Position, message: String) {
        let message = format!("in the variable {}: {message}", quote(self.variable.id()));
        let problem = Diagnostic::new(code, Severity::Error, span, position, message);
        self.problems.push(problem);
    }

    /// Reads an expression of the file as a condition.
    fn read_expression(&mut self, text: &str) -> Option<Expression> {
        let input = TextInput::new(text);
        match expression::parse(&input) {
            Ok(expression) => self.resolve(expression, &input),
            Err(error) => {
                for problem in error.diagnostics() {
                    let message = format!("{} (in {})", problem.message(), quote(text));
                    self.error_at(problem.code(), problem.span(), problem.position(), message);
                }
                None
            }
        }
    }

    /// Replaces the references in an expression by comparisons.
    fn resolve(&mut self, expression: Expression, input: &TextInput) -> Option<Expression> {
        match expression {
            Expression::Identifier { name, span } => match self.resolve_reference(&name, span) {
                Ok(condition) => Some(condition),
                Err((code, message)) => {
                    let message = format!("{message} (in {})", quote(input.text()));
                    self.error_at(code, span, input.position(span.start()), message);
                    None
                }
            },
            Expression::Prefix { operator, operand } => {
                Some(Expression::prefix(operator, self.resolve(*operand, input)?))
            }
            Expression::Nary { operator, operands } => {
                let operands: Vec<_> = operands
                    .into_iter()
                    .filter_map(|operand| self.resolve(operand, input))
                    .collect();
                Expression::nary(operator, operands)
            }
            _ => unreachable!("the dialect has no other expressions"),
        }
    }

    /// Returns the condition for a reference, or the code and the message of a problem.
    fn resolve_reference(
        &self,
        name: &str,
        span: Span,
    ) -> Result<Expression, (&'static str, String)> {
        let (source, level) = split_reference(name).expect("the parser checks the references");
        if self.model.find_variable(source).is_none() {
            let message = format!("the model has no variable `{source}`");
            return Err(("unknown-variable", message));
        }
        let Some(level) = level else {
            let threshold = self.thresholds.get(source);
            let threshold = threshold.ok_or_else(|| self.unknown_edge(name))?;
            return Ok(compare(source, ">=", *threshold, span));
        };
        match self.by_level.get(&(source, level)) {
            Some(Found::One(index)) => Ok(self.ranges[*index].is_active(span)),
            None => Err(self.unknown_edge(name)),
            Some(Found::Many) => {
                let message = format!("`{name}` refers to more than one edge");
                Err(("ambiguous-reference", message))
            }
        }
    }

    fn unknown_edge(&self, name: &str) -> (&'static str, String) {
        let message = format!("`{name}` does not refer to an edge to the variable");
        ("unknown-edge", message)
    }

    /// Adds the terms for the parameters and the base level, which is a parameter without interactions.
    fn read_parameters(&mut self, terms: &mut Vec<(u32, Expression)>) {
        let base = self.variable.base_level().map(|level| (level, Vec::new()));
        let parameters = self.variable.parameters();
        let parameters = parameters.map(|it| (it.level(), it.interactions().to_vec()));
        let parameters: Vec<_> = parameters.chain(base).collect();
        let sources: usize = self.thresholds.keys().map(|source| source.len()).sum();
        if parameters.len().saturating_mul(sources) > MAX_PARAMETER_BYTES {
            let (count, regulators) = (parameters.len(), self.thresholds.len());
            let message = format!(
                "the conditions of {count} parameters for {regulators} regulators are too large"
            );
            return self.error("too-many-parameters", message);
        }
        for (level, interactions) in parameters {
            if let Some(condition) = self.read_parameter(&interactions) {
                terms.push((level, condition));
            }
        }
    }

    fn read_parameter(&mut self, interactions: &[String]) -> Option<Expression> {
        let mut conditions = Vec::new();
        let mut active = HashSet::new();
        for interaction in interactions {
            match self.find_interaction(interaction) {
                Some(Found::One(index)) => {
                    let range = &self.ranges[index];
                    active.insert(range.source);
                    conditions.push(range.is_active(Span::new(0, 0)));
                }
                Some(Found::Many) => {
                    let message = format!("`{interaction}` refers to more than one edge");
                    self.error("ambiguous-reference", message);
                    return None;
                }
                None => {
                    let (code, message) = self.unknown_edge(interaction);
                    self.error(code, message);
                    return None;
                }
            }
        }
        // The edges of one regulator exclude each other, so only the other regulators are left.
        for (source, threshold) in &self.thresholds {
            if !active.contains(source) {
                conditions.push(match threshold.checked_sub(1) {
                    Some(level) => compare(source, "<=", level, Span::new(0, 0)),
                    None => any([]),
                });
            }
        }
        Some(all(conditions))
    }

    /// An interaction is the identifier of an edge, `source:target`, or `source:target:level`.
    fn find_interaction(&self, interaction: &str) -> Option<Found> {
        if let Some(found) = self.by_id.get(interaction) {
            return Some(*found);
        }
        let (start, end) = interaction.rsplit_once(':')?;
        let target = self.variable.id();
        if end == target {
            return self.by_source.get(start).copied();
        }
        let (source, _) = start.rsplit_once(':').filter(|(_, it)| *it == target)?;
        self.by_level.get(&(source, end.parse().ok()?)).copied()
    }
}

fn add<K: std::hash::Hash + Eq>(lookup: &mut Lookup<K>, key: K, index: usize) {
    let found = lookup.entry(key).or_insert(Found::One(index));
    if !matches!(found, Found::One(first) if *first == index) {
        *found = Found::Many;
    }
}

fn compare(variable: &str, operator: &str, level: u32, span: Span) -> Expression {
    let variable = Expression::identifier(variable, span);
    Expression::infix(
        variable,
        operator,
        Expression::literal(level.to_string(), span),
    )
}

fn all(conditions: impl IntoIterator<Item = Expression>) -> Expression {
    let constant = || Expression::literal("1", Span::new(0, 0));
    Expression::nary("&", conditions).unwrap_or_else(constant)
}

fn any(conditions: impl IntoIterator<Item = Expression>) -> Expression {
    let constant = || Expression::literal("0", Span::new(0, 0));
    Expression::nary("|", conditions).unwrap_or_else(constant)
}
