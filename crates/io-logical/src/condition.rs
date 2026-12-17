//! Conditions: the Boolean expressions that guard the terms of an update function.

use std::borrow::Cow;
use std::hash::{Hash, Hasher};

use crate::name::{Level, VariableName};

/// The comparison operators of a condition: a variable's level against a fixed level. The set
/// is closed — it is exactly the set a semantic model can express.
///
/// ```
/// use biodivine_lib_io_logical::ComparisonOperator;
///
/// assert_eq!(ComparisonOperator::GreaterOrEqual.symbol(), ">=");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ComparisonOperator {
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

impl ComparisonOperator {
    /// The operator's symbol, as it is conventionally written.
    pub const fn symbol(self) -> &'static str {
        match self {
            ComparisonOperator::Less => "<",
            ComparisonOperator::LessOrEqual => "<=",
            ComparisonOperator::Equal => "==",
            ComparisonOperator::GreaterOrEqual => ">=",
            ComparisonOperator::Greater => ">",
        }
    }
}

/// A Boolean condition over the levels of variables, constants, and calls of uninterpreted
/// functions.
///
/// A condition answers, for one state of the model, whether it is true. It is built from:
///
/// - [`Condition::True`] and [`Condition::False`], the two constants;
/// - [`Condition::Comparison`], which compares the level of one variable with a fixed level;
/// - [`Condition::And`], [`Condition::Or`] and [`Condition::Not`], the Boolean structure;
/// - [`Condition::Call`], a call of an *uninterpreted* function: a named function whose meaning
///   the model does not know, with Boolean conditions as arguments. Only formats that have such
///   functions produce calls; everything else in the model works without them.
///
/// A condition names variables by their identifier. The name need not exist in the model that
/// holds the condition — finding names that no variable defines is a validation step of its own.
///
/// # Deep conditions are safe
///
/// A chain of a hundred thousand nested [`Condition::Not`]s is an ordinary input, and nothing
/// here relies on the call stack for it: `Drop`, `Clone`, `PartialEq`, `Hash` and `Debug` all
/// walk the tree over an explicit stack, exactly like the expression trees of the shared parser.
///
/// ```
/// use biodivine_lib_io_logical::{Condition, ComparisonOperator, Level, VariableName};
///
/// let a = VariableName::new("a").unwrap();
/// let b = VariableName::new("b").unwrap();
/// let condition = Condition::And(vec![
///     Condition::comparison(a, ComparisonOperator::GreaterOrEqual, Level::new(1)),
///     Condition::comparison(b, ComparisonOperator::Less, Level::new(2)),
/// ]);
///
/// // A call of an uninterpreted function, as only some formats have them:
/// let call = Condition::call("my_function", vec![condition, Condition::False]);
/// assert!(matches!(call, Condition::Call { ref function, .. } if function == "my_function"));
/// ```
pub enum Condition {
    /// The condition that is always true.
    True,
    /// The condition that is always false.
    False,
    /// The level of `variable`, compared with `level` by `operator`.
    Comparison {
        /// The variable whose level is compared. The name may not exist in the model that
        /// holds this condition.
        variable: VariableName,
        /// How the level is compared.
        operator: ComparisonOperator,
        /// The level it is compared with.
        level: Level,
    },
    /// True when every condition in the list is true.
    And(Vec<Condition>),
    /// True when at least one condition in the list is true.
    Or(Vec<Condition>),
    /// True when the condition is false.
    Not(Box<Condition>),
    /// The result of calling the uninterpreted function `function` with the arguments. The
    /// meaning of the function is not part of the model.
    Call {
        /// The name of the uninterpreted function.
        function: String,
        /// The Boolean arguments of the call.
        arguments: Vec<Condition>,
    },
}

impl Condition {
    /// The comparison `variable operator level`.
    ///
    /// ```
    /// use biodivine_lib_io_logical::{Condition, ComparisonOperator, Level, VariableName};
    ///
    /// let x = VariableName::new("x").unwrap();
    /// let condition =
    ///     Condition::comparison(x, ComparisonOperator::GreaterOrEqual, Level::new(2));
    /// assert!(matches!(condition, Condition::Comparison { .. }));
    /// ```
    pub fn comparison(variable: VariableName, operator: ComparisonOperator, level: Level) -> Self {
        Condition::Comparison {
            variable,
            operator,
            level,
        }
    }

