use crate::span::Span;
use std::borrow::Cow;
use std::hash::{Hash, Hasher};

/// A parsed expression: variables and constants, operator applications and function calls.
///
/// An expression is a tree. The parser of this library builds it from a [`Dialect`](crate::Dialect);
/// the constructors below build it by hand. Two expressions are **equal** when they have the
/// same shape and the same names, operators and literal texts: the source spans are not compared,
/// so an expression always equals the re-parsing of its own printed form.
///
/// # Deep expressions
///
/// A chain of the same operator — `a & a & ...` a hundred thousand times — parses to a tree a
/// hundred thousand levels deep, and no input may be able to make a program crash. The tree
/// therefore never relies on the call stack for anything but constant work:
///
/// - the parser builds the tree with an explicit stack of frames, never by recursion;
/// - [`Drop`], [`Clone`], [`PartialEq`], [`Hash`] and [`std::fmt::Debug`] are implemented
///   iteratively, over explicit work stacks;
/// - printing is iterative too ([`Dialect::print_expression`](crate::Dialect::print_expression)).
///
/// A chain of a hundred thousand operators can therefore be parsed, printed, compared, cloned
/// and dropped on an ordinary thread stack. The *nesting depth* that a dialect limits (see
/// [`Dialect::nesting_limit`](crate::Dialect::nesting_limit)) counts grouping constructs —
/// open parentheses, call argument lists and prefix-operator applications — not the length of a
/// chain of binary operators, which is limited only by the input.
///
/// # Example
///
/// ```
/// use biodivine_lib_io_core::{Associativity, Dialect, Expression, Operator, Span};
///
/// let a = Expression::identifier("a", Span::new(0, 1));
/// let b = Expression::identifier("b", Span::new(4, 5));
/// let and = Expression::infix(a, "&", b);
///
/// let dialect = Dialect::builder()
///     .with_operator(Operator::binary("&", 1, Associativity::Right))
///     .build()
///     .expect("valid");
/// assert_eq!(dialect.print_expression(&and), "a & b");
/// ```
pub enum Expression {
    /// A variable or a named constant: `a`, `β`, `x{1}`.
    Identifier {
        /// The name, exactly as written.
        name: String,
        /// The range the name was read from.
        span: Span,
    },
    /// A constant written as a number: `1`, `0`, `2.5`. The text is kept as written, so the
    /// format that parses an expression can interpret it in its own way.
    Literal {
        /// The literal as written.
        text: String,
        /// The range the literal was read from.
        span: Span,
    },
    /// A call of a function: `f(a, b)`, `maj(a, b, c)`. The meaning of the name and the
    /// number of arguments is decided by the format, not by this library.
    Call {
        /// The name written before the opening parenthesis.
        name: String,
        /// The arguments, in the order they were written.
        arguments: Vec<Expression>,
        /// The range from the opening to the closing parenthesis.
        span: Span,
    },
    /// An operator applied to one operand that follows it: `!a`.
    Prefix {
        /// The operator symbol, exactly as written.
        operator: String,
        /// The operand.
        operand: Box<Expression>,
    },
    /// An operator applied to two operands: `a & b`, `x >= 2`.
    Infix {
        /// The left operand.
        left: Box<Expression>,
        /// The operator symbol, exactly as written.
        operator: String,
        /// The right operand.
        right: Box<Expression>,
    },
    /// A conditional expression: `condition ? on_true : on_false`, written `a ? b : c`. The
    /// value is `on_true` when `condition` holds and `on_false` otherwise.
    ///
    /// The parser of this library never builds this variant: a [`Dialect`](crate::Dialect)
    /// describes binary and prefix operators only, so no format can reach a conditional through
    /// [`parse_expression`](crate::parse_expression). A format whose grammar defines a conditional
    /// operator — MaBoSS does — parses it with its own parser and builds this variant by hand,
    /// through [`Expression::conditional`].
    ///
    /// A conditional binds looser than every operator of every dialect: the printer parenthesises
    /// it wherever it stands as an operand, and in the `condition` position of another conditional,
    /// while the two branches never need parentheses (a branch is a whole expression).
    Conditional {
        /// The condition, tested for truth.
        condition: Box<Expression>,
        /// The value when the condition holds.
        on_true: Box<Expression>,
        /// The value when the condition does not hold.
        on_false: Box<Expression>,
    },
}

impl Expression {
    /// An identifier written `name` at `span`.
    pub fn identifier(name: impl Into<String>, span: Span) -> Self {
        Expression::Identifier {
            name: name.into(),
            span,
        }
    }

