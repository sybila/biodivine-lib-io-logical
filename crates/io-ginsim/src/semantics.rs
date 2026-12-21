//! The semantics of the rules: the update function of a variable, read from the two encodings the
//! format has.
//!
//! A GINsim model describes the update behaviour of each variable in one or both of the encodings
//! the format carries: **expression rules** (the `<value>` elements of the variable, each holding
//! the Boolean or multi-valued expression of one level) and **parameter entries** (the
//! `<parameter>` elements, each naming the incoming edges whose presence selects a level). This
//! module reads both into [`UpdateFunction`]s — ordered terms over conditions on levels and
//! Boolean structure, and a default level — and [`GinsimModel::update_function`] combines them by
//! the rule the format's own behaviour establishes.
//!
//! # The meaning of a reference (the edge semantics)
//!
//! The central rule of the format: **a level written after a colon refers to an edge, not to a
//! threshold.** `A:1` does not mean `A >= 1`; it names an edge from `A` and holds only between
//! that edge's `minvalue` and `maxvalue`. A reference resolves against the edges that go from its
//! source to the variable whose rule it sits in:
//!
//! - `X:k` names the edge from `X` to the variable whose `minvalue` is exactly `k` — but only an
//!   edge that carries an *explicit* `minvalue` attribute names an edge; the format default (1)
//!   does not. The reference holds when the level of `X` is between the edge's `minvalue` and its
//!   `maxvalue` (unbounded above when the edge carries no `maxvalue`). When no edge from `X` to
//!   the variable carries an explicit `minvalue` of `k`, the reference is a *level reference*: it
//!   holds exactly when `X` is at level `k`.
//! - `X` without a colon holds when the level of `X` is at least the lowest level at which `X`
//!   regulates the variable (the smallest `minvalue` among the edges from `X` to it, 1 when `X`
//!   has no edge to it).
//!
//! The full semantics — with the evidence from the models of the reference corpus, the rule for a
//! variable that carries both encodings, and the translation of these conditions into the common
//! model vocabulary — is `docs/ginsim-semantics.md` of this crate.
//!
//! # Diagnostic codes
//!
//! The functions of this module fail with a [`ParseError`] holding every diagnostic they met:
//!
//! - `unknown-variable` — a reference names a variable the graph does not define;
//! - `ambiguous-edge-reference` — a reference matches more than one edge, or an interaction of a
//!   parameter entry matches more than one edge; the edge it names is not determined;
//! - `invalid-reference` — a reference is malformed: a colon with no level, or a level that does
//!   not fit in 32 bits;
//! - `unexpected-constant` — an expression holds a number; the expressions of the format have no
//!   constants;
//! - `unresolvable-interaction` — an interaction of a parameter entry matches neither an edge id
//!   nor a pair of variables the graph holds;
//! - `no-update-rule` — the variable carries neither expression rules, parameter entries nor a
//!   base value, so it has no update function to read.
//!
//! # Example
//!
//! ```
//! use std::collections::BTreeMap;
//! use biodivine_lib_io_ginsim::GinsimModel;
//!
//! // A two-node archive: `B` is regulated by `A` at two levels (the edges `A:B:1` acting
//! // exactly at level 1 and `A:B:2` at level 2 and more), and `B`'s rule refers to the edges.
//! let ginml = r#"<?xml version="1.0" encoding="UTF-8"?>
//! <!DOCTYPE gxl SYSTEM "http://ginsim.org/GINML_2_2.dtd">
//! <gxl xmlns:xlink="http://www.w3.org/1999/xlink">
//!   <graph id="m" class="regulatory" nodeorder="A B">
//!     <node id="A" maxvalue="2"><nodevisualsetting x="0" y="0" style=""/></node>
//!     <node id="B" maxvalue="1">
//!       <value val="1"><exp str="A:1 | A:2"/></value>
//!       <nodevisualsetting x="10" y="20" style=""/>
//!     </node>
//!     <edge id="A:B:1" from="A" to="B" minvalue="1" maxvalue="1" sign="positive">
//!       <edgevisualsetting points="0,0" style=""/>
//!     </edge>
//!     <edge id="A:B:2" from="A" to="B" minvalue="2" sign="positive">
//!       <edgevisualsetting points="0,0" style=""/>
//!     </edge>
//!   </graph>
//! </gxl>"#;
//! let mut archive = std::io::Cursor::new(Vec::new());
//! {
//!     use zip::ZipWriter;
//!     use zip::write::SimpleFileOptions;
//!     let mut writer = ZipWriter::new(&mut archive);
//!     writer
//!         .start_file("GINsim-data/regulatoryGraph.ginml", SimpleFileOptions::default())
//!         .unwrap();
//!     std::io::Write::write_all(&mut writer, ginml.as_bytes()).unwrap();
//!     writer.finish().unwrap();
//! }
//! let model = GinsimModel::read_bytes(archive.into_inner().as_slice())
//!     .expect("the archive holds a model")
//!     .into_value();
//!
//! let function = model.update_function("B").expect("`B` has a rule");
//! let mut state = BTreeMap::new();
//! state.insert("A".to_string(), 1u32);
//! // `A:1` holds at level 1 (the edge acts exactly at 1) and `A:2` does not:
//! assert_eq!(function.select(&state), 1);
//! state.insert("A".to_string(), 2u32);
//! // at level 2 the first edge no longer acts, the second does — the level is still selected:
//! assert_eq!(function.select(&state), 1);
//! state.insert("A".to_string(), 0u32);
//! // at level 0 neither edge acts:
//! assert_eq!(function.select(&state), 0);
//! ```

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::hash::Hash;

use biodivine_lib_io_core::{
    Associativity, CallSpec, CharClass, Diagnostic, Dialect, Expression, IdentifierSpec,
    NumberSpec, Operator, ParseError, Position, Severity, Span, parse_expression,
};

use crate::types::{Edge, ExpressionTerm, GinmlGraph, ParameterEntry, Variable};

/// The comparison operators of a condition: the level of a variable against a fixed level.
///
/// The set is closed by what the semantics of the format can express: an edge acts between its
/// `minvalue` and `maxvalue` (a range), a level reference names one level, and the inactive side
/// of an edge is a range again. The variant names follow the common vocabulary of the workspace.
///
/// ```
/// use biodivine_lib_io_ginsim::ComparisonOperator;
///
/// assert_eq!(ComparisonOperator::GreaterOrEqual.symbol(), ">=");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ComparisonOperator {
    /// `variable >= level`
    GreaterOrEqual,
    /// `variable <= level`
    LessOrEqual,
    /// `variable == level`
    Equal,
}

