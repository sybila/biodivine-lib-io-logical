use crate::diagnostic::{Diagnostic, Severity};
use crate::dialect::{Associativity, Dialect, Operator, OperatorKind};
use crate::expression::Expression;
use crate::input::TextInput;
use crate::parse_error::ParseError;
use crate::parsed::Parsed;
use crate::span::{Span, floor_boundary};
use crate::tokenizer::{Token, TokenKind, tokenize_prepared};
use std::collections::VecDeque;

/// Parses one expression from `input`, following the rules of `dialect`.
///
/// Parentheses can be nested without a limit, and a chain of an n-ary operator can have any
/// number of operands. Only the depth of the resulting expression is limited, to
/// [`Expression::MAX_DEPTH`].
///
/// # Errors
///
/// Returns a [`ParseError`] with every character that starts no token. When there are none, the
/// parser stops at the first problem and reports it. The only problem that can be reported more
/// than once is a missing closing parenthesis. All diagnostics carry a position.
///
/// # Example
///
/// ```
/// use biodivine_lib_io_core::{Dialect, Expression, Operator, parse_expression};
///
/// let dialect = Dialect::builder()
///     .with_operator(Operator::nary("&", 1))
///     .with_operator(Operator::prefix("!", 2))
///     .build()
///     .expect("valid");
///
/// let parsed = parse_expression(&dialect, "!a & (b & c)").expect("valid");
/// // `!` binds tighter than `&`, and the grouping of the operands of `&` is not kept.
/// assert_eq!(dialect.print_expression(parsed.value()), "!a & b & c");
/// ```
pub fn parse_expression(dialect: &Dialect, input: &str) -> Result<Parsed<Expression>, ParseError> {
    let input = TextInput::new(input);
    let whole = Span::new(0, input.text().len());
    parse_expression_at(dialect, &input, whole)
}

/// Parses one expression from the part of `input` that `span` covers.
///
/// This is the function for a parser that finds expressions inside a file. The spans of the
/// expression and the positions of the diagnostics refer to the whole input. A span that does not
/// fit the text is shortened to the part that does.
///
/// # Errors
///
/// Returns the same errors as [`parse_expression`].
///
/// # Example
///
/// ```
/// use biodivine_lib_io_core::{
///     Dialect, Operator, Position, Span, TextInput, parse_expression_at,
/// };
///
/// let dialect = Dialect::builder()
///     .with_operator(Operator::nary("&", 1))
///     .build()
///     .expect("valid");
///
/// let input = TextInput::new("x = a & b;\ny = c &;");
/// let first = parse_expression_at(&dialect, &input, Span::new(4, 9)).expect("valid");
/// assert_eq!(first.value().span().text(input.text()), Some("a & b"));
///
/// let error = parse_expression_at(&dialect, &input, Span::new(15, 18)).unwrap_err();
/// assert_eq!(error.first().position(), Position::new(2, 8));
/// ```
pub fn parse_expression_at(
    dialect: &Dialect,
    input: &TextInput,
    span: Span,
) -> Result<Parsed<Expression>, ParseError> {
    let end = floor_boundary(input.text(), span.end());
    let start = floor_boundary(input.text(), span.start());
    let tokens = tokenize_prepared(dialect, input, start, end)?;
    let parser = ExpressionParser {
        dialect,
        input,
        end,
        tokens: tokens.iter().copied(),
        values: Vec::new(),
        frames: Vec::new(),
    };
    let expression = parser.parse()?;
    Ok(Parsed::new(expression, Vec::new()))
}

/// Something that was opened and still waits for the expression after it.
enum Frame<'a> {
    /// An operator that waits for its last operand.
    Operator { operator: &'a Operator, span: Span },
    /// A `?` that waits for its `:`. The condition before it is a complete value.
    OnTrue { question: Span },
    /// A `:` that waits for the expression after it. The two expressions before it are complete
    /// values.
    OnFalse { question: Span },
    /// An open `(` that is not a call.
    Group { open: Span },
    /// An open call `name(`, with the arguments before the last comma.
    Call {
        name: Token,
        open: Span,
        arguments: Vec<Value>,
    },
}

/// A complete expression, together with its depth.
struct Value {
    tree: Tree,
    depth: usize,
}

enum Tree {
    /// The operands of an n-ary operator. More of them can follow on both sides, for example in
    /// `a & (b & (c & d))`, so they are in a queue.
    Chain {
        operator: String,
        operands: VecDeque<Expression>,
    },
    Other(Expression),
}

