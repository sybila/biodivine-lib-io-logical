use crate::span::Span;
use std::hash::{Hash, Hasher};

/// A parsed expression: variables and constants, operators and function calls.
///
/// The parser of this library builds expressions according to a [`Dialect`](crate::Dialect), and
/// the constructors below build them by hand. Two expressions are **equal** when they have the
/// same shape and the same names, operators and literal texts. The source spans are not compared,
/// so an expression equals the result of parsing its own printed form.
///
/// # Chains of `and` and `or`
///
/// The operators for "and" and "or" take any number of operands: `a & b & c` is one
/// [`Expression::Nary`] with three operands. How the operands are grouped has no effect on the
/// value, so it is not a part of the expression: `(a & b) & c` and `a & (b & c)` give the same
/// result. All other operators have two operands ([`Expression::Infix`]), because their grouping
/// can matter.
///
/// # Depth
///
/// The depth of a parsed expression is at most [`Expression::MAX_DEPTH`], however long the text
/// is. A function that walks through an expression can therefore use ordinary recursion, as all
/// methods of this type do. The constructors do not check the depth, so code that builds
/// expressions in a loop must take care of it.
///
/// # Example
///
/// ```
/// use biodivine_lib_io_core::{Dialect, Expression, Operator, Span};
///
/// let [a, b, c] = ["a", "b", "c"].map(|name| Expression::identifier(name, Span::new(0, 1)));
/// let and = Expression::nary("&", [a, b, c]).expect("there is at least one operand");
///
/// let dialect = Dialect::builder()
///     .with_operator(Operator::nary("&", 1))
///     .build()
///     .expect("valid");
/// assert_eq!(dialect.print_expression(&and), "a & b & c");
/// ```
#[derive(Debug, Clone)]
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
        /// The range from the name to the closing parenthesis.
        span: Span,
    },
    /// An operator applied to the one operand that follows it: `!a`.
    Prefix {
        /// The operator symbol, exactly as written.
        operator: String,
        /// The operand.
        operand: Box<Expression>,
    },
    /// An operator applied to two operands: `a => b`, `x >= 2`.
    Infix {
        /// The left operand.
        left: Box<Expression>,
        /// The operator symbol, exactly as written.
        operator: String,
        /// The right operand.
        right: Box<Expression>,
    },
    /// An operator applied to two or more operands: `a & b & c`.
    ///
    /// No operand is an application of the same operator. The parser and [`Expression::nary`]
    /// guarantee it, and code that builds this variant directly should do the same: otherwise,
    /// the expression does not equal the result of parsing its printed form.
    Nary {
        /// The operator symbol, exactly as written.
        operator: String,
        /// The operands, in the order they were written.
        operands: Vec<Expression>,
    },
    /// A conditional expression: `condition ? on_true : on_false`. The value is `on_true` when
    /// `condition` holds and `on_false` otherwise.
    ///
    /// [`parse_expression`](crate::parse_expression) never builds this variant, because a
    /// [`Dialect`](crate::Dialect) has no conditional operator. A format that has one parses it
    /// with its own parser.
    ///
    /// A conditional binds looser than every operator, so the printer puts it in parentheses when
    /// it is an operand, or the `condition` of another conditional.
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
    /// The largest depth of an expression that the parser accepts.
    ///
    /// The depth is the largest number of operators and calls that contain each other: `a` has
    /// depth 0, `!a` and `a & b & c` have depth 1, and `!(a & b)` has depth 2. Parentheses alone
    /// add no depth.
    ///
    /// The limit is far above the depth of real models (less than 10), and low enough that a
    /// recursive function fits into the 2 MiB stack that Rust gives to a new thread.
    pub const MAX_DEPTH: usize = 500;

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

    /// A call `name(arguments)` at `span`, which covers the whole call.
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

    /// The operator `operator` applied to all `operands`.
    ///
    /// An operand that is an application of the same operator is replaced by its own operands. A
    /// single operand is returned as it is. The result is `None` when there are no operands,
    /// because the value of an empty chain depends on the operator.
    ///
    /// To build a long chain, pass all operands at once. Adding them one at a time can move the
    /// earlier operands repeatedly.
    ///
    /// ```
    /// use biodivine_lib_io_core::{Expression, Span};
    ///
    /// let [a, b, c] = ["a", "b", "c"].map(|name| Expression::identifier(name, Span::new(0, 1)));
    ///
    /// let nested = Expression::nary("|", [b.clone(), c.clone()]).unwrap();
    /// let chain = Expression::nary("|", [a.clone(), nested]);
    /// assert_eq!(chain, Expression::nary("|", [a.clone(), b, c]));
    ///
    /// assert_eq!(Expression::nary("|", [a.clone()]), Some(a));
    /// assert_eq!(Expression::nary("|", []), None);
    /// ```
    pub fn nary(
        operator: impl Into<String>,
        operands: impl IntoIterator<Item = Expression>,
    ) -> Option<Self> {
        let operator = operator.into();
        let mut flat = Vec::new();
        for operand in operands {
            match operand {
                Expression::Nary {
                    operator: inner,
                    operands,
                } if inner == operator => flat.extend(operands),
                other => flat.push(other),
            }
        }
        if flat.len() < 2 {
            return flat.pop();
        }
        Some(Expression::Nary {
            operator,
            operands: flat,
        })
    }

    /// The conditional `condition ? on_true : on_false`.
    pub fn conditional(condition: Expression, on_true: Expression, on_false: Expression) -> Self {
        Expression::Conditional {
            condition: Box::new(condition),
            on_true: Box::new(on_true),
            on_false: Box::new(on_false),
        }
    }

    /// The depth of this expression, as defined by [`Expression::MAX_DEPTH`].
    ///
    /// ```
    /// use biodivine_lib_io_core::{Expression, Span};
    ///
    /// let a = Expression::identifier("a", Span::new(0, 1));
    /// assert_eq!(a.depth(), 0);
    /// let and = Expression::nary("&", [a.clone(), a.clone(), Expression::prefix("!", a)]);
    /// assert_eq!(and.unwrap().depth(), 2);
    /// ```
    pub fn depth(&self) -> usize {
        match self {
            Expression::Identifier { .. } | Expression::Literal { .. } => 0,
            _ => 1 + self.children().map(Expression::depth).max().unwrap_or(0),
        }
    }

    /// The direct parts of this expression in the order they are written: the arguments of a
    /// call, the operands of an operator, or the three parts of a conditional.
    ///
    /// ```
    /// use biodivine_lib_io_core::{Expression, Span};
    ///
    /// fn count_identifiers(expression: &Expression) -> usize {
    ///     match expression {
    ///         Expression::Identifier { .. } => 1,
    ///         other => other.children().map(count_identifiers).sum(),
    ///     }
    /// }
    ///
    /// let a = Expression::identifier("a", Span::new(0, 1));
    /// let implies = Expression::infix(a.clone(), "=>", Expression::prefix("!", a));
    /// assert_eq!(count_identifiers(&implies), 2);
    /// ```
    pub fn children(&self) -> impl DoubleEndedIterator<Item = &Expression> {
        let (fixed, list): ([Option<&Expression>; 3], &[Expression]) = match self {
            Expression::Identifier { .. } | Expression::Literal { .. } => ([None; 3], &[]),
            Expression::Call { arguments, .. } => ([None; 3], arguments),
            Expression::Prefix { operand, .. } => ([Some(operand), None, None], &[]),
            Expression::Infix { left, right, .. } => ([Some(left), Some(right), None], &[]),
            Expression::Nary { operands, .. } => ([None; 3], operands),
            Expression::Conditional {
                condition,
                on_true,
                on_false,
            } => ([Some(condition), Some(on_true), Some(on_false)], &[]),
        };
        fixed.into_iter().flatten().chain(list)
    }

    /// The range of bytes this expression was read from. For an operator, it covers the operands,
    /// but not a prefix operator before them or the parentheses around them.
    pub fn span(&self) -> Span {
        Span::new(
            self.outermost_leaf(false).start(),
            self.outermost_leaf(true).end(),
        )
    }

    /// The span of the first or the last leaf or call.
    fn outermost_leaf(&self, last: bool) -> Span {
        if let Expression::Identifier { span, .. }
        | Expression::Literal { span, .. }
        | Expression::Call { span, .. } = self
        {
            return *span;
        }
        let mut children = self.children();
        let child = if last {
            children.next_back()
        } else {
            children.next()
        };
        // Only an `Nary` built by hand can have no operands.
        child.map_or(Span::new(0, 0), |child| child.outermost_leaf(last))
    }

    /// The name, the literal text or the operator of this node.
    fn text(&self) -> &str {
        match self {
            Expression::Identifier { name, .. } | Expression::Call { name, .. } => name,
            Expression::Literal { text, .. } => text,
            Expression::Prefix { operator, .. }
            | Expression::Infix { operator, .. }
            | Expression::Nary { operator, .. } => operator,
            Expression::Conditional { .. } => "?",
        }
    }
}