impl ComparisonOperator {
    /// The operator's symbol, as it is conventionally written.
    pub const fn symbol(self) -> &'static str {
        match self {
            Self::GreaterOrEqual => ">=",
            Self::LessOrEqual => "<=",
            Self::Equal => "==",
        }
    }
}

/// A Boolean condition over the levels of the variables of a model.
///
/// A condition answers, for one state of the model, whether it is true. It is built from:
///
/// - [`Condition::True`] and [`Condition::False`], the two constants;
/// - [`Condition::Comparison`], which compares the level of one variable with a fixed level;
/// - [`Condition::And`], [`Condition::Or`] and [`Condition::Not`], the Boolean structure.
///
/// A condition names variables by their identifier in the model; the name need not exist in the
/// model that holds the condition — finding names that no variable defines is a validation step
/// of its own.
///
/// # Deep conditions are safe
///
/// An expression can chain a hundred thousand operators, and no code path here relies on the call
/// stack for it: `Drop`, `Clone`, `PartialEq`, `Hash`, `Debug` and [`evaluate`](Self::evaluate)
/// all walk the tree over explicit stacks, exactly like the expression trees of the shared
/// parser.
///
/// ```
/// use std::collections::BTreeMap;
/// use biodivine_lib_io_ginsim::{ComparisonOperator, Condition};
///
/// let condition = Condition::And(vec![
///     Condition::Comparison {
///         variable: "a".to_string(),
///         operator: ComparisonOperator::GreaterOrEqual,
///         level: 1,
///     },
///     Condition::Comparison {
///         variable: "b".to_string(),
///         operator: ComparisonOperator::Equal,
///         level: 0,
///     },
/// ]);
/// let mut state = BTreeMap::new();
/// state.insert("a".to_string(), 2u32);
/// state.insert("b".to_string(), 0u32);
/// assert!(condition.evaluate(&state));
/// ```
pub enum Condition {
    /// The condition that is always true.
    True,
    /// The condition that is always false.
    False,
    /// The level of `variable`, compared with `level` by `operator`.
    Comparison {
        /// The variable whose level is compared, by its identifier in the model.
        variable: String,
        /// How the level is compared.
        operator: ComparisonOperator,
        /// The level it is compared with.
        level: u32,
    },
    /// True when every condition in the list is true.
    And(Vec<Condition>),
    /// True when at least one condition in the list is true.
    Or(Vec<Condition>),
    /// True when the condition is false.
    Not(Box<Condition>),
}

impl Condition {
    /// The conjunction of the conditions; the constant [`Condition::True`] when the list is
    /// empty, and the single condition itself when the list has one element.
    ///
    /// ```
    /// use biodivine_lib_io_ginsim::Condition;
    ///
    /// assert!(matches!(Condition::and(vec![]), Condition::True));
    /// let one = Condition::and(vec![Condition::True]);
    /// assert!(matches!(one, Condition::True));
    /// ```
    pub fn and(conditions: Vec<Condition>) -> Self {
        match conditions.len() {
            0 => Condition::True,
            1 => conditions
                .into_iter()
                .next()
                .expect("the list has one element"),
            _ => Condition::And(conditions),
        }
    }

    /// The disjunction of the conditions; the constant [`Condition::False`] when the list is
    /// empty, and the single condition itself when the list has one element.
    ///
    /// ```
    /// use biodivine_lib_io_ginsim::Condition;
    ///
    /// assert!(matches!(Condition::or(vec![]), Condition::False));
    /// let one = Condition::or(vec![Condition::True]);
    /// assert!(matches!(one, Condition::True));
    /// ```
    pub fn or(conditions: Vec<Condition>) -> Self {
        match conditions.len() {
            0 => Condition::False,
            1 => conditions
                .into_iter()
                .next()
                .expect("the list has one element"),
            _ => Condition::Or(conditions),
        }
    }

    /// Whether the condition is true in a state: a map from a variable identifier to its level.
    ///
    /// A comparison of a variable the state does not give a level to is false; the Boolean
    /// structure follows. The walk is iterative, so a chain of a hundred thousand operators is as
    /// safe as a short one.
    ///
    /// ```
    /// use std::collections::BTreeMap;
    /// use biodivine_lib_io_ginsim::{ComparisonOperator, Condition};
    ///
    /// let condition = Condition::Comparison {
    ///     variable: "a".to_string(),
    ///     operator: ComparisonOperator::GreaterOrEqual,
    ///     level: 1,
    /// };
    /// let mut state = BTreeMap::new();
    /// assert!(!condition.evaluate(&state));
    /// state.insert("a".to_string(), 1u32);
    /// assert!(condition.evaluate(&state));
    /// ```
    pub fn evaluate(&self, state: &BTreeMap<String, u32>) -> bool {
        // One unit of work: evaluate a node, or combine the `count` values its children left on
        // the value stack.
        enum Task<'a> {
            Node(&'a Condition),
            Not,
            And(usize),
            Or(usize),
        }
        let mut stack: Vec<Task<'_>> = vec![Task::Node(self)];
        let mut values: Vec<bool> = Vec::new();
        while let Some(task) = stack.pop() {
            match task {
                Task::Node(condition) => match condition {
                    Condition::True => values.push(true),
                    Condition::False => values.push(false),
                    Condition::Comparison {
                        variable,
                        operator,
                        level,
                    } => values.push(match state.get(variable) {
                        None => false,
                        Some(value) => match operator {
                            ComparisonOperator::GreaterOrEqual => value >= level,
                            ComparisonOperator::LessOrEqual => value <= level,
                            ComparisonOperator::Equal => value == level,
                        },
                    }),
                    Condition::Not(inner) => {
                        stack.push(Task::Not);
                        stack.push(Task::Node(inner));
                    }
                    Condition::And(children) => {
                        stack.push(Task::And(children.len()));
                        for child in children.iter().rev() {
                            stack.push(Task::Node(child));
                        }
                    }
                    Condition::Or(children) => {
                        stack.push(Task::Or(children.len()));
                        for child in children.iter().rev() {
                            stack.push(Task::Node(child));
                        }
                    }
                },
                Task::Not => {
                    let value = values.pop().expect("the operand was evaluated");
                    values.push(!value);
                }
                Task::And(count) => {
                    let start = values.len() - count;
                    let value = values[start..].iter().all(|v| *v);
                    values.truncate(start);
                    values.push(value);
                }
                Task::Or(count) => {
                    let start = values.len() - count;
                    let value = values[start..].iter().any(|v| *v);
                    values.truncate(start);
                    values.push(value);
                }
            }
        }
        values.last().copied().unwrap_or(false)
    }
}