    /// The conjunction of the conditions; the constant [`Condition::True`] when the list is
    /// empty, and the single condition itself when the list has one element.
    ///
    /// ```
    /// use biodivine_lib_io_logical::Condition;
    ///
    /// let conjunction = Condition::And(vec![Condition::True, Condition::False]);
    /// assert!(matches!(conjunction, Condition::And(ref conditions) if conditions.len() == 2));
    /// assert!(matches!(Condition::and(vec![]), Condition::True));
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
    /// use biodivine_lib_io_logical::Condition;
    ///
    /// let disjunction = Condition::Or(vec![Condition::True, Condition::False]);
    /// assert!(matches!(disjunction, Condition::Or(ref conditions) if conditions.len() == 2));
    /// assert!(matches!(Condition::or(vec![]), Condition::False));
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

    /// The call of the uninterpreted function `function` with the `arguments`.
    ///
    /// ```
    /// use biodivine_lib_io_logical::Condition;
    ///
    /// let call = Condition::call("f", vec![Condition::True]);
    /// assert!(matches!(call, Condition::Call { .. }));
    /// ```
    pub fn call(function: impl Into<String>, arguments: Vec<Condition>) -> Self {
        Condition::Call {
            function: function.into(),
            arguments,
        }
    }

    /// Renames every variable reference for which `rename` returns `Some`, rebuilding the tree
    /// over an explicit stack, so a deep tree stays safe (crate-internal).
    pub(crate) fn rewrite_variable_names(
        &self,
        rename: &mut impl FnMut(&VariableName) -> Option<VariableName>,
    ) -> Condition {
        // Breadth-first order of the nodes; children always come after their parent, so the
        // reverse walk rebuilds children before parents.
        let (nodes, child_ranges) = collect_nodes(self);
        let mut built: Vec<Condition> = (0..nodes.len()).map(|_| Condition::True).collect();
        for i in (0..nodes.len()).rev() {
            let (start, count) = child_ranges[i];
            let new_node = match nodes[i] {
                Condition::True => Condition::True,
                Condition::False => Condition::False,
                Condition::Comparison {
                    variable,
                    operator,
                    level,
                } => Condition::Comparison {
                    variable: rename(variable).unwrap_or_else(|| variable.clone()),
                    operator: *operator,
                    level: *level,
                },
                Condition::And(_) => Condition::And(take_children(&mut built, start, count)),
                Condition::Or(_) => Condition::Or(take_children(&mut built, start, count)),
                Condition::Not(_) => {
                    let child = std::mem::replace(&mut built[start], Condition::True);
                    Condition::Not(Box::new(child))
                }
                Condition::Call { function, .. } => Condition::Call {
                    function: function.clone(),
                    arguments: take_children(&mut built, start, count),
                },
            };
            built[i] = new_node;
        }

        built.swap_remove(0)
    }

    /// Replaces every comparison for which `expand` returns `Some`, rebuilding the tree over an
    /// explicit stack, so a deep tree stays safe (crate-internal). The replacement may be any
    /// condition; comparisons it returns are not expanded again.
    pub(crate) fn encode_comparisons(
        &self,
        expand: &mut impl FnMut(&VariableName, ComparisonOperator, Level) -> Option<Condition>,
    ) -> Condition {
        let (nodes, child_ranges) = collect_nodes(self);
        let mut built: Vec<Condition> = (0..nodes.len()).map(|_| Condition::True).collect();
        for i in (0..nodes.len()).rev() {
            let (start, count) = child_ranges[i];
            let new_node = match nodes[i] {
                Condition::True => Condition::True,
                Condition::False => Condition::False,
                Condition::Comparison {
                    variable,
                    operator,
                    level,
                } => expand(variable, *operator, *level).unwrap_or_else(|| Condition::Comparison {
                    variable: variable.clone(),
                    operator: *operator,
                    level: *level,
                }),
                Condition::And(_) => Condition::And(take_children(&mut built, start, count)),
                Condition::Or(_) => Condition::Or(take_children(&mut built, start, count)),
                Condition::Not(_) => {
                    let child = std::mem::replace(&mut built[start], Condition::True);
                    Condition::Not(Box::new(child))
                }
                Condition::Call { function, .. } => Condition::Call {
                    function: function.clone(),
                    arguments: take_children(&mut built, start, count),
                },
            };
            built[i] = new_node;
        }

        built.swap_remove(0)
    }
}