    /// A numeric literal written `text` at `span`.
    pub fn literal(text: impl Into<String>, span: Span) -> Self {
        Expression::Literal {
            text: text.into(),
            span,
        }
    }

    /// A call `name(arguments)`. The span of the result covers the arguments.
    pub fn call(name: impl Into<String>, arguments: Vec<Expression>, span: Span) -> Self {
        Expression::Call {
            name: name.into(),
            arguments,
            span,
        }
    }

    /// The operator `operator` applied to `operand`.
    pub fn prefix(operator: impl Into<String>, operand: Expression) -> Self {
        Expression::Prefix {
            operator: operator.into(),
            operand: Box::new(operand),
        }
    }

    /// The operator `operator` applied to `left` and `right`.
    pub fn infix(left: Expression, operator: impl Into<String>, right: Expression) -> Self {
        Expression::Infix {
            left: Box::new(left),
            operator: operator.into(),
            right: Box::new(right),
        }
    }

    /// The conditional `condition ? on_true : on_false`.
    pub fn conditional(condition: Expression, on_true: Expression, on_false: Expression) -> Self {
        Expression::Conditional {
            condition: Box::new(condition),
            on_true: Box::new(on_true),
            on_false: Box::new(on_false),
        }
    }

    /// The range of bytes this expression was read from. For a compound expression it covers
    /// all of its operands.
    ///
    /// The walk to the leftmost and rightmost operand is iterative, so the method is safe on a
    /// chain of a hundred thousand operators.
    pub fn span(&self) -> Span {
        match self {
            Expression::Identifier { span, .. }
            | Expression::Literal { span, .. }
            | Expression::Call { span, .. } => *span,
            Expression::Prefix { operand, .. } => span_of_subtree(operand),
            Expression::Infix { left, right, .. } => {
                let start = leftmost_operand(left).span().start();
                let end = rightmost_operand(right).span().end();
                Span::new(start, end)
            }
            Expression::Conditional {
                condition,
                on_false,
                ..
            } => {
                let start = leftmost_operand(condition).span().start();
                let end = rightmost_operand(on_false).span().end();
                Span::new(start, end)
            }
        }
    }
}

/// The span of a subtree, computed without recursion into deep chains: the leftmost operand
/// decides the start, the rightmost operand the end.
fn span_of_subtree(node: &Expression) -> Span {
    let start = leftmost_operand(node).span().start();
    let end = rightmost_operand(node).span().end();
    Span::new(start, end)
}

/// The leftmost leaf of a subtree, following left operands. A prefix operator does not extend
/// the left boundary of its operand, so the walk goes through it.
fn leftmost_operand(mut node: &Expression) -> &Expression {
    loop {
        match node {
            Expression::Infix { left, .. } => node = left,
            Expression::Prefix { operand, .. } => node = operand,
            Expression::Conditional { condition, .. } => node = condition,
            _ => return node,
        }
    }
}

/// The rightmost leaf of a subtree, following right operands, prefix operands and the last
/// argument of a call.
fn rightmost_operand(mut node: &Expression) -> &Expression {
    loop {
        match node {
            Expression::Infix { right, .. } => node = right,
            Expression::Prefix { operand, .. } => node = operand,
            Expression::Call { arguments, .. } => match arguments.last() {
                Some(last) => node = last,
                None => return node,
            },
            Expression::Conditional { on_false, .. } => node = on_false,
            _ => return node,
        }
    }
}

/// A cheap leaf that stands in for a subtree while it is being detached or rebuilt.
fn placeholder() -> Expression {
    Expression::Literal {
        text: String::new(),
        span: Span::new(0, 0),
    }
}

/// Moves the children of `node` into `out`, leaving cheap placeholders behind, so that dropping
/// `node` afterwards cannot recurse into its (now empty) child slots.
fn detach_children(node: &mut Expression, out: &mut Vec<Expression>) {
    match node {
        Expression::Identifier { .. } | Expression::Literal { .. } => {}
        Expression::Call { arguments, .. } => out.append(arguments),
        Expression::Prefix { operand, .. } => {
            let taken = std::mem::replace(operand, Box::new(placeholder()));
            out.push(*taken);
        }
        Expression::Infix { left, right, .. } => {
            let taken_left = std::mem::replace(left, Box::new(placeholder()));
            let taken_right = std::mem::replace(right, Box::new(placeholder()));
            out.push(*taken_left);
            out.push(*taken_right);
        }
        Expression::Conditional {
            condition,
            on_true,
            on_false,
        } => {
            let taken_condition = std::mem::replace(condition, Box::new(placeholder()));
            let taken_on_true = std::mem::replace(on_true, Box::new(placeholder()));
            let taken_on_false = std::mem::replace(on_false, Box::new(placeholder()));
            out.push(*taken_condition);
            out.push(*taken_on_true);
            out.push(*taken_on_false);
        }
    }
}