impl Value {
    fn leaf(expression: Expression) -> Self {
        Value {
            tree: Tree::Other(expression),
            depth: 0,
        }
    }

    fn into_expression(self) -> Expression {
        match self.tree {
            Tree::Chain { operator, operands } => Expression::Nary {
                operator,
                operands: operands.into(),
            },
            Tree::Other(expression) => expression,
        }
    }

    /// The operands of this value in a chain of `operator`, and the depth of the chain.
    fn into_operands(self, operator: &str) -> (VecDeque<Expression>, usize) {
        match self.tree {
            Tree::Chain {
                operator: own,
                operands,
            } if own == operator => (operands, self.depth),
            _ => {
                let depth = self.depth + 1;
                (VecDeque::from([self.into_expression()]), depth)
            }
        }
    }

    /// The chain `left operator right`.
    fn chain(left: Value, operator: &str, right: Value) -> Self {
        let (mut left, left_depth) = left.into_operands(operator);
        let (mut right, right_depth) = right.into_operands(operator);
        // The shorter list moves to the longer one, so a long chain does not move repeatedly.
        let operands = if left.len() >= right.len() {
            left.append(&mut right);
            left
        } else {
            while let Some(operand) = left.pop_back() {
                right.push_front(operand);
            }
            right
        };
        Value {
            tree: Tree::Chain {
                operator: operator.to_owned(),
                operands,
            },
            depth: left_depth.max(right_depth),
        }
    }
}

/// An operator-precedence parser. Its stacks hold everything that is not complete, so nested
/// parentheses do not use the call stack.
struct ExpressionParser<'a, T> {
    dialect: &'a Dialect,
    input: &'a TextInput,
    /// Where the text of the expression ends.
    end: usize,
    tokens: T,
    /// Complete operands, the last one on top.
    values: Vec<Value>,
    /// What is still open, the innermost on top.
    frames: Vec<Frame<'a>>,
}

impl<'a, T: Iterator<Item = Token> + Clone> ExpressionParser<'a, T> {
    fn parse(mut self) -> Result<Expression, ParseError> {
        loop {
            self.read_operand()?;
            if !self.read_after_operand()? {
                return Ok(self.pop_value().into_expression());
            }
        }
    }

    /// Reads everything up to the end of the next name, number or call without arguments.
    fn read_operand(&mut self) -> Result<(), ParseError> {
        loop {
            let Some(token) = self.tokens.next() else {
                return Err(self.unexpected_end("an expression"));
            };
            let (text, span) = (self.text(token), token.span());
            match token.kind() {
                TokenKind::Identifier
                    if self.dialect.has_quoted_identifiers() && text.starts_with('"') =>
                {
                    let identifier = Expression::identifier(text.trim_matches('"'), span);
                    self.values.push(Value::leaf(identifier));
                    return Ok(());
                }
                TokenKind::Identifier
                    if self.dialect.constants().iter().any(|word| word == text) =>
                {
                    let literal = Expression::literal(text, span);
                    self.values.push(Value::leaf(literal));
                    return Ok(());
                }
                TokenKind::Identifier if self.at_call() => {
                    self.check_function(text, span)?;
                    let open = self.tokens.next().map_or(span, |token| token.span());
                    if let Some(close) = self.next_if(TokenKind::RightParenthesis) {
                        return self.push_call(token, Vec::new(), open, close.span());
                    }
                    self.frames.push(Frame::Call {
                        name: token,
                        open,
                        arguments: Vec::new(),
                    });
                }
                TokenKind::Identifier => {
                    let identifier = Expression::identifier(text, span);
                    self.values.push(Value::leaf(identifier));
                    return Ok(());
                }
                TokenKind::Number => {
                    let literal = Expression::literal(text, span);
                    self.values.push(Value::leaf(literal));
                    return Ok(());
                }
                TokenKind::LeftParenthesis => self.frames.push(Frame::Group { open: span }),
                TokenKind::Operator if self.dialect.prefix_operator(text).is_some() => {
                    let operator = self.dialect.prefix_operator(text);
                    let operator = operator.expect("the guard checked it");
                    self.frames.push(Frame::Operator { operator, span });
                }
                _ => return Err(self.unexpected(token, "an expression")),
            }
        }
    }

