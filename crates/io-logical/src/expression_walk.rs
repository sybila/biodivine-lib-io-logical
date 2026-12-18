//! Walking a format's expression tree into a [`Condition`], iteratively.
//!
//! Every format crate hands its update functions to the converters of this crate as
//! `biodivine-lib-io-core` expression trees. The three Boolean text formats spell the same ideas
//! differently — `.aeon` writes `!`, `&`, `|`, `^`, `=>`, `<=>` and uninterpreted calls, `.bnet`
//! writes `!`, `&`, `|`, `=>` and the defined functions `all`, `any`, `maj`, `sumgt`, `sumlt`,
//! BooleanNet writes the words `not`, `and`, `or` and the reserved names `True`, `False`,
//! `Random` — so each format brings its own *handler* that says what each identifier, literal,
//! operator and call means. This module walks the tree once and delegates those decisions to the
//! handler.
//!
//! # Why the walk is iterative
//!
//! A corpus line can be a chain of a hundred thousand operators (`.aeon` groups binary operators
//! to the right, so a long chain is a tree a hundred thousand deep). A recursive walk would
//! overflow the stack, and no code path may (the workspace rule: input from a file never aborts
//! the process). The walk below therefore keeps an explicit task stack; [`Condition`] itself is
//! built and dropped iteratively too, so the whole conversion is stack-safe.
//!
//! # Errors and reports
//!
//! A handler decision is one of three things: a [`Condition`], a *rewrite* that keeps the
//! semantics but changes the shape (recorded as a [`ReportEntry`], e.g. expanding `^`), or a hard
//! problem that would change the dynamics (an error, e.g. a `.bnet` `sumgt` whose numeric
//! threshold has no condition to become). The walk collects every hard problem it meets — it does
//! not stop at the first — by substituting a placeholder condition and carrying on, so a caller
//! sees all of them at once, as the diagnostic rules require.

use biodivine_lib_io_core::Expression;

use crate::condition::{ComparisonOperator, Condition};
use crate::conversion::ReportEntry;
use crate::name::{Level, VariableName};

// The expression-to-condition walk belongs to the three Boolean text formats; the
// condition-to-expression build below is shared with the MaBoSS converter.
#[cfg(any(feature = "aeon", feature = "bnet", feature = "booleannet"))]
/// One decision a format makes about a node of its expression tree.
///
/// Each method returns the [`Condition`] the node means, or an `Err` with the [`ReportEntry`] of
/// a problem that would change the dynamics. A format that rewrites a node without changing its
/// meaning (expanding an operator the common model lacks) records a report entry of its own and
/// returns the rewritten condition; it does not use `Err` for those.
pub(crate) trait NodeHandler {
    /// An identifier: a variable, a named constant, or a function reference, depending on the
    /// format.
    fn identifier(&mut self, name: &str) -> Result<Condition, ReportEntry>;

    /// A numeric literal, where the format has them.
    fn literal(&mut self, text: &str) -> Result<Condition, ReportEntry>;

    /// A prefix operator applied to `operand`.
    fn prefix(&mut self, operator: &str, operand: Condition) -> Result<Condition, ReportEntry>;

    /// An infix operator applied to `left` and `right`.
    fn infix(
        &mut self,
        operator: &str,
        left: Condition,
        right: Condition,
    ) -> Result<Condition, ReportEntry>;

    /// A call of a named function with the mapped `arguments`.
    fn call(&mut self, name: &str, arguments: Vec<Condition>) -> Result<Condition, ReportEntry>;
}