/// Collects the nodes of a condition tree in breadth-first order together with, for each node,
/// the number of its children (children always come after their parent in the order). Shared by
/// the iterative `Clone` and `Debug`, which walk the tree without recursion.
fn collect_nodes(root: &Condition) -> (Vec<&Condition>, Vec<usize>) {
    let mut nodes: Vec<&Condition> = vec![root];
    let mut child_counts: Vec<usize> = Vec::new();
    let mut i = 0;
    while i < nodes.len() {
        let start = nodes.len();
        match nodes[i] {
            Condition::True | Condition::False | Condition::Comparison { .. } => {}
            Condition::And(conditions) | Condition::Or(conditions) => {
                nodes.extend(conditions.iter())
            }
            Condition::Not(inner) => nodes.push(inner),
        }
        child_counts.push(nodes.len() - start);
        i += 1;
    }
    (nodes, child_counts)
}

impl Clone for Condition {
    /// Rebuilds the whole tree over an explicit work list, so a chain of a hundred thousand
    /// operators cannot overflow the stack here.
    fn clone(&self) -> Self {
        let (nodes, child_counts) = collect_nodes(self);
        let mut built: Vec<Condition> = (0..nodes.len()).map(|_| Condition::True).collect();
        let mut cursor = nodes.len();
        for i in (0..nodes.len()).rev() {
            let count = child_counts[i];
            cursor -= count;
            let new_node = match nodes[i] {
                Condition::True => Condition::True,
                Condition::False => Condition::False,
                Condition::Comparison {
                    variable,
                    operator,
                    level,
                } => Condition::Comparison {
                    variable: variable.clone(),
                    operator: *operator,
                    level: *level,
                },
                Condition::And(_) => Condition::And(take_children(&mut built, cursor, count)),
                Condition::Or(_) => Condition::Or(take_children(&mut built, cursor, count)),
                Condition::Not(_) => {
                    let child = std::mem::replace(&mut built[cursor], Condition::True);
                    Condition::Not(Box::new(child))
                }
            };
            built[i] = new_node;
        }

        // `built[0]` is the clone of the root; the rest are placeholders whose children were
        // moved into their parents, and they drop without recursion.
        built.swap_remove(0)
    }
}

/// Moves the `count` freshly built children starting at `start` out of `built`, leaving cheap
/// placeholders behind that drop without recursion.
fn take_children(built: &mut [Condition], start: usize, count: usize) -> Vec<Condition> {
    let mut children = Vec::with_capacity(count);
    for slot in &mut built[start..start + count] {
        children.push(std::mem::replace(slot, Condition::True));
    }
    children
}

impl PartialEq for Condition {
    /// Structural equality: the same shape, names, operators and levels. The comparison walks
    /// both trees with an explicit stack of pairs, so a chain of a hundred thousand operators
    /// cannot overflow the stack.
    fn eq(&self, other: &Self) -> bool {
        let mut pending: Vec<(&Condition, &Condition)> = vec![(self, other)];
        while let Some((a, b)) = pending.pop() {
            let same = match (a, b) {
                (Condition::True, Condition::True) | (Condition::False, Condition::False) => true,
                (
                    Condition::Comparison {
                        variable: x,
                        operator: op_x,
                        level: level_x,
                    },
                    Condition::Comparison {
                        variable: y,
                        operator: op_y,
                        level: level_y,
                    },
                ) => x == y && op_x == op_y && level_x == level_y,
                (Condition::And(xs), Condition::And(ys))
                | (Condition::Or(xs), Condition::Or(ys)) => {
                    if xs.len() != ys.len() {
                        false
                    } else {
                        pending.extend(xs.iter().zip(ys.iter()));
                        true
                    }
                }
                (Condition::Not(p), Condition::Not(q)) => {
                    pending.push((p, q));
                    true
                }
                _ => false,
            };
            if !same {
                return false;
            }
        }
        true
    }
}

impl Eq for Condition {}

impl Hash for Condition {
    /// Hashes the same data as [`PartialEq`] compares, and in the same order (pre-order), so
    /// equal conditions always get equal hashes. The walk is iterative, like the comparison.
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        let mut pending: Vec<&Condition> = vec![self];
        while let Some(node) = pending.pop() {
            std::mem::discriminant(node).hash(state);
            match node {
                Condition::True | Condition::False => {}
                Condition::Comparison {
                    variable,
                    operator,
                    level,
                } => {
                    variable.hash(state);
                    operator.hash(state);
                    level.hash(state);
                }
                Condition::And(conditions) | Condition::Or(conditions) => {
                    conditions.len().hash(state);
                    for condition in conditions.iter().rev() {
                        pending.push(condition);
                    }
                }
                Condition::Not(inner) => pending.push(inner),
            }
        }
    }
}

impl Drop for Condition {
    /// Drops the whole subtree without recursion: the children are detached into an explicit
    /// work list, and each detached node is dropped only after its own children are gone. A
    /// chain of a hundred thousand operators therefore cannot overflow the stack here.
    fn drop(&mut self) {
        let mut pending: Vec<Condition> = Vec::new();
        detach_children(self, &mut pending);
        while let Some(mut node) = pending.pop() {
            detach_children(&mut node, &mut pending);
            // `node` now holds placeholders only; dropping it is shallow work.
        }
    }
}

fn detach_children(node: &mut Condition, pending: &mut Vec<Condition>) {
    match node {
        Condition::True | Condition::False | Condition::Comparison { .. } => {}
        Condition::And(conditions) | Condition::Or(conditions) => {
            let taken = std::mem::take(conditions);
            pending.extend(taken);
        }
        Condition::Not(inner) => {
            let taken = std::mem::replace(inner.as_mut(), Condition::True);
            pending.push(taken);
        }
    }
}