    /// Reads the closing parentheses after an operand and the operator or the comma that follows
    /// them. Returns `false` at the end of the expression.
    fn read_after_operand(&mut self) -> Result<bool, ParseError> {
        loop {
            let Some(token) = self.tokens.next() else {
                self.complete_expression()?;
                return match self.frames.is_empty() {
                    true => Ok(false),
                    false => Err(self.unexpected_end("`:`")),
                };
            };
            let (text, span) = (self.text(token), token.span());
            match token.kind() {
                TokenKind::Operator if self.dialect.has_conditional() && text == "?" => {
                    self.apply_operators(|_| true)?;
                    self.frames.push(Frame::OnTrue { question: span });
                    return Ok(true);
                }
                TokenKind::Operator if self.dialect.has_conditional() && text == ":" => {
                    self.complete_expression()?;
                    let Some(&Frame::OnTrue { question }) = self.frames.last() else {
                        let message = "`:` is valid only after `?` and an expression";
                        return Err(self.error("unexpected-token", span, message));
                    };
                    self.frames.pop();
                    self.frames.push(Frame::OnFalse { question });
                    return Ok(true);
                }
                TokenKind::Operator if self.dialect.infix_operator(text).is_some() => {
                    let operator = self.dialect.infix_operator(text);
                    self.push_infix(operator.expect("the guard checked it"), span)?;
                    return Ok(true);
                }
                TokenKind::RightParenthesis => {
                    self.complete_expression()?;
                    match self.frames.pop() {
                        Some(Frame::Call {
                            name,
                            open,
                            mut arguments,
                        }) => {
                            arguments.push(self.pop_value());
                            self.push_call(name, arguments, open, span)?;
                        }
                        Some(Frame::OnTrue { .. }) => return Err(self.unexpected(token, "`:`")),
                        Some(_) => {}
                        None => {
                            return Err(self.error(
                                "unexpected-token",
                                span,
                                "this `)` closes nothing: no `(` is open at this point",
                            ));
                        }
                    }
                }
                TokenKind::Comma => {
                    self.complete_expression()?;
                    let argument = self.pop_value();
                    let Some(Frame::Call { arguments, .. }) = self.frames.last_mut() else {
                        return Err(self.error(
                            "unexpected-token",
                            span,
                            "`,` is valid only between the arguments of a call",
                        ));
                    };
                    arguments.push(argument);
                    return Ok(true);
                }
                _ => return Err(self.unexpected(token, "an operator or the end of the expression")),
            }
        }
    }

    /// Whether the next token starts the arguments of a call.
    fn at_call(&self) -> bool {
        let next = self.tokens.clone().next();
        self.dialect.calls().is_enabled()
            && next.is_some_and(|token| token.kind() == TokenKind::LeftParenthesis)
    }

    fn next_if(&mut self, kind: TokenKind) -> Option<Token> {
        let mut rest = self.tokens.clone();
        let token = rest.next().filter(|token| token.kind() == kind)?;
        self.tokens = rest;
        Some(token)
    }