/// One unit of work for the iterative walk.
#[cfg(any(feature = "aeon", feature = "bnet", feature = "booleannet"))]
enum Task<'a> {
    /// Visit a node of the expression tree.
    Visit(&'a Expression),
    /// Combine one already-built operand with a prefix operator.
    Prefix(&'a str),
    /// Combine two already-built operands with an infix operator.
    Infix(&'a str),
    /// Combine `count` already-built conditions with a call.
    Call {
        /// The function's name.
        name: &'a str,
        /// How many argument conditions sit on the output stack.
        count: usize,
    },
}

/// Walks `root` with `handler`, returning the condition it denotes and every hard problem met on
/// the way (empty when the whole tree mapped cleanly).
///
/// The walk is post-order over an explicit stack, so a chain of a hundred thousand operators is
/// as safe as a short one. When a handler returns an error, the error is collected and a
/// placeholder [`Condition::False`] stands in for that node, so the walk continues and reports
/// every problem rather than only the first.
#[cfg(any(feature = "aeon", feature = "bnet", feature = "booleannet"))]
pub(crate) fn walk<H: NodeHandler + ?Sized>(
    root: &Expression,
    handler: &mut H,
) -> (Condition, Vec<ReportEntry>) {
    let mut errors: Vec<ReportEntry> = Vec::new();
    let mut stack: Vec<Task<'_>> = vec![Task::Visit(root)];
    // The conditions of the nodes that are fully mapped, in post-order; a combine task pops its
    // operands from here.
    let mut built: Vec<Condition> = Vec::new();

    while let Some(task) = stack.pop() {
        match task {
            Task::Visit(expression) => match expression {
                Expression::Identifier { name, .. } => match handler.identifier(name) {
                    Ok(condition) => built.push(condition),
                    Err(error) => {
                        errors.push(error);
                        built.push(Condition::False);
                    }
                },
                Expression::Literal { text, .. } => match handler.literal(text) {
                    Ok(condition) => built.push(condition),
                    Err(error) => {
                        errors.push(error);
                        built.push(Condition::False);
                    }
                },
                Expression::Prefix { operator, operand } => {
                    stack.push(Task::Prefix(operator));
                    stack.push(Task::Visit(operand));
                }
                Expression::Infix {
                    left,
                    operator,
                    right,
                } => {
                    stack.push(Task::Infix(operator));
                    stack.push(Task::Visit(right));
                    stack.push(Task::Visit(left));
                }
                Expression::Call {
                    name, arguments, ..
                } => {
                    stack.push(Task::Call {
                        name,
                        count: arguments.len(),
                    });
                    for argument in arguments {
                        stack.push(Task::Visit(argument));
                    }
                }
                // The dialects of the three Boolean formats have no conditional, so a parsed
                // expression never holds one; the branch keeps the walk total for a hand-built
                // tree and reports the problem rather than dropping it silently.
                Expression::Conditional { .. } => {
                    errors.push(ReportEntry::new(
                        "conditional-expression",
                        None,
                        "the update function holds a conditional expression; no grammar of the \
                         Boolean formats has a conditional operator",
                    ));
                    built.push(Condition::False);
                }
            },
            Task::Prefix(operator) => {
                let operand = built.pop().unwrap_or(Condition::False);
                match handler.prefix(operator, operand) {
                    Ok(condition) => built.push(condition),
                    Err(error) => {
                        errors.push(error);
                        built.push(Condition::False);
                    }
                }
            }
            Task::Infix(operator) => {
                let right = built.pop().unwrap_or(Condition::False);
                let left = built.pop().unwrap_or(Condition::False);
                match handler.infix(operator, left, right) {
                    Ok(condition) => built.push(condition),
                    Err(error) => {
                        errors.push(error);
                        built.push(Condition::False);
                    }
                }
            }
            Task::Call { name, count } => {
                // The arguments were pushed in source order, so the deepest (last) is visited
                // first and ends up deepest on the stack; popping yields them in source order.
                let mut arguments = Vec::with_capacity(count);
                for _ in 0..count {
                    arguments.push(built.pop().unwrap_or(Condition::False));
                }
                match handler.call(name, arguments) {
                    Ok(condition) => built.push(condition),
                    Err(error) => {
                        errors.push(error);
                        built.push(Condition::False);
                    }
                }
            }
        }
    }

    // A well-formed tree leaves exactly one condition: the root's.
    let condition = built.pop().unwrap_or(Condition::False);
    (condition, errors)
}
// ---------------------------------------------------------------------------
// The reverse direction: build an expression tree from a condition.
// ---------------------------------------------------------------------------

#[cfg(any(
    feature = "aeon",
    feature = "bnet",
    feature = "booleannet",
    feature = "maboss"
))]
/// One decision a format makes about a node of a [`Condition`] when writing it out.
///
/// Each method returns the [`Expression`] the node becomes in the target format, or an `Err`
/// with the [`ReportEntry`] of a problem: a node the format cannot express without changing the
/// dynamics (a comparison of a multi-valued variable, a call of a function the format does not
/// have). The walk collects every problem it meets rather than stopping at the first.
pub(crate) trait ConditionBuilder {
    /// The condition that is always true.
    fn build_true(&mut self) -> Result<Expression, ReportEntry>;