/// One piece of the `Debug` output: text to write, or a node to descend into.
enum DebugPiece<'a> {
    Text(Cow<'a, str>),
    Node(&'a Condition),
}

impl std::fmt::Debug for Condition {
    /// A compact structural form, written iteratively so that a deep condition cannot overflow
    /// the stack:
    ///
    /// ```text
    /// !("a" >= 1 & "b" == 0)
    /// ```
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut pending: Vec<DebugPiece<'_>> = vec![DebugPiece::Node(self)];
        while let Some(piece) = pending.pop() {
            match piece {
                DebugPiece::Text(text) => f.write_str(&text)?,
                DebugPiece::Node(node) => match node {
                    Condition::True => f.write_str("true")?,
                    Condition::False => f.write_str("false")?,
                    Condition::Comparison {
                        variable,
                        operator,
                        level,
                    } => {
                        // The pieces in the order they are written; they are pushed onto the
                        // stack in reverse, so that they pop in the written order.
                        pending.push(DebugPiece::Text(Cow::Owned(format!("{level}"))));
                        pending.push(DebugPiece::Text(Cow::Borrowed(" ")));
                        pending.push(DebugPiece::Text(Cow::Borrowed(operator.symbol())));
                        pending.push(DebugPiece::Text(Cow::Borrowed(" ")));
                        pending.push(DebugPiece::Text(Cow::Owned(format!("{variable:?}"))));
                    }
                    Condition::And(children) => {
                        let mut pieces: Vec<DebugPiece<'_>> =
                            vec![DebugPiece::Text(Cow::Borrowed("("))];
                        for (position, condition) in children.iter().enumerate() {
                            if position > 0 {
                                pieces.push(DebugPiece::Text(Cow::Borrowed(" & ")));
                            }
                            pieces.push(DebugPiece::Node(condition));
                        }
                        pieces.push(DebugPiece::Text(Cow::Borrowed(")")));
                        pending.extend(pieces.into_iter().rev());
                    }
                    Condition::Or(children) => {
                        let mut pieces: Vec<DebugPiece<'_>> =
                            vec![DebugPiece::Text(Cow::Borrowed("("))];
                        for (position, condition) in children.iter().enumerate() {
                            if position > 0 {
                                pieces.push(DebugPiece::Text(Cow::Borrowed(" | ")));
                            }
                            pieces.push(DebugPiece::Node(condition));
                        }
                        pieces.push(DebugPiece::Text(Cow::Borrowed(")")));
                        pending.extend(pieces.into_iter().rev());
                    }
                    Condition::Not(inner) => {
                        // `!` needs no parentheses of its own: the operands that need them
                        // carry theirs.
                        pending.push(DebugPiece::Node(inner));
                        pending.push(DebugPiece::Text(Cow::Borrowed("!")));
                    }
                },
            }
        }
        Ok(())
    }
}

/// One term of an update function: the level, and the condition that selects it.
///
/// The terms of an [`UpdateFunction`] are ordered; the first term whose condition holds selects
/// the level, and the function selects its [`default_level`](UpdateFunction::default_level) when
/// no term holds.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct UpdateTerm {
    level: u32,
    condition: Condition,
}

impl UpdateTerm {
    /// A term that selects `level` when `condition` holds.
    pub fn new(level: u32, condition: Condition) -> Self {
        Self { level, condition }
    }

    /// The level the term selects.
    pub fn level(&self) -> u32 {
        self.level
    }

    /// The condition that selects the level.
    pub fn condition(&self) -> &Condition {
        &self.condition
    }
}

/// The update function of one variable: ordered terms and a default level.
///
/// The terms are ordered by descending level — the highest level whose condition holds is the
/// value of the function, and [`default_level`](Self::default_level) is the value when no term
/// holds. The order is the one the source file gives (the `<value>` elements and the parameter
/// entries in document order, stable-sorted by descending level), never the order of a hash
/// container.
///
/// The semantics the function implements — what a reference means, how the parameter entries
/// combine, and what happens when a variable carries both encodings — is documented in
/// `docs/ginsim-semantics.md` of this crate.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct UpdateFunction {
    terms: Vec<UpdateTerm>,
    default_level: u32,
}

impl UpdateFunction {
    /// A function with the given terms and default level.
    ///
    /// The terms keep the order they are given in; the functions this crate reads order them by
    /// descending level.
    pub fn new(terms: Vec<UpdateTerm>, default_level: u32) -> Self {
        Self {
            terms,
            default_level,
        }
    }

    /// The terms, in the order they are held (descending level for the functions read from a
    /// model).
    pub fn terms(&self) -> &[UpdateTerm] {
        &self.terms
    }

    /// The level the function selects when no term's condition holds.
    pub fn default_level(&self) -> u32 {
        self.default_level
    }

    /// The level the function selects in a state: the level of the first term whose condition
    /// holds, and the [`default_level`](Self::default_level) when no term holds.
    ///
    /// A term whose condition compares a variable the state does not give a level to does not
    /// hold (see [`Condition::evaluate`]).
    ///
    /// ```
    /// use std::collections::BTreeMap;
    /// use biodivine_lib_io_ginsim::{ComparisonOperator, Condition, UpdateFunction, UpdateTerm};
    ///
    /// let function = UpdateFunction::new(
    ///     vec![UpdateTerm::new(
    ///         1,
    ///         Condition::Comparison {
    ///             variable: "a".to_string(),
    ///             operator: ComparisonOperator::GreaterOrEqual,
    ///             level: 1,
    ///         },
    ///     )],
    ///     0,
    /// );
    /// let mut state = BTreeMap::new();
    /// state.insert("a".to_string(), 1u32);
    /// assert_eq!(function.select(&state), 1);
    /// state.insert("a".to_string(), 0u32);
    /// assert_eq!(function.select(&state), 0);
    /// ```
    pub fn select(&self, state: &BTreeMap<String, u32>) -> u32 {
        for term in &self.terms {
            if term.condition.evaluate(state) {
                return term.level;
            }
        }
        self.default_level
    }
}