/// Collects the nodes of a tree in breadth-first order together with, for each node, the range
/// of its children in that order (children always come after their parent). Shared by the
/// iterative `Clone`, the name rewriting, and the analysis machinery, which walks trees without
/// recursion.
pub(crate) fn collect_nodes(root: &Condition) -> (Vec<&Condition>, Vec<(usize, usize)>) {
    let mut nodes: Vec<&Condition> = vec![root];
    let mut child_ranges: Vec<(usize, usize)> = Vec::new();
    let mut i = 0;
    while i < nodes.len() {
        let start = nodes.len();
        match nodes[i] {
            Condition::True | Condition::False | Condition::Comparison { .. } => {}
            Condition::And(conditions) | Condition::Or(conditions) => {
                nodes.extend(conditions.iter())
            }
            Condition::Not(inner) => nodes.push(inner),
            Condition::Call { arguments, .. } => nodes.extend(arguments.iter()),
        }
        child_ranges.push((start, nodes.len() - start));
        i += 1;
    }
    (nodes, child_ranges)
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

impl std::ops::Not for Condition {
    /// The negation of the condition, written `!condition`: true exactly when the condition is
    /// false.
    ///
    /// ```
    /// use biodivine_lib_io_logical::{Condition, ComparisonOperator, Level, VariableName};
    ///
    /// let x = VariableName::new("x").unwrap();
    /// let condition = Condition::comparison(x, ComparisonOperator::Equal, Level::new(0));
    /// let negated = !condition;
    /// assert!(matches!(negated, Condition::Not(_)));
    /// ```
    type Output = Condition;

    fn not(self) -> Self::Output {
        if matches!(self, Condition::True) {
            Condition::False
        } else if matches!(self, Condition::False) {
            Condition::True
        } else {
            // Moving the whole condition into the box is fine; a type with `Drop` may not have
            // fields moved out of it, though.
            Condition::Not(Box::new(self))
        }
    }
}

impl Clone for Condition {
    /// Rebuilds the whole tree over an explicit work list, so a chain of a hundred thousand
    /// operators cannot overflow the stack here.
    fn clone(&self) -> Self {
        let (nodes, child_ranges) = collect_nodes(self);
        let mut built: Vec<Condition> = (0..nodes.len()).map(|_| Condition::True).collect();
        for i in (0..nodes.len()).rev() {
            let (start, count) = child_ranges[i];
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
                Condition::And(_) => Condition::And(take_children(&mut built, start, count)),
                Condition::Or(_) => Condition::Or(take_children(&mut built, start, count)),
                Condition::Not(_) => {
                    let child = std::mem::replace(&mut built[start], Condition::True);
                    Condition::Not(Box::new(child))
                }
                Condition::Call { function, .. } => Condition::Call {
                    function: function.clone(),
                    arguments: take_children(&mut built, start, count),
                },
            };
            built[i] = new_node;
        }

        // `built[0]` is the clone of the root; the rest are placeholders whose children were
        // moved into their parents, and they drop without recursion.
        built.swap_remove(0)
    }
}