    fn text(&self, token: Token) -> &'a str {
        token
            .text(self.input.text())
            .expect("a token span lies inside the text it was read from")
    }

    fn pop_value(&mut self) -> Value {
        self.values
            .pop()
            .expect("every open frame is read together with its operand")
    }

    /// Applies the operators on top of the stack that bind tighter than `operator`, and leaves it
    /// waiting for its last operand.
    fn push_infix(&mut self, operator: &'a Operator, span: Span) -> Result<(), ParseError> {
        self.apply_operators(|top| {
            top.precedence() > operator.precedence()
                || (top.precedence() == operator.precedence()
                    && (top.kind() == OperatorKind::Prefix
                        || operator.associativity() == Associativity::Left))
        })?;
        if let Some(Frame::Operator { operator: top, .. }) = self.frames.last()
            && top.precedence() == operator.precedence()
            && operator.associativity() == Associativity::NonAssociative
        {
            let message = format!(
                "the operator `{}` may not follow `{}` without parentheses, because the two could \
                 be grouped in different ways",
                operator.symbol(),
                top.symbol()
            );
            return Err(self.error("non-associative-operator", span, message));
        }
        self.frames.push(Frame::Operator { operator, span });
        Ok(())
    }

    /// Applies the operators and the conditionals that end here, before a token that cannot belong
    /// to their last operand.
    fn complete_expression(&mut self) -> Result<(), ParseError> {
        self.apply_operators(|_| true)?;
        while let Some(&Frame::OnFalse { question }) = self.frames.last() {
            self.frames.pop();
            let on_false = self.pop_value();
            let on_true = self.pop_value();
            let condition = self.pop_value();
            let depth = condition.depth.max(on_true.depth).max(on_false.depth) + 1;
            let tree = Tree::Other(Expression::conditional(
                condition.into_expression(),
                on_true.into_expression(),
                on_false.into_expression(),
            ));
            self.push_checked(Value { tree, depth }, question)?;
        }
        Ok(())
    }

    /// Applies the operators on top of the stack as long as `applies` holds for them.
    fn apply_operators(&mut self, applies: impl Fn(&Operator) -> bool) -> Result<(), ParseError> {
        while let Some(&Frame::Operator { operator, span }) = self.frames.last()
            && applies(operator)
        {
            self.frames.pop();
            let last = self.pop_value();
            let symbol = operator.symbol();
            let value = match operator.kind() {
                OperatorKind::Prefix => Value {
                    depth: last.depth + 1,
                    tree: Tree::Other(Expression::prefix(symbol, last.into_expression())),
                },
                OperatorKind::Binary => {
                    let left = self.pop_value();
                    let depth = left.depth.max(last.depth) + 1;
                    let (left, right) = (left.into_expression(), last.into_expression());
                    Value {
                        depth,
                        tree: Tree::Other(Expression::infix(left, symbol, right)),
                    }
                }
                OperatorKind::Nary => Value::chain(self.pop_value(), symbol, last),
            };
            self.push_checked(value, span)?;
        }
        Ok(())
    }

    fn check_function(&self, name: &str, span: Span) -> Result<(), ParseError> {
        let calls = self.dialect.calls();
        if calls.allows_undeclared() || calls.find_function(name).is_some() {
            return Ok(());
        }
        let known: Vec<String> = calls
            .functions()
            .iter()
            .map(|function| format!("`{}`", function.name()))
            .collect();
        let message = format!(
            "the function `{name}` is not known; expected one of: {}",
            known.join(", ")
        );
        Err(self.error("unknown-function", span, message))
    }

    fn push_call(
        &mut self,
        name: Token,
        arguments: Vec<Value>,
        open: Span,
        close: Span,
    ) -> Result<(), ParseError> {
        let span = Span::new(name.span().start(), close.end());
        let name = self.text(name);
        if let Some(function) = self.dialect.calls().find_function(name)
            && function.arity() != arguments.len()
        {
            let message = format!(
                "the number of arguments of the function `{name}` must be {}, but the call has {}",
                function.arity(),
                arguments.len(),
            );
            return Err(self.error("function-arity-mismatch", span, message));
        }
        let depth = 1 + arguments.iter().map(|value| value.depth).max().unwrap_or(0);
        let arguments = arguments.into_iter().map(Value::into_expression).collect();
        let tree = Tree::Other(Expression::call(name, arguments, span));
        self.push_checked(Value { tree, depth }, open)
    }

    /// Adds a complete value, unless it is too deep.
    fn push_checked(&mut self, value: Value, span: Span) -> Result<(), ParseError> {
        if value.depth > Expression::MAX_DEPTH {
            let message = format!(
                "more than {} operators and calls contain each other here",
                Expression::MAX_DEPTH
            );
            return Err(self.error("expression-too-deep", span, message));
        }
        self.values.push(value);
        Ok(())
    }

    fn error(&self, code: &str, span: Span, message: impl Into<String>) -> ParseError {
        ParseError::single(self.diagnostic(code, span, message))
    }

    fn diagnostic(&self, code: &str, span: Span, message: impl Into<String>) -> Diagnostic {
        Diagnostic::at(self.input, code, Severity::Error, span, message)
    }

    fn unexpected(&self, token: Token, expected: &str) -> ParseError {
        let message = format!("expected {expected}, found `{}`", self.text(token));
        self.error("unexpected-token", token.span(), message)
    }

    /// The error at the end of the input: every `(` that is still open, or the missing part when
    /// there is none.
    fn unexpected_end(&self, expected: &str) -> ParseError {
        let unclosed = self.frames.iter().rev().filter_map(|frame| match frame {
            Frame::Group { open } | Frame::Call { open, .. } => Some(self.diagnostic(
                "expected-closing-parenthesis",
                *open,
                "this `(` is never closed",
            )),
            Frame::Operator { .. } | Frame::OnTrue { .. } | Frame::OnFalse { .. } => None,
        });
        ParseError::new(unclosed.collect()).unwrap_or_else(|| {
            self.error(
                "unexpected-end-of-input",
                Span::new(self.end, self.end),
                format!("expected {expected}, found the end of the expression"),
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn simple() -> Dialect {
        Dialect::builder()
            .with_operator(Operator::nary("&", 1))
            .with_operator(Operator::prefix("!", 2))
            .build()
            .expect("valid")
    }

    #[test]
    fn empty_input_is_an_error() {
        let error = parse_expression(&simple(), "").unwrap_err();
        assert_eq!(error.diagnostics().len(), 1);
        assert_eq!(error.diagnostics()[0].code(), "unexpected-end-of-input");
    }

    #[test]
    fn two_operands_in_a_row_are_an_error() {
        let error = parse_expression(&simple(), "a b").unwrap_err();
        assert_eq!(error.first().code(), "unexpected-token");
        assert_eq!(error.first().position().to_string(), "1:3");
    }

    #[test]
    fn unclosed_parentheses_report_every_open_one() {
        let error = parse_expression(&simple(), "((a & b").unwrap_err();
        let codes: Vec<_> = error.diagnostics().iter().map(Diagnostic::code).collect();
        assert_eq!(codes, vec!["expected-closing-parenthesis"; 2]);
        // Innermost first: the second `(` is at column 2.
        assert_eq!(error.diagnostics()[0].position().to_string(), "1:2");
        assert_eq!(error.diagnostics()[1].position().to_string(), "1:1");
    }

    #[test]
    fn missing_operand_after_an_operator_is_reported() {
        let error = parse_expression(&simple(), "a &").unwrap_err();
        assert_eq!(error.first().code(), "unexpected-end-of-input");
        let error = parse_expression(&simple(), "a & ) b").unwrap_err();
        assert_eq!(error.first().code(), "unexpected-token");
    }

    #[test]
    fn unmatched_closing_parenthesis_is_reported() {
        let error = parse_expression(&simple(), "a) ").unwrap_err();
        assert_eq!(error.first().code(), "unexpected-token");
        assert_eq!(error.first().position().to_string(), "1:2");
    }

    #[test]
    fn prefix_operator_needs_an_operand() {
        let error = parse_expression(&simple(), "!").unwrap_err();
        assert_eq!(error.first().code(), "unexpected-end-of-input");
    }

    #[test]
    fn a_part_of_the_input_is_parsed_alone() {
        let input = TextInput::new("\u{FEFF}β: (a & b), c");
        let parse = |start, end| parse_expression_at(&simple(), &input, Span::new(start, end));
        let parsed = parse(3, 11).expect("valid");
        assert_eq!(parsed.value().span(), Span::new(5, 10));
        // The text after the span is not read, not even to close a parenthesis.
        let error = parse(3, 10).unwrap_err();
        assert_eq!(error.first().code(), "expected-closing-parenthesis");
        assert_eq!(error.first().position().to_string(), "1:4");
        let error = parse(5, 8).unwrap_err();
        assert_eq!(error.first().span(), Span::new(8, 8));
        // Spans that do not fit the text do not panic.
        assert!(parse(12, 1000).is_ok());
        assert!(parse(1, 1).is_err());
        assert!(parse(500, 1000).is_err());
    }

    #[test]
    fn a_symbol_can_be_a_prefix_and_a_binary_operator() {
        let dialect = Dialect::builder()
            .with_operator(Operator::binary("-", 1, Associativity::Left))
            .with_operator(Operator::prefix("-", 2))
            .build()
            .expect("valid");
        for text in ["-a", "a - b", "-a - -b", "-(a - b)", "a - (b - c)"] {
            let parsed = parse_expression(&dialect, text).expect("valid");
            assert_eq!(dialect.print_expression(parsed.value()), text);
        }
    }

    #[test]
    fn non_associative_operators_cannot_chain() {
        let dialect = Dialect::builder()
            .with_operator(Operator::binary("<", 1, Associativity::NonAssociative))
            .build()
            .expect("valid");
        let error = parse_expression(&dialect, "a < b < c").unwrap_err();
        assert_eq!(error.first().code(), "non-associative-operator");
        assert_eq!(error.first().position().to_string(), "1:7");
        // With parentheses it is fine.
        assert!(parse_expression(&dialect, "(a < b) < c").is_ok());
    }

    fn conditional() -> Dialect {
        Dialect::builder()
            .with_operator(Operator::nary("&", 1))
            .with_operator(Operator::prefix("!", 2).with_alias("not"))
            .with_conditional()
            .with_calls(crate::CallSpec::any())
            .build()
            .expect("valid")
    }

    #[test]
    fn conditionals_group_to_the_right() {
        for (text, expected) in [
            ("a?b:c", "a ? b : c"),
            ("(a ? b : c) ? d : e", "(a ? b : c) ? d : e"),
            ("a ? (b ? c : d) : (e ? f : g)", "a ? b ? c : d : e ? f : g"),
            ("a & !b ? c & d : NOT e & f", "a & !b ? c & d : !e & f"),
            ("!(a ? b : c) & d", "!(a ? b : c) & d"),
            ("f(a ? b : c, (d ? e : f))", "f(a ? b : c, d ? e : f)"),
        ] {
            let parsed = parse_expression(&conditional(), text).expect("valid");
            assert_eq!(conditional().print_expression(parsed.value()), expected);
            let again = parse_expression(&conditional(), expected).expect("valid");
            assert_eq!(again, parsed);
        }
    }

    #[test]
    fn incomplete_conditionals_are_reported() {
        for (text, code, position) in [
            ("a ?", "unexpected-end-of-input", "1:4"),
            ("a ? b", "unexpected-end-of-input", "1:6"),
            ("a ? b :", "unexpected-end-of-input", "1:8"),
            ("a : b", "unexpected-token", "1:3"),
            ("a ? b : c : d", "unexpected-token", "1:11"),
            ("(a ? b) : c", "unexpected-token", "1:7"),
            ("f(a ? b, c)", "unexpected-token", "1:8"),
            ("a ? : b", "unexpected-token", "1:5"),
            ("? a : b", "unexpected-token", "1:1"),
            ("(a ? b", "expected-closing-parenthesis", "1:1"),
        ] {
            let error = parse_expression(&conditional(), text).unwrap_err();
            assert_eq!(error.first().code(), code, "{text}");
            assert_eq!(error.first().position().to_string(), position, "{text}");
        }
        // Without the conditional in the dialect, its symbols are not known.
        let error = parse_expression(&simple(), "a ? b : c").unwrap_err();
        assert_eq!(error.first().code(), "unexpected-character");
    }

    #[test]
    fn nested_conditionals_have_the_same_depth_limit_as_operators() {
        let nested = |count: usize| "a ? b : ".repeat(count) + "c";
        let parse = |count| parse_expression(&conditional(), &nested(count));
        assert!(parse(Expression::MAX_DEPTH).is_ok());
        let error = parse(Expression::MAX_DEPTH + 1).unwrap_err();
        assert_eq!(error.first().code(), "expression-too-deep");
    }

    #[test]
    fn a_group_after_a_prefix_operator_belongs_to_it() {
        let tree = parse_expression(&simple(), "!(a)")
            .expect("valid")
            .into_value();
        assert_eq!(
            tree,
            Expression::prefix("!", Expression::identifier("a", Span::new(2, 3))),
        );
        // And the group does not steal the prefix: `!(a) & b` is `(!a) & b` when `!` binds
        // tighter than `&`, which it does in this dialect.
        let tree = parse_expression(&simple(), "!(a) & b")
            .expect("valid")
            .into_value();
        assert_eq!(
            tree,
            Expression::nary(
                "&",
                [
                    Expression::prefix("!", Expression::identifier("a", Span::new(2, 3))),
                    Expression::identifier("b", Span::new(8, 9)),
                ],
            )
            .expect("there are operands"),
        );
    }

    #[test]
    fn the_span_of_a_call_covers_its_name() {
        let dialect = Dialect::builder()
            .with_operator(Operator::nary("&", 1))
            .with_calls(crate::CallSpec::any())
            .build()
            .expect("valid");
        for (text, expected) in [
            (" f(a, b) ", "f(a, b)"),
            ("f () & b", "f () & b"),
            ("(a & f(g()))", "a & f(g())"),
        ] {
            let parsed = parse_expression(&dialect, text).expect("valid");
            assert_eq!(parsed.value().span().text(text), Some(expected));
        }
    }

    #[test]
    fn misplaced_tokens_are_reported() {
        // Two expressions in a row, an empty group, a trailing comma and a stray comma.
        for input in ["a b", "()", "f(a,)", "(a, b)"] {
            let error = parse_expression(&simple(), input).unwrap_err();
            assert!(!error.diagnostics().is_empty(), "`{input}` must not parse",);
        }
        // A comma outside any call.
        let error = parse_expression(&simple(), "a, b").unwrap_err();
        assert_eq!(error.first().code(), "unexpected-token");
    }
}