impl Drop for Expression {
    /// Drops the whole subtree without recursion: the children are detached into an explicit
    /// work list, and each detached node is dropped only after its own children are gone. A
    /// chain of a hundred thousand operators therefore cannot overflow the stack here.
    fn drop(&mut self) {
        let mut pending: Vec<Expression> = Vec::new();
        detach_children(self, &mut pending);
        while let Some(mut node) = pending.pop() {
            detach_children(&mut node, &mut pending);
            // `node` now holds only placeholders; dropping it is shallow work.
        }
    }
}

impl Clone for Expression {
    fn clone(&self) -> Self {
        // Breadth-first order of the nodes, and for each node the range of its children in
        // that order. Children always come after their parent in this order.
        let mut nodes: Vec<&Expression> = vec![self];
        let mut child_ranges: Vec<(usize, usize)> = Vec::new();
        let mut i = 0;
        while i < nodes.len() {
            let start = nodes.len();
            match nodes[i] {
                Expression::Identifier { .. } | Expression::Literal { .. } => {}
                Expression::Call { arguments, .. } => nodes.extend(arguments.iter()),
                Expression::Prefix { operand, .. } => nodes.push(operand),
                Expression::Infix { left, right, .. } => {
                    nodes.push(left);
                    nodes.push(right);
                }
                Expression::Conditional {
                    condition,
                    on_true,
                    on_false,
                } => {
                    nodes.push(condition);
                    nodes.push(on_true);
                    nodes.push(on_false);
                }
            }
            child_ranges.push((start, nodes.len() - start));
            i += 1;
        }

        // Rebuild in reverse: a child always has a larger index than its parent, so it is
        // already built when the parent is. `built` is indexed by node index, not by the order
        // the nodes are built in.
        let mut built: Vec<Expression> = Vec::with_capacity(nodes.len());
        for _ in 0..nodes.len() {
            built.push(placeholder());
        }
        for i in (0..nodes.len()).rev() {
            let (start, count) = child_ranges[i];
            let built_node = match nodes[i] {
                Expression::Identifier { name, span } => Expression::Identifier {
                    name: name.clone(),
                    span: *span,
                },
                Expression::Literal { text, span } => Expression::Literal {
                    text: text.clone(),
                    span: *span,
                },
                Expression::Call { name, span, .. } => {
                    let mut arguments = Vec::with_capacity(count);
                    for slot in &mut built[start..start + count] {
                        arguments.push(std::mem::replace(slot, placeholder()));
                    }
                    Expression::Call {
                        name: name.clone(),
                        arguments,
                        span: *span,
                    }
                }
                Expression::Prefix { operator, .. } => {
                    let operand = std::mem::replace(&mut built[start], placeholder());
                    Expression::Prefix {
                        operator: operator.clone(),
                        operand: Box::new(operand),
                    }
                }
                Expression::Infix {
                    left: _,
                    operator,
                    right: _,
                } => {
                    let left = std::mem::replace(&mut built[start], placeholder());
                    let right = std::mem::replace(&mut built[start + 1], placeholder());
                    Expression::Infix {
                        left: Box::new(left),
                        operator: operator.clone(),
                        right: Box::new(right),
                    }
                }
                Expression::Conditional {
                    condition: _,
                    on_true: _,
                    on_false: _,
                } => {
                    let condition = std::mem::replace(&mut built[start], placeholder());
                    let on_true = std::mem::replace(&mut built[start + 1], placeholder());
                    let on_false = std::mem::replace(&mut built[start + 2], placeholder());
                    Expression::Conditional {
                        condition: Box::new(condition),
                        on_true: Box::new(on_true),
                        on_false: Box::new(on_false),
                    }
                }
            };
            built[i] = built_node;
        }

        // `built[0]` is the clone of the root; the rest are empty shells whose children were
        // moved into their parents, and drop without recursion.
        built.swap_remove(0)
    }
}

