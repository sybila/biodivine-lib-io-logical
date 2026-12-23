use crate::edge::Edge;
use crate::expression::{self, split_reference};
use crate::model::{GinsimModel, quote};
use crate::variable::{Parameter, Variable};
use biodivine_lib_io_core::{
    Associativity, Diagnostic, Dialect, Expression, NumberSpec, Operator, ParseError, Position,
    Severity, Span, TextInput,
};
use std::collections::{HashMap, HashSet};
use std::fmt::{self, Display};
use std::sync::LazyLock;

/// The condition of each parameter mentions the source of every edge to the variable, so a small file
/// can have huge conditions. This limits the length of all these identifiers together.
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
/// It is printed as the level and the condition, for example `1: A >= 1 & !(B == 2)`.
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
    ///   `<=` or `==`, an [`Expression::Identifier`] on the left, and an [`Expression::Literal`]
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
        .with_operator(comparison("=="))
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

/// What is known about the edges that a text can refer to.
#[derive(Clone, Copy)]
enum Found {
    /// The index of the only edge.
    One(usize),
    Many,
}

type Lookup<K> = HashMap<K, Found>;

struct Reader<'a> {
    model: &'a GinsimModel,
    variable: &'a Variable,
    incoming: &'a [&'a Edge],
    by_id: Lookup<&'a str>,
    by_source: Lookup<&'a str>,
    /// Only has the edges with an explicit lowest level.
    by_level: Lookup<(&'a str, u32)>,
    /// The lowest level at which each regulator has an effect.
    thresholds: HashMap<&'a str, u32>,
    problems: Vec<Diagnostic>,
}

impl<'a> Reader<'a> {
    fn new(model: &'a GinsimModel, variable: &'a Variable, incoming: &'a [&'a Edge]) -> Self {
        let mut by_id = Lookup::new();
        let mut by_source = Lookup::new();
        let mut by_level = Lookup::new();
        let mut thresholds = HashMap::new();
        for (index, edge) in incoming.iter().enumerate() {
            let source = edge.source();
            if let Some(id) = edge.id() {
                add(&mut by_id, id, index);
            }
            add(&mut by_source, source, index);
            if let Some(level) = edge.min_level() {
                add(&mut by_level, (source, level), index);
            }
            let first_effect = || edge.effects().map(|(level, _)| level).min();
            let threshold = edge.min_level().or_else(first_effect).unwrap_or(1);
            let lowest = thresholds.entry(source).or_insert(threshold);
            *lowest = threshold.min(*lowest);
        }
        Self {
            model,
            variable,
            incoming,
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
            let threshold = self.thresholds.get(source).copied().unwrap_or(1);
            return Ok(compare(source, ">=", threshold, span));
        };
        match self.by_level.get(&(source, level)) {
            Some(Found::One(index)) => Ok(is_active(self.incoming[*index], span)),
            None => Ok(compare(source, "==", level, span)),
            Some(Found::Many) => {
                let message = format!("`{name}` refers to more than one edge");
                Err(("ambiguous-reference", message))
            }
        }
    }

    /// Adds the terms for the parameters and the base level.
    fn read_parameters(&mut self, terms: &mut Vec<(u32, Expression)>) {
        let count = self.variable.parameters().count();
        let sources: usize = self.incoming.iter().map(|edge| edge.source().len()).sum();
        if count.saturating_mul(sources) > MAX_PARAMETER_BYTES {
            let edges = self.incoming.len();
            let message = format!(
                "the conditions of {count} parameters for {edges} edges to the variable are too \
                 large"
            );
            return self.error("too-many-parameters", message);
        }
        for parameter in self.variable.parameters() {
            if let Some(condition) = self.read_parameter(&parameter) {
                terms.push((parameter.level(), condition));
            }
        }
        if let Some(level) = self.variable.base_level() {
            let edges = self.incoming.iter();
            terms.push((level, all(edges.map(|edge| is_inactive(edge)))));
        }
    }

    fn read_parameter(&mut self, parameter: &Parameter) -> Option<Expression> {
        let span = Span::new(0, 0);
        let mut conditions = Vec::new();
        let mut active_edges = HashSet::new();
        // A level of a variable decides about all edges from it.
        let mut fixed_sources = HashSet::new();
        for interaction in parameter.interactions() {
            let interaction = interaction.as_str();
            let found = self.by_id.get(interaction);
            let found = found.or_else(|| {
                let (source, target) = interaction.rsplit_once(':')?;
                let edges = self.by_source.get(source)?;
                (target == self.variable.id()).then_some(edges)
            });
            match found {
                Some(Found::One(index)) => {
                    active_edges.insert(*index);
                    conditions.push(is_active(self.incoming[*index], span));
                }
                Some(Found::Many) => {
                    let message = format!("`{interaction}` refers to more than one edge");
                    self.error("ambiguous-reference", message);
                    return None;
                }
                None => {
                    let Some((source, level)) = self.level_of_source(interaction) else {
                        let message = format!("`{interaction}` is not an edge to the variable");
                        self.error("unknown-edge", message);
                        return None;
                    };
                    fixed_sources.insert(source);
                    conditions.push(compare(source, "==", level, span));
                }
            }
        }
        for (index, edge) in self.incoming.iter().enumerate() {
            if !active_edges.contains(&index) && !fixed_sources.contains(edge.source()) {
                conditions.push(is_inactive(edge));
            }
        }
        Some(all(conditions))
    }

    /// Reads an interaction of the form `source:target:level`.
    fn level_of_source<'b>(&self, interaction: &'b str) -> Option<(&'b str, u32)> {
        let (edge, level) = interaction.rsplit_once(':')?;
        let (source, target) = edge.rsplit_once(':')?;
        let is_valid = target == self.variable.id() && self.model.find_variable(source).is_some();
        is_valid.then_some((source, level.parse().ok()?))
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

/// The condition that the edge is active.
fn is_active(edge: &Edge, span: Span) -> Expression {
    let min = compare(edge.source(), ">=", edge.min_level().unwrap_or(1), span);
    let max = edge.max_level();
    let max = max.map(|level| compare(edge.source(), "<=", level, span));
    all([Some(min), max].into_iter().flatten())
}

/// The condition that the edge is not active.
fn is_inactive(edge: &Edge) -> Expression {
    let span = Span::new(0, 0);
    let below = edge.min_level().unwrap_or(1).checked_sub(1);
    let below = below.map(|level| compare(edge.source(), "<=", level, span));
    let above = edge.max_level().and_then(|level| level.checked_add(1));
    let above = above.map(|level| compare(edge.source(), ">=", level, span));
    any([below, above].into_iter().flatten())
}