    /// The condition that is always false.
    fn build_false(&mut self) -> Result<Expression, ReportEntry>;

    /// The comparison `variable operator level`.
    fn build_comparison(
        &mut self,
        variable: &VariableName,
        operator: ComparisonOperator,
        level: Level,
    ) -> Result<Expression, ReportEntry>;

    /// The negation of `operand`.
    fn build_not(&mut self, operand: Expression) -> Result<Expression, ReportEntry>;

    /// The conjunction of `parts`, which the implementation folds with the format's own
    /// conjunction operator and associativity.
    fn build_and(&mut self, parts: Vec<Expression>) -> Result<Expression, ReportEntry>;

    /// The disjunction of `parts`, folded as [`ConditionBuilder::build_and`] is.
    fn build_or(&mut self, parts: Vec<Expression>) -> Result<Expression, ReportEntry>;

    /// The call of the uninterpreted function `name` with the `arguments`.
    fn build_call(
        &mut self,
        name: &str,
        arguments: Vec<Expression>,
    ) -> Result<Expression, ReportEntry>;
}

/// One unit of work for the condition-to-expression build.
#[cfg(any(
    feature = "aeon",
    feature = "bnet",
    feature = "booleannet",
    feature = "maboss"
))]
enum BuildTask<'a> {
    /// Visit a node of the condition tree.
    Visit(&'a Condition),
    /// Combine one already-built expression with a negation.
    Not,
    /// Combine `count` already-built expressions with a conjunction.
    And {
        /// How many operand expressions sit on the output stack.
        count: usize,
    },
    /// Combine `count` already-built expressions with a disjunction.
    Or {
        /// How many operand expressions sit on the output stack.
        count: usize,
    },
    /// Combine `count` already-built expressions with a call.
    Call {
        /// The function's name.
        name: &'a str,
        /// How many argument expressions sit on the output stack.
        count: usize,
    },
}