/// One unit of work for the iterative walk of an expression tree (see [`transform`]).
enum WalkTask<'a> {
    /// Visit a node of the expression tree.
    Visit(&'a Expression),
    /// Combine one already-built operand with the prefix operator `!`.
    Not,
    /// Combine two already-built operands with `&` or `|`.
    Infix(&'a str),
}

/// Walks `expression` into a condition, resolving every reference against the graph, and returns
/// the condition. Every diagnostic the walk meets is reported, not only the first: a node that
/// fails becomes [`Condition::False`] and the walk continues.
///
/// The walk is post-order over an explicit stack, so a chain of a hundred thousand operators is
/// as safe as a short one.
fn transform(
    expression: &Expression,
    text: &str,
    variable: &Variable,
    graph: &GinmlGraph,
    diagnostics: &mut Vec<Diagnostic>,
) -> Condition {
    let mut stack: Vec<WalkTask<'_>> = vec![WalkTask::Visit(expression)];
    // The conditions of the nodes that are fully mapped, in post-order; a combine task pops its
    // operands from here.
    let mut built: Vec<Condition> = Vec::new();
    while let Some(task) = stack.pop() {
        match task {
            WalkTask::Visit(expression) => match expression {
                Expression::Identifier { name, span } => {
                    built.push(resolve_identifier(
                        name,
                        *span,
                        text,
                        variable,
                        graph,
                        diagnostics,
                    ));
                }
                Expression::Literal { text: number, span } => {
                    diagnostics.push(error(
                        "unexpected-constant",
                        *span,
                        text,
                        format!(
                            "the expression of `{}` holds the number `{number}`; the expressions \
                             of the format have no constants",
                            variable.id()
                        ),
                    ));
                    built.push(Condition::False);
                }
                Expression::Prefix { operator, operand } => {
                    if operator == "!" {
                        stack.push(WalkTask::Not);
                        stack.push(WalkTask::Visit(operand));
                    } else {
                        // The dialect defines `!` as its only prefix operator, so this branch is
                        // reached only from an expression built by hand; it reports the operator
                        // instead of assuming `!` (a silent assumption would change semantics).
                        diagnostics.push(error(
                            "invalid-expression-operator",
                            operand.span(),
                            text,
                            format!(
                                "the expression of `{}` applies the prefix operator `{operator}`; \
                                 the expressions of the format define only `!`",
                                variable.id()
                            ),
                        ));
                        built.push(Condition::False);
                    }
                }
                Expression::Infix {
                    left,
                    operator,
                    right,
                } => {
                    if operator == "&" || operator == "|" {
                        stack.push(WalkTask::Infix(operator));
                        stack.push(WalkTask::Visit(right));
                        stack.push(WalkTask::Visit(left));
                    } else {
                        // The dialect defines `&` and `|` as its only binary operators, so this
                        // branch is reached only from an expression built by hand; it reports the
                        // operator instead of assuming `|` (a silent assumption would change
                        // semantics).
                        diagnostics.push(error(
                            "invalid-expression-operator",
                            left.span(),
                            text,
                            format!(
                                "the expression of `{}` applies the binary operator `{operator}`; \
                                 the expressions of the format define only `&` and `|`",
                                variable.id()
                            ),
                        ));
                        built.push(Condition::False);
                    }
                }
                Expression::Call { name, span, .. } => {
                    // The dialect allows no calls, so this node cannot be reached from a parsed
                    // expression; the branch keeps the walk total.
                    diagnostics.push(error(
                        "invalid-reference",
                        *span,
                        text,
                        format!(
                            "the expression of `{}` holds the call `{name}(...)`; the expressions \
                             of the format have no calls",
                            variable.id()
                        ),
                    ));
                    built.push(Condition::False);
                }
                // The dialect allows no conditional, so this node cannot be reached from a
                // parsed expression; the branch keeps the walk total.
                Expression::Conditional { .. } => {
                    diagnostics.push(error(
                        "invalid-reference",
                        expression.span(),
                        text,
                        format!(
                            "the expression of `{}` holds a conditional expression; the \
                             expressions of the format have none",
                            variable.id()
                        ),
                    ));
                    built.push(Condition::False);
                }
            },
            WalkTask::Not => {
                let operand = built.pop().expect("the operand was mapped");
                built.push(Condition::Not(Box::new(operand)));
            }
            WalkTask::Infix(operator) => {
                let right = built.pop().expect("the right operand was mapped");
                let left = built.pop().expect("the left operand was mapped");
                let combined = if operator == "&" {
                    Condition::and(vec![left, right])
                } else {
                    Condition::or(vec![left, right])
                };
                built.push(combined);
            }
        }
    }
    built.pop().expect("the walk built the root")
}

/// Resolves one identifier of an expression into the condition it denotes.
///
/// The identifier is a reference: a variable name, optionally with `:k`. The reference resolves
/// against the edges that go from its source to `variable` (see the module documentation).
fn resolve_identifier(
    name: &str,
    span: Span,
    text: &str,
    variable: &Variable,
    graph: &GinmlGraph,
    diagnostics: &mut Vec<Diagnostic>,
) -> Condition {
    let (source, level) = match split_reference(name) {
        Ok(split) => split,
        Err(problem) => {
            diagnostics.push(error(
                "invalid-reference",
                span,
                text,
                format!(
                    "the reference `{name}` in the rule of `{}` is {problem}",
                    variable.id()
                ),
            ));
            return Condition::False;
        }
    };
    let source_variable = match graph.find_variable(source) {
        Some(found) => found,
        None => {
            diagnostics.push(error(
                "unknown-variable",
                span,
                text,
                format!(
                    "the reference `{name}` in the rule of `{}` names `{source}`, which the graph \
                     does not define",
                    variable.id()
                ),
            ));
            return Condition::False;
        }
    };
    let Some(level) = level else {
        // A reference without a colon: the level is at least the lowest level at which the
        // source regulates the variable.
        let threshold = regulation_threshold(source_variable, variable, graph);
        return Condition::Comparison {
            variable: source.to_string(),
            operator: ComparisonOperator::GreaterOrEqual,
            level: threshold,
        };
    };
    // A reference with a colon: an edge whose explicit `minvalue` is `level`, when one exists.
    let matches: Vec<&Edge> = graph
        .edges()
        .iter()
        .filter(|edge| {
            edge.source() == source
                && edge.target() == variable.id()
                && edge.min_value() == Some(level)
        })
        .collect();
    match matches.len() {
        1 => {
            let edge = matches[0];
            let mut parts = vec![Condition::Comparison {
                variable: source.to_string(),
                operator: ComparisonOperator::GreaterOrEqual,
                level,
            }];
            if let Some(max) = edge.max_value() {
                parts.push(Condition::Comparison {
                    variable: source.to_string(),
                    operator: ComparisonOperator::LessOrEqual,
                    level: max,
                });
            }
            Condition::and(parts)
        }
        0 => {
            // No edge names this level: the reference is a level reference.
            Condition::Comparison {
                variable: source.to_string(),
                operator: ComparisonOperator::Equal,
                level,
            }
        }
        _ => {
            diagnostics.push(error(
                "ambiguous-edge-reference",
                span,
                text,
                format!(
                    "the reference `{name}` in the rule of `{}` matches {} edges from `{source}` \
                     to `{}` whose `minvalue` is {level}; the edge it names is not determined",
                    variable.id(),
                    matches.len(),
                    variable.id()
                ),
            ));
            Condition::False
        }
    }
}

/// Splits a reference into its source and, when it carries one, its level.
fn split_reference(name: &str) -> Result<(&str, Option<u32>), &'static str> {
    match name.rsplit_once(':') {
        None => Ok((name, None)),
        Some((source, suffix)) => {
            if suffix.is_empty() {
                Err("malformed: it ends with a colon and no level")
            } else if !suffix.bytes().all(|b| b.is_ascii_digit()) {
                Err("malformed: the part after the colon is not a level")
            } else {
                match suffix.parse::<u32>() {
                    Ok(level) => Ok((source, Some(level))),
                    Err(_) => Err("malformed: the level does not fit in 32 bits"),
                }
            }
        }
    }
}

/// The lowest level at which `source` regulates `target`: the smallest effective `minvalue`
/// among the edges from `source` to `target`, and 1 when `source` has no edge to `target`.
fn regulation_threshold(source: &Variable, target: &Variable, graph: &GinmlGraph) -> u32 {
    graph
        .edges()
        .iter()
        .filter(|edge| edge.source() == source.id() && edge.target() == target.id())
        .map(effective_min_value)
        .min()
        .unwrap_or(1)
}