impl PartialEq for Expression {
    /// Structural equality: the same shape, names, operators and literal texts. Spans are not
    /// compared. The comparison walks both trees with an explicit stack of pairs, so a chain of
    /// a hundred thousand operators cannot overflow the stack.
    fn eq(&self, other: &Self) -> bool {
        let mut pending: Vec<(&Expression, &Expression)> = vec![(self, other)];
        while let Some((a, b)) = pending.pop() {
            let same = match (a, b) {
                (
                    Expression::Identifier { name: x, .. },
                    Expression::Identifier { name: y, .. },
                ) => x == y,
                (Expression::Literal { text: x, .. }, Expression::Literal { text: y, .. }) => {
                    x == y
                }
                (
                    Expression::Call {
                        name: x,
                        arguments: xs,
                        ..
                    },
                    Expression::Call {
                        name: y,
                        arguments: ys,
                        ..
                    },
                ) => {
                    if x != y || xs.len() != ys.len() {
                        false
                    } else {
                        pending.extend(xs.iter().zip(ys.iter()));
                        true
                    }
                }
                (
                    Expression::Prefix {
                        operator: x,
                        operand: p,
                        ..
                    },
                    Expression::Prefix {
                        operator: y,
                        operand: q,
                        ..
                    },
                ) => {
                    if x != y {
                        false
                    } else {
                        pending.push((p, q));
                        true
                    }
                }
                (
                    Expression::Infix {
                        left: p,
                        operator: x,
                        right: q,
                        ..
                    },
                    Expression::Infix {
                        left: r,
                        operator: y,
                        right: s,
                        ..
                    },
                ) => {
                    if x != y {
                        false
                    } else {
                        pending.push((p, r));
                        pending.push((q, s));
                        true
                    }
                }
                (
                    Expression::Conditional {
                        condition: p,
                        on_true: q,
                        on_false: r,
                    },
                    Expression::Conditional {
                        condition: s,
                        on_true: t,
                        on_false: u,
                    },
                ) => {
                    pending.push((p, s));
                    pending.push((q, t));
                    pending.push((r, u));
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

impl Eq for Expression {}

impl Hash for Expression {
    /// Hashes the same data as [`PartialEq`] compares, and in the same order (pre-order), so
    /// equal expressions always get equal hashes. The walk is iterative, like the comparison.
    fn hash<H: Hasher>(&self, state: &mut H) {
        let mut pending: Vec<&Expression> = vec![self];
        while let Some(node) = pending.pop() {
            std::mem::discriminant(node).hash(state);
            match node {
                Expression::Identifier { name, .. } => name.hash(state),
                Expression::Literal { text, .. } => text.hash(state),
                Expression::Call {
                    name, arguments, ..
                } => {
                    name.hash(state);
                    arguments.len().hash(state);
                    for argument in arguments.iter().rev() {
                        pending.push(argument);
                    }
                }
                Expression::Prefix { operator, operand } => {
                    operator.hash(state);
                    pending.push(operand);
                }
                Expression::Infix {
                    left,
                    operator,
                    right,
                } => {
                    operator.hash(state);
                    // Pushed in reverse so that `left` is popped (and hashed) first.
                    pending.push(right);
                    pending.push(left);
                }
                Expression::Conditional {
                    condition,
                    on_true,
                    on_false,
                } => {
                    // Pushed in reverse so that `condition` is popped (and hashed) first.
                    pending.push(on_false);
                    pending.push(on_true);
                    pending.push(condition);
                }
            }
        }
    }
}

/// One piece of the `Debug` output: either text to write, or a node to descend into. Owned
/// strings are used where quoting or formatting is needed; borrowed ones for the fixed parts.
enum DebugPiece<'a> {
    Text(Cow<'a, str>),
    Node(&'a Expression),
}

impl std::fmt::Debug for Expression {
    /// A compact structural form, written iteratively so that a deep expression cannot overflow
    /// the stack:
    ///
    /// ```text
    /// Infix("&", Identifier("a", 0..1), Prefix("!", Identifier("b", 8..9)))
    /// ```
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut pending: Vec<DebugPiece<'_>> = vec![DebugPiece::Node(self)];
        while let Some(piece) = pending.pop() {
            match piece {
                DebugPiece::Text(text) => f.write_str(&text)?,
                DebugPiece::Node(node) => match node {
                    Expression::Identifier { name, span } => {
                        pending.push(DebugPiece::Text(Cow::Borrowed(")")));
                        pending.push(DebugPiece::Text(Cow::Owned(format!(
                            "{}..{}",
                            span.start(),
                            span.end()
                        ))));
                        pending.push(DebugPiece::Text(Cow::Borrowed(", ")));
                        pending.push(DebugPiece::Text(Cow::Owned(format!("{name:?}"))));
                        pending.push(DebugPiece::Text(Cow::Borrowed("Identifier(")));
                    }
                    Expression::Literal { text, span } => {
                        pending.push(DebugPiece::Text(Cow::Borrowed(")")));
                        pending.push(DebugPiece::Text(Cow::Owned(format!(
                            "{}..{}",
                            span.start(),
                            span.end()
                        ))));
                        pending.push(DebugPiece::Text(Cow::Borrowed(", ")));
                        pending.push(DebugPiece::Text(Cow::Owned(format!("{text:?}"))));
                        pending.push(DebugPiece::Text(Cow::Borrowed("Literal(")));
                    }
                    Expression::Call {
                        name, arguments, ..
                    } => {
                        pending.push(DebugPiece::Text(Cow::Borrowed(")")));
                        for (index, argument) in arguments.iter().enumerate().rev() {
                            pending.push(DebugPiece::Node(argument));
                            if index + 1 < arguments.len() {
                                pending.push(DebugPiece::Text(Cow::Borrowed(", ")));
                            }
                        }
                        if !arguments.is_empty() {
                            pending.push(DebugPiece::Text(Cow::Borrowed(", ")));
                        }
                        pending.push(DebugPiece::Text(Cow::Owned(format!("{name:?}"))));
                        pending.push(DebugPiece::Text(Cow::Borrowed("Call(")));
                    }
                    Expression::Prefix { operator, operand } => {
                        pending.push(DebugPiece::Text(Cow::Borrowed(")")));
                        pending.push(DebugPiece::Node(operand));
                        pending.push(DebugPiece::Text(Cow::Borrowed(", ")));
                        pending.push(DebugPiece::Text(Cow::Owned(format!("{operator:?}"))));
                        pending.push(DebugPiece::Text(Cow::Borrowed("Prefix(")));
                    }
                    Expression::Infix {
                        left,
                        operator,
                        right,
                    } => {
                        pending.push(DebugPiece::Text(Cow::Borrowed(")")));
                        pending.push(DebugPiece::Node(right));
                        pending.push(DebugPiece::Text(Cow::Borrowed(", ")));
                        pending.push(DebugPiece::Node(left));
                        pending.push(DebugPiece::Text(Cow::Borrowed(", ")));
                        pending.push(DebugPiece::Text(Cow::Owned(format!("{operator:?}"))));
                        pending.push(DebugPiece::Text(Cow::Borrowed("Infix(")));
                    }
                    Expression::Conditional {
                        condition,
                        on_true,
                        on_false,
                    } => {
                        pending.push(DebugPiece::Text(Cow::Borrowed(")")));
                        pending.push(DebugPiece::Node(on_false));
                        pending.push(DebugPiece::Text(Cow::Borrowed(", ")));
                        pending.push(DebugPiece::Node(on_true));
                        pending.push(DebugPiece::Text(Cow::Borrowed(", ")));
                        pending.push(DebugPiece::Node(condition));
                        pending.push(DebugPiece::Text(Cow::Borrowed("Conditional(")));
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
    use crate::{Associativity, Dialect, Operator};

    fn leaf(name: &str) -> Expression {
        Expression::identifier(name, Span::new(0, name.len()))
    }

    #[test]
    fn structural_equality_ignores_spans() {
        let a = Expression::identifier("a", Span::new(0, 1));
        let b = Expression::identifier("a", Span::new(99, 100));
        assert_eq!(a, b);
        assert_eq!(
            Expression::infix(a.clone(), "&", leaf("b")),
            Expression::infix(b, "&", leaf("b")),
        );
        assert_ne!(
            Expression::infix(leaf("a"), "&", leaf("b")),
            Expression::infix(leaf("a"), "|", leaf("b")),
        );
        assert_ne!(leaf("a"), leaf("b"));
        assert_ne!(
            Expression::identifier("a", Span::new(0, 1)),
            Expression::literal("a", Span::new(0, 1)),
        );
    }

    #[test]
    fn hash_matches_equality() {
        let x = Expression::infix(leaf("a"), "&", Expression::prefix("!", leaf("b")));
        let y = Expression::infix(leaf("a"), "&", Expression::prefix("!", leaf("b")));
        let mut hx = std::collections::hash_map::DefaultHasher::new();
        let mut hy = std::collections::hash_map::DefaultHasher::new();
        x.hash(&mut hx);
        y.hash(&mut hy);
        assert_eq!(hx.finish(), hy.finish());
    }

    #[test]
    fn debug_is_structural() {
        let e = Expression::infix(leaf("a"), "&", Expression::prefix("!", leaf("b")));
        assert_eq!(
            format!("{e:?}"),
            r#"Infix("&", Identifier("a", 0..1), Prefix("!", Identifier("b", 0..1)))"#
        );
    }

    #[test]
    fn clone_preserves_shape_and_spans() {
        let e = Expression::infix(
            leaf("a"),
            "&",
            Expression::call("f", vec![leaf("b")], Span::new(0, 0)),
        );
        let c = e.clone();
        assert_eq!(e, c);
        assert_eq!(e.span(), c.span());
    }

    #[test]
    fn drop_of_a_deep_chain_does_not_recurse() {
        // A right-associative chain built through the parser lives in the parser tests; here a
        // deep tree is built iteratively and must drop without recursion. The chain is deep
        // enough that a recursive drop would overflow a default stack.
        let count = 200_000;
        let mut root = leaf("a");
        for _ in 0..count {
            root = Expression::infix(root, "&", leaf("a"));
        }
        // Building `root` above is itself iterative in effect only because each step is a
        // single `infix` call; the drop below is the part under test.
        drop(root);
    }

    #[test]
    fn conditional_equality_hash_and_debug_ignore_spans_and_match_each_other() {
        let x = Expression::conditional(
            leaf("c"),
            leaf("a"),
            Expression::conditional(leaf("d"), leaf("b"), leaf("e")),
        );
        let y = Expression::conditional(
            leaf("c"),
            leaf("a"),
            Expression::conditional(leaf("d"), leaf("b"), leaf("e")),
        );
        assert_eq!(x, y);
        let mut hx = std::collections::hash_map::DefaultHasher::new();
        let mut hy = std::collections::hash_map::DefaultHasher::new();
        x.hash(&mut hx);
        y.hash(&mut hy);
        assert_eq!(hx.finish(), hy.finish());
        assert_ne!(x, Expression::conditional(leaf("c"), leaf("a"), leaf("e")));
        assert!(format!("{x:?}").starts_with("Conditional("));
    }

    #[test]
    fn a_deep_conditional_chain_survives_clone_compare_hash_debug_and_drop() {
        // The same threat as a deep infix chain: a hundred thousand nested conditionals must not
        // touch the stack in any of the trait implementations.
        let count = 100_000;
        let mut root = leaf("base");
        for _ in 0..count {
            root = Expression::conditional(leaf("c"), leaf("t"), root);
        }
        let cloned = root.clone();
        assert_eq!(root, cloned);
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        cloned.hash(&mut hasher);
        let _ = hasher.finish();
        let debug = format!("{cloned:?}");
        assert!(debug.contains("Conditional"));
        // The span walks to the outermost condition and the innermost `base`.
        assert_eq!(root.span(), cloned.span());
        drop(root);
    }

    #[test]
    fn the_printer_parenthesises_a_conditional_only_where_the_grammar_needs_it() {
        let dialect = Dialect::builder()
            .with_operator(Operator::binary("&", 1, Associativity::Right))
            .build()
            .expect("valid");
        let print = |e: &Expression| dialect.print_expression(e);

        // A bare conditional prints as written.
        assert_eq!(
            print(&Expression::conditional(leaf("c"), leaf("a"), leaf("b"))),
            "c ? a : b"
        );
        // The branches are whole expressions: nested conditionals need no parentheses there.
        assert_eq!(
            print(&Expression::conditional(
                leaf("c"),
                Expression::conditional(leaf("d"), leaf("e"), leaf("f")),
                Expression::conditional(leaf("g"), leaf("h"), leaf("i")),
            )),
            "c ? d ? e : f : g ? h : i"
        );
        // As the operand of an operator, and as the condition of another conditional, the
        // parentheses are the ones the tree needs.
        assert_eq!(
            print(&Expression::infix(
                Expression::conditional(leaf("c"), leaf("a"), leaf("b")),
                "&",
                leaf("d"),
            )),
            "(c ? a : b) & d"
        );
        assert_eq!(
            print(&Expression::conditional(
                Expression::conditional(leaf("c"), leaf("a"), leaf("b")),
                leaf("d"),
                leaf("e"),
            )),
            "(c ? a : b) ? d : e"
        );
    }
}