impl PartialEq for Condition {
    /// Structural equality: the same shape, names, operators, levels and function names. The
    /// comparison walks both trees with an explicit stack of pairs, so a chain of a hundred
    /// thousand operators cannot overflow the stack.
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
                (
                    Condition::Call {
                        function: f_x,
                        arguments: xs,
                    },
                    Condition::Call {
                        function: f_y,
                        arguments: ys,
                    },
                ) => {
                    if f_x != f_y || xs.len() != ys.len() {
                        false
                    } else {
                        pending.extend(xs.iter().zip(ys.iter()));
                        true
                    }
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
    fn hash<H: Hasher>(&self, state: &mut H) {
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
                Condition::Call {
                    function,
                    arguments,
                } => {
                    function.hash(state);
                    arguments.len().hash(state);
                    for argument in arguments.iter().rev() {
                        pending.push(argument);
                    }
                }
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
        Condition::Call { arguments, .. } => {
            let taken = std::mem::take(arguments);
            pending.extend(taken);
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
    /// Not(Comparison("x", ">=", 2))
    /// ```
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut pending: Vec<DebugPiece<'_>> = vec![DebugPiece::Node(self)];
        while let Some(piece) = pending.pop() {
            match piece {
                DebugPiece::Text(text) => f.write_str(&text)?,
                DebugPiece::Node(node) => match node {
                    Condition::True => f.write_str("True")?,
                    Condition::False => f.write_str("False")?,
                    Condition::Comparison {
                        variable,
                        operator,
                        level,
                    } => {
                        pending.push(DebugPiece::Text(Cow::Borrowed(")")));
                        pending.push(DebugPiece::Text(Cow::Owned(format!("{level}"))));
                        pending.push(DebugPiece::Text(Cow::Borrowed(", ")));
                        pending.push(DebugPiece::Text(Cow::Borrowed(operator.symbol())));
                        pending.push(DebugPiece::Text(Cow::Borrowed(", ")));
                        pending.push(DebugPiece::Text(Cow::Owned(format!("{variable:?}"))));
                        pending.push(DebugPiece::Text(Cow::Borrowed("Comparison(")));
                    }
                    Condition::And(conditions) | Condition::Or(conditions) => {
                        let name = if matches!(node, Condition::And(_)) {
                            "And"
                        } else {
                            "Or"
                        };
                        // The pieces in the order they are written; they are pushed onto the
                        // stack in reverse, so that they pop in the written order.
                        let mut pieces: Vec<DebugPiece<'_>> =
                            vec![DebugPiece::Text(Cow::Owned(format!("{name}(")))];
                        for condition in conditions.iter() {
                            pieces.push(DebugPiece::Node(condition));
                            pieces.push(DebugPiece::Text(Cow::Borrowed(", ")));
                        }
                        pieces.push(DebugPiece::Text(Cow::Borrowed(")")));
                        pending.extend(pieces.into_iter().rev());
                    }
                    Condition::Not(inner) => {
                        pending.push(DebugPiece::Text(Cow::Borrowed(")")));
                        pending.push(DebugPiece::Node(inner));
                        pending.push(DebugPiece::Text(Cow::Borrowed("Not(")));
                    }
                    Condition::Call {
                        function,
                        arguments,
                    } => {
                        let mut pieces: Vec<DebugPiece<'_>> =
                            vec![DebugPiece::Text(Cow::Owned(format!("Call({function:?}")))];
                        for argument in arguments.iter() {
                            pieces.push(DebugPiece::Node(argument));
                            pieces.push(DebugPiece::Text(Cow::Borrowed(", ")));
                        }
                        pieces.push(DebugPiece::Text(Cow::Borrowed(")")));
                        pending.extend(pieces.into_iter().rev());
                    }
                },
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A chain of `depth` nested negations over one comparison, built without recursion.
    fn deep_not(depth: usize) -> Condition {
        let x = VariableName::new("x").unwrap();
        let mut condition =
            Condition::comparison(x.clone(), ComparisonOperator::Equal, Level::new(0));
        for _ in 0..depth {
            condition = Condition::Not(Box::new(condition));
        }
        condition
    }

    #[test]
    fn a_deep_chain_survives_clone_compare_hash_debug_and_drop() {
        // Deep enough that a recursive implementation would overflow a default thread stack.
        let depth = 100_000;
        let condition = deep_not(depth);
        let cloned = condition.clone();
        assert_eq!(condition, cloned);
        let mut hashed = std::collections::hash_map::DefaultHasher::new();
        cloned.hash(&mut hashed);
        let text = format!("{cloned:?}");
        assert!(text.starts_with("Not(Not("));
        assert!(text.contains("Comparison(\"x\", ==, 0)"));
        drop(cloned);
        drop(condition);
    }

    #[test]
    fn a_deep_chain_that_differs_is_detected() {
        // Same depth, same shape, but the innermost comparison differs in its level.
        let a = deep_not(100_000);
        let x = VariableName::new("x").unwrap();
        let mut b = Condition::comparison(x, ComparisonOperator::Equal, Level::new(1));
        for _ in 0..100_000 {
            b = Condition::Not(Box::new(b));
        }
        assert_ne!(a, b);
        assert_eq!(a, deep_not(100_000));
    }

    #[test]
    fn rewriting_a_deep_chain_is_iterative() {
        let x = VariableName::new("x").unwrap();
        let y = VariableName::new("y").unwrap();
        let mut condition =
            Condition::comparison(x.clone(), ComparisonOperator::Equal, Level::new(0));
        for _ in 0..100_000 {
            condition = Condition::Not(Box::new(condition));
        }
        let mut rename = |name: &VariableName| (name == &x).then(|| y.clone());
        let rewritten = condition.rewrite_variable_names(&mut rename);
        assert!(matches!(rewritten, Condition::Not(_)));
        // Walk down to the leaf through references and check the name changed.
        let mut current: &Condition = &rewritten;
        let mut depth = 0;
        loop {
            match current {
                Condition::Not(inner) => {
                    depth += 1;
                    current = inner;
                }
                Condition::Comparison { variable, .. } => {
                    assert_eq!(variable, &y);
                    break;
                }
                _ => panic!("expected a comparison at the leaf"),
            }
        }
        assert_eq!(depth, 100_000);
    }

    #[test]
    fn the_constructors_normalize_only_the_empty_and_single_cases() {
        assert!(matches!(Condition::and(vec![]), Condition::True));
        assert!(matches!(Condition::or(vec![]), Condition::False));
        let single = Condition::True;
        assert!(matches!(Condition::and(vec![single]), Condition::True));
        let conjunction = Condition::and(vec![Condition::True, Condition::False]);
        assert!(matches!(conjunction, Condition::And(ref conditions) if conditions.len() == 2));
    }
}