/// The level at which an edge begins to act: its explicit `minvalue`, or — when it carries no
/// `minvalue` but carries `effects` — the lowest level its effects name. GINsim's own exports
/// read a bare reference this way: the `Bap` edge of corpus model 167 carries effects at levels
/// 2 and 3 and no `minvalue`, and both exports of that model read the bare reference `Bap` in
/// the rule of `Bin` as `Bap >= 2`. An edge with neither carries the format default of 1.
///
/// This is the threshold of a *reference*; the activation of an edge (in a parameter entry) is
/// its explicit range, `minvalue` to `maxvalue`, with the format default of 1 for a missing
/// `minvalue` — the two coincide in every model of the corpus but one (no corpus model holds a
/// parameter table over an edge whose effects start above level 1), and the exports decide the
/// reference alone.
fn effective_min_value(edge: &Edge) -> u32 {
    if let Some(min) = edge.min_value() {
        return min;
    }
    edge.effects()
        .iter()
        .map(|effect| effect.level())
        .min()
        .unwrap_or(1)
}

/// The dialect of the expressions of the format.
///
/// An expression is built from references (a variable name, optionally with `:k` — see the module
/// documentation), the operators `!` (binds tightest), `&` and `|` (binds loosest), and
/// parentheses. Identifiers are the names of the format's variables: they start with a letter or
/// an underscore and continue with letters, digits, underscores, hyphens and colons — the
/// tokenizer reads a whole `Name:k` as one identifier, and [`split_reference`] takes it apart.
///
/// How deep an expression may nest. The expressions the format's own files hold are short — the
/// deepest of the reference corpus nests 5 — but the converters of `biodivine-lib-io-logical`
/// write expressions of the models they convert, and the corpus holds Booleanised models whose
/// expressions nest tens of thousands of grouping constructs deep; the limit is the one the
/// `.bnet` and BooleanNet dialects use (1,000,000), because a chain of `&` or `|` is not nesting,
/// the walk is iterative, and the limit only keeps a pathological document proportional to the
/// work. Inputs deeper than the limit still receive the `nesting-too-deep` diagnostic.
pub(crate) const NESTING_LIMIT: usize = 1_000_000;

fn expression_dialect() -> Dialect {
    let first = CharClass::ascii_letters().union(CharClass::underscore());
    let follow = first
        .clone()
        .union(CharClass::ascii_digits())
        .with_char('-')
        .with_char(':');
    let identifier = IdentifierSpec::new(first, follow);
    Dialect::builder()
        .with_operator(Operator::prefix("!", 3))
        .with_operator(Operator::binary("&", 2, Associativity::Left))
        .with_operator(Operator::binary("|", 1, Associativity::Left))
        .with_identifier_spec(identifier)
        .with_numbers(NumberSpec::Integer)
        .with_calls(CallSpec::none())
        .with_nesting_limit(NESTING_LIMIT)
        .build()
        .expect("the GINsim dialect is valid")
}

/// The update function of `variable` from its expression rules, or [`None`] when it carries no
/// expression rule.
pub(crate) fn expression_update_function(
    graph: &GinmlGraph,
    id: &str,
) -> Result<Option<UpdateFunction>, ParseError> {
    let variable = match graph.find_variable(id) {
        Some(variable) => variable,
        None => return Err(unknown_variable_error(id)),
    };
    if variable.terms().is_empty() {
        return Ok(None);
    }
    let mut diagnostics: Vec<Diagnostic> = Vec::new();
    let dialect = expression_dialect();
    let mut terms: Vec<(u32, Condition)> = Vec::new();
    for term in variable.terms() {
        let conditions = term_conditions(term, variable, graph, &dialect, &mut diagnostics);
        terms.push((term.level(), Condition::or(conditions)));
    }
    Ok(Some(build_function(terms, diagnostics)?))
}

/// The update function of `variable` from its parameter entries and its base value, or [`None`]
/// when it carries neither.
pub(crate) fn parameter_update_function(
    graph: &GinmlGraph,
    id: &str,
) -> Result<Option<UpdateFunction>, ParseError> {
    let variable = match graph.find_variable(id) {
        Some(variable) => variable,
        None => return Err(unknown_variable_error(id)),
    };
    // A base value is an implicit parameter entry, so a variable that carries one has a
    // parameter-based function even with no `<parameter>` element (see `update_function`).
    if variable.parameters().is_empty() && variable.base_value().is_none() {
        return Ok(None);
    }
    let mut diagnostics: Vec<Diagnostic> = Vec::new();
    let terms = parameter_function(variable, graph, &mut diagnostics);
    Ok(Some(build_function(terms, diagnostics)?))
}

/// Reads the expressions of one `<value>` element into conditions: the disjunction of them, in
/// the order the element writes them.
fn term_conditions(
    term: &ExpressionTerm,
    variable: &Variable,
    graph: &GinmlGraph,
    dialect: &Dialect,
    diagnostics: &mut Vec<Diagnostic>,
) -> Vec<Condition> {
    term.conditions()
        .iter()
        .map(|text| {
            match parse_expression(dialect, text) {
                Ok(parsed) => transform(&parsed.into_value(), text, variable, graph, diagnostics),
                Err(error) => {
                    // The spans of the expression parser are relative to the expression text;
                    // they name the problem inside it.
                    diagnostics.extend(error.diagnostics().iter().cloned());
                    Condition::False
                }
            }
        })
        .collect()
}
/// The update function of `variable` from both of its encodings, by the rule the format's own
/// behaviour establishes: the level-wise maximum of the function of the expression rules and the
/// function of the parameter entries (see `docs/ginsim-semantics.md`).
pub(crate) fn update_function(graph: &GinmlGraph, id: &str) -> Result<UpdateFunction, ParseError> {
    let variable = match graph.find_variable(id) {
        Some(variable) => variable,
        None => return Err(unknown_variable_error(id)),
    };
    // A base value is an implicit parameter entry (section 6.3 of the crate's semantics
    // document): a variable that carries one has a parameter-based function even when it holds
    // no `<parameter>` element. GINsim's own SBML exports confirm it — the export of corpus
    // model 158's `N` (a base value of 1 and no entries) is exactly the implicit entry: level 1
    // when no incoming edge acts, 0 otherwise.
    let has_parameters = !variable.parameters().is_empty() || variable.base_value().is_some();
    if variable.terms().is_empty() && !has_parameters {
        return Err(ParseError::single(error(
            "no-update-rule",
            Span::new(0, 0),
            "",
            format!(
                "the variable `{id}` carries neither expression rules, parameter entries nor a \
                 base value, so it has no update function to read"
            ),
        )));
    }
    let mut diagnostics: Vec<Diagnostic> = Vec::new();
    let mut terms: Vec<(u32, Condition)> = Vec::new();
    if !variable.terms().is_empty() {
        let dialect = expression_dialect();
        for term in variable.terms() {
            let conditions = term_conditions(term, variable, graph, &dialect, &mut diagnostics);
            terms.push((term.level(), Condition::or(conditions)));
        }
    }
    if has_parameters {
        terms.extend(parameter_function(variable, graph, &mut diagnostics));
    }
    build_function(terms, diagnostics)
}

