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
                },
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