/// Builds the expression that `condition` denotes with `builder`, returning the expression and
/// every problem met on the way (empty when the whole condition mapped cleanly).
///
/// The build is post-order over an explicit stack, so a condition a hundred thousand operators
/// deep is as safe as a short one. A problem substitutes a placeholder expression and the build
/// carries on, so a caller sees every problem at once.
#[cfg(any(
    feature = "aeon",
    feature = "bnet",
    feature = "booleannet",
    feature = "maboss"
))]
pub(crate) fn build_condition<B: ConditionBuilder + ?Sized>(
    condition: &Condition,
    builder: &mut B,
) -> (Expression, Vec<ReportEntry>) {
    let mut errors: Vec<ReportEntry> = Vec::new();
    let mut stack: Vec<BuildTask<'_>> = vec![BuildTask::Visit(condition)];
    let mut built: Vec<Expression> = Vec::new();

    // A placeholder that keeps the output stack balanced when a node fails to build; it is
    // discarded together with the error.
    let placeholder = || Expression::identifier("false", biodivine_lib_io_core::Span::new(0, 5));

    while let Some(task) = stack.pop() {
        match task {
            BuildTask::Visit(node) => match node {
                Condition::True => match builder.build_true() {
                    Ok(expression) => built.push(expression),
                    Err(error) => {
                        errors.push(error);
                        built.push(placeholder());
                    }
                },
                Condition::False => match builder.build_false() {
                    Ok(expression) => built.push(expression),
                    Err(error) => {
                        errors.push(error);
                        built.push(placeholder());
                    }
                },
                Condition::Comparison {
                    variable,
                    operator,
                    level,
                } => match builder.build_comparison(variable, *operator, *level) {
                    Ok(expression) => built.push(expression),
                    Err(error) => {
                        errors.push(error);
                        built.push(placeholder());
                    }
                },
                Condition::Not(inner) => {
                    stack.push(BuildTask::Not);
                    stack.push(BuildTask::Visit(inner));
                }
                Condition::And(conditions) => {
                    stack.push(BuildTask::And {
                        count: conditions.len(),
                    });
                    for child in conditions {
                        stack.push(BuildTask::Visit(child));
                    }
                }
                Condition::Or(conditions) => {
                    stack.push(BuildTask::Or {
                        count: conditions.len(),
                    });
                    for child in conditions {
                        stack.push(BuildTask::Visit(child));
                    }
                }
                Condition::Call {
                    function,
                    arguments,
                } => {
                    stack.push(BuildTask::Call {
                        name: function,
                        count: arguments.len(),
                    });
                    for argument in arguments {
                        stack.push(BuildTask::Visit(argument));
                    }
                }
            },
            BuildTask::Not => {
                let operand = built.pop().unwrap_or_else(placeholder);
                match builder.build_not(operand) {
                    Ok(expression) => built.push(expression),
                    Err(error) => {
                        errors.push(error);
                        built.push(placeholder());
                    }
                }
            }
            BuildTask::And { count } => {
                let parts = take_expressions(&mut built, count);
                match builder.build_and(parts) {
                    Ok(expression) => built.push(expression),
                    Err(error) => {
                        errors.push(error);
                        built.push(placeholder());
                    }
                }
            }
            BuildTask::Or { count } => {
                let parts = take_expressions(&mut built, count);
                match builder.build_or(parts) {
                    Ok(expression) => built.push(expression),
                    Err(error) => {
                        errors.push(error);
                        built.push(placeholder());
                    }
                }
            }
            BuildTask::Call { name, count } => {
                let arguments = take_expressions(&mut built, count);
                match builder.build_call(name, arguments) {
                    Ok(expression) => built.push(expression),
                    Err(error) => {
                        errors.push(error);
                        built.push(placeholder());
                    }
                }
            }
        }
    }

    let expression = built.pop().unwrap_or_else(placeholder);
    (expression, errors)
}

/// Pops `count` freshly built expressions off the output stack, in source order.
#[cfg(any(
    feature = "aeon",
    feature = "bnet",
    feature = "booleannet",
    feature = "maboss"
))]
fn take_expressions(built: &mut Vec<Expression>, count: usize) -> Vec<Expression> {
    let mut parts = Vec::with_capacity(count);
    for _ in 0..count {
        parts.push(built.pop().unwrap_or_else(|| {
            Expression::identifier("false", biodivine_lib_io_core::Span::new(0, 5))
        }));
    }
    parts
}

/// Collects the name of every identifier node in `expression`, in pre-order (left to right).
///
/// The `.bnet` format references input variables inside functions without giving them a rule of
/// their own, so its converter needs the full set of referenced names, not just the targets. The
/// walk is iterative, so a deep expression is as safe as a short one.
#[cfg(feature = "bnet")]
pub(crate) fn collect_identifiers(expression: &Expression) -> Vec<String> {
    let mut names = Vec::new();
    let mut stack: Vec<&Expression> = vec![expression];
    while let Some(node) = stack.pop() {
        match node {
            Expression::Identifier { name, .. } => names.push(name.clone()),
            Expression::Literal { .. } => {}
            Expression::Call { arguments, .. } => {
                // Reverse, so the first argument is popped first and the names stay left to right.
                for argument in arguments.iter().rev() {
                    stack.push(argument);
                }
            }
            Expression::Prefix { operand, .. } => stack.push(operand),
            Expression::Infix { left, right, .. } => {
                // Right first, so the left operand and its whole subtree come before it.
                stack.push(right);
                stack.push(left);
            }
            // No format's parser builds a conditional; the branch keeps the walk total.
            Expression::Conditional {
                condition,
                on_true,
                on_false,
            } => {
                stack.push(on_false);
                stack.push(on_true);
                stack.push(condition);
            }
        }
    }
    names
}