/// The function of the parameter entries of one variable: one term per entry, plus the implicit
/// entry of the base value, ordered by descending level.
fn parameter_function(
    variable: &Variable,
    graph: &GinmlGraph,
    diagnostics: &mut Vec<Diagnostic>,
) -> Vec<(u32, Condition)> {
    // The incoming edges, with their index in the graph's edge list: the entries name edges by
    // id, and the coverage bookkeeping is by that index.
    let incoming: Vec<(usize, &Edge)> = graph
        .edges()
        .iter()
        .enumerate()
        .filter(|(_, edge)| edge.target() == variable.id())
        .collect();
    let mut terms: Vec<(u32, Condition)> = Vec::new();
    for entry in variable.parameters() {
        if let Some((level, condition)) =
            entry_condition(entry, variable, graph, &incoming, diagnostics)
        {
            terms.push((level, condition));
        }
    }
    // The base value acts as an implicit entry with no interaction: it selects the base value
    // when no incoming edge acts.
    if let Some(base) = variable.base_value() {
        let condition = Condition::and(
            incoming
                .iter()
                .map(|(_, edge)| edge_inactive(edge))
                .collect::<Vec<Condition>>(),
        );
        terms.push((base, condition));
    }
    // Ordered by descending level, stable: the document order of the entries, the base value
    // last among equals.
    terms.sort_by_key(|term| std::cmp::Reverse(term.0));
    terms
}

/// One parameter entry as a `(level, condition)` pair, or [`None`] when it could not be read
/// (the diagnostics say why).
fn entry_condition(
    entry: &ParameterEntry,
    variable: &Variable,
    graph: &GinmlGraph,
    incoming: &[(usize, &Edge)],
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<(u32, Condition)> {
    let interactions = entry.active_interactions().unwrap_or_default();
    let mut parts: Vec<Condition> = Vec::new();
    // The positions in the graph's edge list of the edges the entry names, and the sources of
    // its level references.
    let mut covered: Vec<usize> = Vec::new();
    let mut level_sources: Vec<&str> = Vec::new();
    for interaction in interactions.split_whitespace() {
        match resolve_interaction(interaction, variable, graph, diagnostics) {
            Some(Interaction::Edge { edge, index }) => {
                covered.push(index);
                parts.push(edge_active(edge));
            }
            Some(Interaction::Level { source, level }) => {
                level_sources.push(source);
                parts.push(Condition::Comparison {
                    variable: source.to_string(),
                    operator: ComparisonOperator::Equal,
                    level,
                });
            }
            None => return None,
        }
    }
    // The edges the entry does not name must not act: the table of a variable describes which
    // interactions are active at each level, and an interaction it does not list is absent. A
    // level reference covers every edge from its source.
    for &(index, edge) in incoming {
        if covered.contains(&index) {
            continue;
        }
        if level_sources.contains(&edge.source()) {
            continue;
        }
        parts.push(edge_inactive(edge));
    }
    Some((entry.value(), Condition::and(parts)))
}

/// One resolved interaction of a parameter entry.
enum Interaction<'a> {
    /// An edge of the graph, with its position in the graph's edge list.
    Edge {
        /// The edge.
        edge: &'a Edge,
        /// Its index in the graph's edge list.
        index: usize,
    },
    /// A level reference: the source is at `level`.
    Level {
        /// The source of the reference.
        source: &'a str,
        /// The level.
        level: u32,
    },
}

/// Resolves one interaction of a parameter entry: an edge id first; then a `source:target:level`
/// triple, which names a level of the source when no edge carries that id; then a `source:target`
/// pair, which names the one edge between them.
fn resolve_interaction<'graph>(
    interaction: &'graph str,
    variable: &Variable,
    graph: &'graph GinmlGraph,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<Interaction<'graph>> {
    let mut matches = graph
        .edges()
        .iter()
        .enumerate()
        .filter(|(_, edge)| edge.id() == Some(interaction));
    let first = matches.next();
    if let Some((_, _)) = matches.next() {
        diagnostics.push(error(
            "ambiguous-edge-reference",
            Span::new(0, 0),
            "",
            format!(
                "the interaction `{interaction}` of a parameter entry of `{}` matches more than \
                 one edge; the edge it names is not determined",
                variable.id()
            ),
        ));
        return None;
    }
    if let Some((index, edge)) = first {
        return Some(Interaction::Edge { edge, index });
    }
    let parts: Vec<&str> = interaction.split(':').collect();
    match parts.len() {
        3 => {
            // `source:target:level` with no edge of that id: a level reference on the source.
            let source = parts[0];
            if graph.find_variable(source).is_none() {
                diagnostics.push(error(
                    "unknown-variable",
                    Span::new(0, 0),
                    "",
                    format!(
                        "the interaction `{interaction}` of a parameter entry of `{}` names \
                         `{source}`, which the graph does not define",
                        variable.id()
                    ),
                ));
                return None;
            }
            match parts[2].parse::<u32>() {
                Ok(level) => Some(Interaction::Level { source, level }),
                Err(_) => {
                    diagnostics.push(error(
                        "invalid-reference",
                        Span::new(0, 0),
                        "",
                        format!(
                            "the interaction `{interaction}` of a parameter entry of `{}` holds a \
                             level that does not fit in 32 bits",
                            variable.id()
                        ),
                    ));
                    None
                }
            }
        }
        2 => {
            let (source, target) = (parts[0], parts[1]);
            let found: Vec<usize> = graph
                .edges()
                .iter()
                .enumerate()
                .filter(|(_, edge)| edge.source() == source && edge.target() == target)
                .map(|(index, _)| index)
                .collect();
            match found.len() {
                1 => {
                    let index = found[0];
                    let edge = &graph.edges()[index];
                    Some(Interaction::Edge { edge, index })
                }
                0 => {
                    diagnostics.push(error(
                        "unresolvable-interaction",
                        Span::new(0, 0),
                        "",
                        format!(
                            "the interaction `{interaction}` of a parameter entry of `{}` matches \
                             no edge of the graph",
                            variable.id()
                        ),
                    ));
                    None
                }
                _ => {
                    diagnostics.push(error(
                        "ambiguous-edge-reference",
                        Span::new(0, 0),
                        "",
                        format!(
                            "the interaction `{interaction}` of a parameter entry of `{}` matches \
                             {} edges from `{source}` to `{target}`; the edge it names is not \
                             determined",
                            variable.id(),
                            found.len()
                        ),
                    ));
                    None
                }
            }
        }
        _ => {
            diagnostics.push(error(
                "unresolvable-interaction",
                Span::new(0, 0),
                "",
                format!(
                    "the interaction `{interaction}` of a parameter entry of `{}` is neither an \
                     edge id nor a `source:target` pair the graph holds",
                    variable.id()
                ),
            ));
            None
        }
    }
}