// The derived implementations would compare the spans as well.
impl PartialEq for Expression {
    fn eq(&self, other: &Self) -> bool {
        std::mem::discriminant(self) == std::mem::discriminant(other)
            && self.text() == other.text()
            && self.children().eq(other.children())
    }
}

impl Eq for Expression {}

impl Hash for Expression {
    fn hash<H: Hasher>(&self, state: &mut H) {
        std::mem::discriminant(self).hash(state);
        self.text().hash(state);
        self.children().count().hash(state);
        self.children().for_each(|child| child.hash(state));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::hash::DefaultHasher;

    fn leaf(name: &str) -> Expression {
        Expression::identifier(name, Span::new(0, name.len()))
    }

    fn hash(expression: &Expression) -> u64 {
        let mut hasher = DefaultHasher::new();
        expression.hash(&mut hasher);
        hasher.finish()
    }

    #[test]
    fn equality_and_hash_ignore_spans() {
        let build = |start: usize| {
            let id = |name: &str| Expression::identifier(name, Span::new(start, start + 1));
            let call = Expression::call("f", vec![id("a")], Span::new(start, start + 3));
            let chain = Expression::nary("&", [call, id("b"), id("c")]).unwrap();
            Expression::conditional(
                Expression::prefix("!", id("d")),
                Expression::infix(
                    id("e"),
                    ">=",
                    Expression::literal("1", Span::new(start, start)),
                ),
                chain,
            )
        };
        assert_eq!(build(0), build(7));
        assert_eq!(hash(&build(0)), hash(&build(7)));
    }

    #[test]
    fn different_expressions_are_not_equal() {
        let expressions = [
            leaf("a"),
            leaf("b"),
            Expression::literal("a", Span::new(0, 1)),
            Expression::call("a", vec![], Span::new(0, 1)),
            Expression::prefix("!", leaf("a")),
            Expression::infix(leaf("a"), "&", leaf("b")),
            Expression::infix(leaf("a"), "|", leaf("b")),
            Expression::infix(leaf("b"), "&", leaf("a")),
            Expression::nary("&", [leaf("a"), leaf("b")]).unwrap(),
            Expression::nary("&", [leaf("a"), leaf("b"), leaf("c")]).unwrap(),
            Expression::conditional(leaf("a"), leaf("b"), leaf("c")),
        ];
        for (i, left) in expressions.iter().enumerate() {
            for (j, right) in expressions.iter().enumerate() {
                assert_eq!(left == right, i == j, "{left:?} and {right:?}");
            }
        }
    }

    #[test]
    fn chains_are_flat() {
        let ab = Expression::nary("&", [leaf("a"), leaf("b")]).unwrap();
        let abc = Expression::nary("&", [ab.clone(), leaf("c")]).unwrap();
        assert_eq!(abc.children().count(), 3);
        // A different operator is an ordinary operand.
        let or = Expression::nary("|", [ab, leaf("c")]).unwrap();
        assert_eq!(or.children().count(), 2);
    }

    #[test]
    fn the_span_covers_all_operands() {
        let at = |start: usize| Expression::identifier("x", Span::new(start, start + 1));
        let chain = Expression::nary("&", [at(2), at(6), at(10)]).unwrap();
        assert_eq!(chain.span(), Span::new(2, 11));
        assert_eq!(Expression::prefix("!", at(4)).span(), Span::new(4, 5));
        assert_eq!(
            Expression::infix(at(1), "=>", chain).span(),
            Span::new(1, 11)
        );
        assert_eq!(
            Expression::conditional(at(0), at(4), at(8)).span(),
            Span::new(0, 9)
        );
        let empty = Expression::Nary {
            operator: "&".to_owned(),
            operands: Vec::new(),
        };
        assert_eq!(empty.span(), Span::new(0, 0));
    }
}