/// The condition under which an edge acts: the level of its source is between its `minvalue` and
/// its `maxvalue` (unbounded above when the edge carries no `maxvalue`).
fn edge_active(edge: &Edge) -> Condition {
    let min = edge.min_value().unwrap_or(1);
    let mut parts = vec![Condition::Comparison {
        variable: edge.source().to_string(),
        operator: ComparisonOperator::GreaterOrEqual,
        level: min,
    }];
    if let Some(max) = edge.max_value() {
        parts.push(Condition::Comparison {
            variable: edge.source().to_string(),
            operator: ComparisonOperator::LessOrEqual,
            level: max,
        });
    }
    Condition::and(parts)
}

/// The condition under which an edge does **not** act: the level of its source is below its
/// `minvalue` or above its `maxvalue`.
fn edge_inactive(edge: &Edge) -> Condition {
    let min = edge.min_value().unwrap_or(1);
    let mut parts: Vec<Condition> = Vec::new();
    if min > 0 {
        // Levels are at least 0, so "below the minimum" is "at most min - 1".
        parts.push(Condition::Comparison {
            variable: edge.source().to_string(),
            operator: ComparisonOperator::LessOrEqual,
            level: min - 1,
        });
    }
    if let Some(max) = edge.max_value() {
        // `max` at the top of the range: nothing is above it, and the part is left out.
        if let Some(above) = max.checked_add(1) {
            parts.push(Condition::Comparison {
                variable: edge.source().to_string(),
                operator: ComparisonOperator::GreaterOrEqual,
                level: above,
            });
        }
    }
    Condition::or(parts)
}

/// Orders the terms by descending level (stable: the document order within one level) and builds
/// the function; every diagnostic of the reading fails it.
fn build_function(
    mut terms: Vec<(u32, Condition)>,
    diagnostics: Vec<Diagnostic>,
) -> Result<UpdateFunction, ParseError> {
    if !diagnostics.is_empty() {
        return Err(ParseError::new(diagnostics).expect("the list is not empty"));
    }
    terms.sort_by_key(|term| std::cmp::Reverse(term.0));
    let terms = terms
        .into_iter()
        .map(|(level, condition)| UpdateTerm::new(level, condition))
        .collect();
    Ok(UpdateFunction::new(terms, 0))
}

/// The error of a variable the graph does not define.
fn unknown_variable_error(id: &str) -> ParseError {
    ParseError::single(error(
        "unknown-variable",
        Span::new(0, 0),
        "",
        format!("the graph does not define a variable named `{id}`"),
    ))
}

/// One error diagnostic. The `text` argument is the expression the span names, when the
/// diagnostic comes from inside one; an empty text means the problem is not inside an expression
/// and the position is the start of the document.
fn error(code: &'static str, span: Span, text: &str, message: String) -> Diagnostic {
    let position = if text.is_empty() {
        Position::new(1, 1)
    } else {
        span.position(text)
    };
    Diagnostic::new(code, Severity::Error, span, position, message)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn variable(name: &str) -> Condition {
        Condition::Comparison {
            variable: name.to_string(),
            operator: ComparisonOperator::GreaterOrEqual,
            level: 1,
        }
    }

    #[test]
    fn a_comparison_of_a_missing_variable_is_false() {
        assert!(!variable("a").evaluate(&BTreeMap::new()));
        let mut state = BTreeMap::new();
        state.insert("a".to_string(), 1);
        assert!(variable("a").evaluate(&state));
        state.insert("a".to_string(), 0);
        assert!(!variable("a").evaluate(&state));
    }

    #[test]
    fn the_boolean_structure_follows_the_constants() {
        assert!(Condition::and(vec![]).evaluate(&BTreeMap::new()));
        assert!(!Condition::or(vec![]).evaluate(&BTreeMap::new()));
        let mut state = BTreeMap::new();
        state.insert("a".to_string(), 2);
        state.insert("b".to_string(), 0);
        // !("a" >= 1 & "b" >= 1)
        let condition =
            Condition::Not(Box::new(Condition::and(vec![variable("a"), variable("b")])));
        assert!(condition.evaluate(&state));
        // ("a" >= 1 | "b" >= 1)
        let condition = Condition::or(vec![variable("a"), variable("b")]);
        assert!(condition.evaluate(&state));
    }

    #[test]
    fn the_debug_form_is_compact_and_structural() {
        let condition = Condition::Not(Box::new(Condition::and(vec![
            variable("a"),
            Condition::Comparison {
                variable: "b".to_string(),
                operator: ComparisonOperator::Equal,
                level: 0,
            },
        ])));
        assert_eq!(format!("{condition:?}"), "!(\"a\" >= 1 & \"b\" == 0)");
        assert_eq!(format!("{:?}", Condition::True), "true");
        assert_eq!(format!("{:?}", Condition::or(vec![])), "false");
    }

    #[test]
    fn a_deep_chain_is_cloned_compared_and_dropped_without_recursion() {
        // A chain of a hundred thousand conjunctions: the derived operations would overflow the
        // stack; the iterative ones do not.
        let mut condition = variable("a");
        for _ in 0..100_000 {
            condition = Condition::and(vec![condition, variable("b")]);
        }
        let cloned = condition.clone();
        assert_eq!(cloned, condition);
        let mut state = BTreeMap::new();
        state.insert("a".to_string(), 1);
        state.insert("b".to_string(), 1);
        assert!(condition.evaluate(&state));
        drop(condition);
    }

    #[test]
    fn references_split_into_source_and_level() {
        assert_eq!(split_reference("A"), Ok(("A", None)));
        assert_eq!(split_reference("Net1:3"), Ok(("Net1", Some(3))));
        assert_eq!(split_reference("Bub2-Bfa1:2"), Ok(("Bub2-Bfa1", Some(2))));
        assert!(split_reference("A:").is_err());
        assert!(split_reference("A:x").is_err());
        assert!(split_reference("A:99999999999999999999").is_err());
        // A name without a colon keeps its colons out of the level: the split takes the last one.
        assert_eq!(split_reference("A:1:2"), Ok(("A:1", Some(2))));
    }
}
