use crate::Severity;
use crate::diagnostic::Diagnostic;
use crate::dialect::{Associativity, Dialect, Operator, OperatorKind};
use crate::expression::Expression;
use crate::input::TextInput;
use crate::parse_error::ParseError;
use crate::parsed::Parsed;
use crate::span::Span;
use crate::tokenizer::{Token, TokenKind, tokenize_prepared};

/// One entry of the parser's explicit operator stack.
enum Frame {
    /// An operator waiting for its operands.
    Operator { operator: Operator },
    /// An open `(` that groups, not a call.
    Group { open: Span, values_start: usize },
    /// An open call `name(`, waiting for its arguments.
    Call {
        name: String,
        open: Span,
        values_start: usize,
        commas: usize,
    },
}

impl Frame {
    fn is_boundary(&self) -> bool {
        matches!(self, Frame::Group { .. } | Frame::Call { .. })
    }

    fn open(&self) -> Option<Span> {
        match self {
            Frame::Group { open, .. } | Frame::Call { open, .. } => Some(*open),
            Frame::Operator { .. } => None,
        }
    }
}

/// Parses one expression from `input`, following the rules of `dialect`.
///
/// The parser is a precedence parser with two explicit stacks — one for operands and one for
/// operators and open groups — so neither the parse nor the tree it builds depends on the call
/// stack: an expression with a chain of a hundred thousand operators parses without overflowing
/// the stack. The only limit on an expression is its *nesting depth*: the number of grouping
/// constructs (open parentheses, call argument lists and prefix-operator applications) open at
/// the same time, which the dialect limits through
/// [`Dialect::nesting_limit`](crate::Dialect::nesting_limit). Exceeding the limit is the
/// `nesting-too-deep` diagnostic, not a crash; a long chain of binary operators is not nesting
/// and is not limited.
///
/// # Errors
///
/// Returns a [`ParseError`] holding every diagnostic found. Parsing an expression is a single
/// attempt: at the first problem the parser stops and reports, together with the lexical
/// problems of the tokenizer. All diagnostics carry a position.
///
/// # Example
///
/// ```
/// use biodivine_lib_io_core::{Associativity, Dialect, Operator, parse_expression};
///
/// let dialect = Dialect::builder()
///     .with_operator(Operator::binary("&", 1, Associativity::Left))
///     .with_operator(Operator::prefix("!", 2))
///     .build()
///     .expect("valid");
///
/// let parsed = parse_expression(&dialect, "!a & b").expect("valid");
/// assert_eq!(dialect.print_expression(parsed.value()), "!a & b");
///
/// // The same text with `&` binding tighter than `!` groups differently:
/// let dialect = Dialect::builder()
///     .with_operator(Operator::binary("&", 3, Associativity::Left))
///     .with_operator(Operator::prefix("!", 1))
///     .build()
///     .expect("valid");
/// let parsed = parse_expression(&dialect, "!a & b").expect("valid");
/// assert_eq!(dialect.print_expression(parsed.value()), "!a & b");
/// ```
pub fn parse_expression(dialect: &Dialect, input: &str) -> Result<Parsed<Expression>, ParseError> {
    let input = TextInput::new(input);
    let tokens = tokenize_prepared(dialect, &input)?;
    let mut parser = ExpressionParser {
        dialect,
        input: &input,
        tokens: &tokens,
        index: 0,
        values: Vec::new(),
        frames: Vec::new(),
        nesting: 0,
        pending_call: None,
    };
    match parser.parse() {
        Ok(expression) => Ok(Parsed::new(expression, Vec::new())),
        Err(diagnostics) => Err(ParseError::new(diagnostics).unwrap_or_else(|| {
            // Unreachable: every failure path produces at least one diagnostic.
            parser.unexpected_end_of_input(Span::new(0, 0)).into()
        })),
    }
}

struct ExpressionParser<'a> {
    dialect: &'a Dialect,
    input: &'a TextInput,
    tokens: &'a [Token],
    index: usize,
    /// Completed operands, innermost last.
    values: Vec<Expression>,
    /// Operators and open groups, innermost last.
    frames: Vec<Frame>,
    /// How many grouping constructs are open right now.
    nesting: usize,
    /// Set when an identifier was read and the next token is `(`: the name of a call that is
    /// about to open.
    pending_call: Option<(String, Span)>,
}

impl<'a> ExpressionParser<'a> {
    fn parse(&mut self) -> Result<Expression, Vec<Diagnostic>> {
        while self.index < self.tokens.len() {
            let token = self.tokens[self.index];
            let span = token.span();
            match token.kind() {
                TokenKind::Identifier => {
                    let name = self.token_text(token);
                    self.check_can_start_operand(span, token)?;
                    let opens_call = self.dialect.calls().is_enabled()
                        && self.index + 1 < self.tokens.len()
                        && self.tokens[self.index + 1].kind() == TokenKind::LeftParenthesis;
                    if opens_call {
                        self.pending_call = Some((name, span));
                    } else {
                        self.values.push(Expression::identifier(name, span));
                    }
                }
                TokenKind::Number => {
                    let text = self.token_text(token);
                    self.check_can_start_operand(span, token)?;
                    self.values.push(Expression::literal(text, span));
                }
                TokenKind::LeftParenthesis => self.open_group_or_call(span)?,
                TokenKind::Operator => self.read_binary_operator(span)?,
                TokenKind::Comma => self.read_comma(span)?,
                TokenKind::RightParenthesis => self.close_group_or_call(span)?,
            }
            self.index += 1;
        }
        self.finish()
    }

    fn token_text(&self, token: Token) -> String {
        token
            .text(self.input.text())
            .expect("a token span lies inside the text it was read from")
            .to_owned()
    }

    /// A diagnostic about `token`, described by its text when it has one.
    fn diagnostic(
        &self,
        code: &str,
        span: Span,
        severity: Severity,
        message: String,
    ) -> Diagnostic {
        Diagnostic::new(
            code,
            severity,
            span,
            self.input.position(span.start()),
            message,
        )
    }

    /// How `token` is called in a message: its text for identifiers, numbers and operators,
    /// the punctuation mark otherwise.
    fn describe(&self, token: Token) -> String {
        match token.kind() {
            TokenKind::LeftParenthesis => "`(`".to_owned(),
            TokenKind::RightParenthesis => "`)`".to_owned(),
            TokenKind::Comma => "`,`".to_owned(),
            _ => format!("`{}`", self.token_text(token)),
        }
    }

    fn unexpected_end_of_input(&self, span: Span) -> Diagnostic {
        self.diagnostic(
            "unexpected-end-of-input",
            span,
            Severity::Error,
            "expected the end of the expression, found the end of the input".to_owned(),
        )
    }

    /// The span of the end of the input, for diagnostics about what is missing there.
    fn end_span(&self) -> Span {
        Span::new(self.input.text().len(), self.input.text().len())
    }

    /// Checks that an operand (or a `(`, or a prefix operator) may start where `token` is.
    /// An operand may only follow the start of the expression, an operator, `(` or `,`.
    fn check_can_start_operand(&self, span: Span, token: Token) -> Result<(), Vec<Diagnostic>> {
        let previous = self.previous_token();
        let allowed = match previous.map(|token| token.kind()) {
            None => true,
            Some(kind) => {
                matches!(
                    kind,
                    TokenKind::Operator | TokenKind::LeftParenthesis | TokenKind::Comma
                )
            }
        };
        if allowed {
            Ok(())
        } else {
            Err(vec![self.diagnostic(
                "unexpected-token",
                span,
                Severity::Error,
                format!(
                    "expected an operator or the end of the expression, found {}",
                    self.describe(token)
                ),
            )])
        }
    }

    /// Checks that the nesting limit allows one more grouping construct to open at `token`.
    fn check_nesting(&self, span: Span, token: Token) -> Result<(), Vec<Diagnostic>> {
        if self.nesting + 1 > self.dialect.nesting_limit() {
            return Err(vec![self.diagnostic(
                "nesting-too-deep",
                span,
                Severity::Error,
                format!(
                    "the expression is nested {} grouping constructs deep, more than the limit \
                     of {} (at {})",
                    self.nesting + 1,
                    self.dialect.nesting_limit(),
                    self.describe(token),
                ),
            )]);
        }
        Ok(())
    }

    fn previous_token(&self) -> Option<Token> {
        self.index.checked_sub(1).map(|i| self.tokens[i])
    }

    fn open_group_or_call(&mut self, span: Span) -> Result<(), Vec<Diagnostic>> {
        if let Some((name, name_span)) = self.pending_call.take() {
            // A call: check the name against the dialect's calling conventions. The name was
            // already checked as the start of an operand when the identifier was read.
            if self.dialect.calls().find_function(&name).is_none()
                && !self.dialect.calls().allows_undeclared()
            {
                return Err(vec![self.diagnostic(
                    "unknown-function",
                    name_span,
                    Severity::Error,
                    format!(
                        "the function `{name}` is not known; this dialect allows calls only of {}",
                        self.known_function_names()
                    ),
                )]);
            }
            self.check_nesting(span, self.current_token())?;
            self.nesting += 1;
            let values_start = self.values.len();
            self.frames.push(Frame::Call {
                name,
                open: span,
                values_start,
                commas: 0,
            });
            Ok(())
        } else {
            self.check_can_start_operand(span, self.current_token())?;
            self.check_nesting(span, self.current_token())?;
            self.nesting += 1;
            let values_start = self.values.len();
            self.frames.push(Frame::Group {
                open: span,
                values_start,
            });
            Ok(())
        }
    }

    fn known_function_names(&self) -> String {
        let functions = self.dialect.calls().functions();
        if functions.is_empty() {
            "no functions".to_owned()
        } else {
            functions
                .iter()
                .map(|f| format!("`{}`", f.name()))
                .collect::<Vec<_>>()
                .join(", ")
        }
    }

    fn current_token(&self) -> Token {
        self.tokens[self.index]
    }

    /// Reads a binary operator: reduces the operators that bind at least as tightly, checks
    /// non-associativity, and pushes the operator.
    fn read_binary_operator(&mut self, span: Span) -> Result<(), Vec<Diagnostic>> {
        let symbol = self.token_text(self.current_token());
        let operator = self
            .dialect
            .find_operator(&symbol)
            .expect("the tokenizer only produces operator symbols of the dialect")
            .clone();
        if operator.kind() == OperatorKind::Binary {
            // Reduce everything that binds at least as tightly as this operator.
            loop {
                let binds = match self.frames.last() {
                    Some(Frame::Operator { operator: top, .. }) => match top.kind() {
                        OperatorKind::Prefix => top.precedence() >= operator.precedence(),
                        OperatorKind::Binary => {
                            top.precedence() > operator.precedence()
                                || (top.precedence() == operator.precedence()
                                    && operator.associativity() == Associativity::Left)
                        }
                    },
                    _ => false,
                };
                if !binds {
                    break;
                }
                self.reduce(span, false)?;
            }
            // A non-associative operator may not follow another operator at the same
            // precedence: `a < b < c` would be ambiguous.
            let chains = operator.associativity() == Associativity::NonAssociative
                && matches!(
                    self.frames.last(),
                    Some(Frame::Operator {
                        operator: top, ..
                    }) if top.kind() == OperatorKind::Binary
                        && top.precedence() == operator.precedence()
                );
            if chains {
                return Err(vec![self.diagnostic(
                    "non-associative-operator",
                    span,
                    Severity::Error,
                    format!(
                        "the operator `{symbol}` is not associative, so `{symbol}` may not \
                         follow another operator at the same precedence; use parentheses",
                    ),
                )]);
            }
        } else {
            // A prefix operator: it may only start where an operand may, and the nesting limit
            // stands in the way of too many of them.
            self.check_can_start_operand(span, self.current_token())?;
            self.check_nesting(span, self.current_token())?;
            self.nesting += 1;
        }
        self.frames.push(Frame::Operator { operator });
        Ok(())
    }

    fn read_comma(&mut self, span: Span) -> Result<(), Vec<Diagnostic>> {
        // A comma separates two arguments: the token before it must be a complete argument.
        let previous_ok = matches!(
            self.previous_token().map(|token| token.kind()),
            Some(
                TokenKind::Identifier
                    | TokenKind::Number
                    | TokenKind::Operator
                    | TokenKind::RightParenthesis
            )
        );
        if !previous_ok {
            return Err(vec![self.diagnostic(
                "unexpected-token",
                span,
                Severity::Error,
                format!(
                    "expected an argument before `,`, found {}",
                    self.describe_maybe(self.tokens.get(self.index).copied()),
                ),
            )]);
        }
        // Reduce the operators inside the current argument first.
        while matches!(self.frames.last(), Some(Frame::Operator { .. })) {
            self.reduce(span, false)?;
        }
        if !matches!(self.frames.last(), Some(Frame::Call { .. })) {
            return Err(vec![self.diagnostic(
                "unexpected-token",
                span,
                Severity::Error,
                "`,` is valid only between the arguments of a call, and this one is not inside \
                 any"
                    .to_owned(),
            )]);
        }
        if let Some(Frame::Call { commas, .. }) = self.frames.last_mut() {
            *commas += 1;
        }
        Ok(())
    }

    fn close_group_or_call(&mut self, span: Span) -> Result<(), Vec<Diagnostic>> {
        // Reduce the operators inside the group first.
        while matches!(self.frames.last(), Some(Frame::Operator { .. })) {
            self.reduce(span, false)?;
        }
        let boundary = if matches!(self.frames.last(), Some(frame) if frame.is_boundary()) {
            self.frames.pop()
        } else {
            return Err(vec![self.diagnostic(
                "unexpected-token",
                span,
                Severity::Error,
                "this `)` closes nothing: no `(` is open at this point".to_owned(),
            )]);
        };
        self.nesting = self.nesting.saturating_sub(1);
        match boundary {
            Some(Frame::Group { open, values_start }) => {
                let count = self.values.len().saturating_sub(values_start);
                if count == 0 {
                    return Err(vec![self.diagnostic(
                        "unexpected-token",
                        open,
                        Severity::Error,
                        "expected an expression between the parentheses, found `)` right after \
                         `(`"
                            .to_owned(),
                    )]);
                }
                if count > 1 {
                    return Err(vec![self.diagnostic(
                        "unexpected-token",
                        open,
                        Severity::Error,
                        "the parentheses enclose more than one expression; separate them with an \
                         operator"
                            .to_owned(),
                    )]);
                }
                Ok(())
            }
            Some(Frame::Call {
                name,
                open,
                values_start,
                commas,
            }) => {
                let arguments = if self.values.len() == values_start && commas == 0 {
                    0
                } else {
                    commas + 1
                };
                if self.values.len().saturating_sub(values_start) != arguments {
                    // Defensive: the checks at every comma and operand make this unreachable.
                    return Err(vec![self.diagnostic(
                        "unexpected-token",
                        span,
                        Severity::Error,
                        format!(
                            "every argument of the call `{name}(...)` must be an expression; one \
                             is missing",
                        ),
                    )]);
                }
                if let Some(function) = self.dialect.calls().find_function(&name)
                    && function.arity() != arguments
                {
                    let call_span = Span::new(open.start(), span.end());
                    return Err(vec![self.diagnostic(
                        "function-arity-mismatch",
                        call_span,
                        Severity::Error,
                        format!(
                            "the function `{name}` takes {} argument{}, but the call has {}",
                            function.arity(),
                            if function.arity() == 1 { "" } else { "s" },
                            arguments,
                        ),
                    )]);
                }
                let mut arguments_expressions: Vec<Expression> = Vec::with_capacity(arguments);
                for _ in 0..arguments {
                    arguments_expressions.push(
                        self.values
                            .pop()
                            .expect("the argument count was checked against the values above"),
                    );
                }
                arguments_expressions.reverse();
                let call_span = Span::new(open.start(), span.end());
                self.values
                    .push(Expression::call(name, arguments_expressions, call_span));
                Ok(())
            }
            // Unreachable: the boundary was only popped when it is a group or a call.
            _ => Ok(()),
        }
    }

    /// Pops the top operator frame and builds its node from the values on top of the value
    /// stack. `at_end` selects the diagnostic for a missing operand: the end of the input, or
    /// the token at `span`.
    fn reduce(&mut self, span: Span, at_end: bool) -> Result<(), Vec<Diagnostic>> {
        let operator = match self.frames.pop() {
            Some(Frame::Operator { operator }) => operator,
            _ => unreachable!("reduce is only called when the top frame is an operator"),
        };
        let (needed, available) = match operator.kind() {
            OperatorKind::Prefix => (1, self.values.len()),
            OperatorKind::Binary => (2, self.values.len()),
        };
        if available < needed {
            let (code, message) = if at_end {
                (
                    "unexpected-end-of-input",
                    format!(
                        "expected an operand for the operator `{symbol}` at the end of the \
                         input",
                        symbol = operator.symbol()
                    ),
                )
            } else {
                (
                    "unexpected-token",
                    format!(
                        "expected an operand for the operator `{}`, found {}",
                        operator.symbol(),
                        self.describe_maybe(self.tokens.get(self.index).copied()),
                    ),
                )
            };
            return Err(vec![self.diagnostic(code, span, Severity::Error, message)]);
        }
        let node = match operator.kind() {
            OperatorKind::Prefix => {
                self.nesting = self.nesting.saturating_sub(1);
                let operand = self
                    .values
                    .pop()
                    .expect("the operand count was checked just above");
                Expression::Prefix {
                    operator: operator.symbol().to_owned(),
                    operand: Box::new(operand),
                }
            }
            OperatorKind::Binary => {
                let right = self
                    .values
                    .pop()
                    .expect("the operand count was checked just above");
                let left = self
                    .values
                    .pop()
                    .expect("the operand count was checked just above");
                Expression::infix(left, operator.symbol(), right)
            }
        };
        self.values.push(node);
        Ok(())
    }

    /// How a token is called in a message; `None` is the end of the input.
    fn describe_maybe(&self, token: Option<Token>) -> String {
        match token {
            Some(token) => self.describe(token),
            None => "the end of the input".to_owned(),
        }
    }

    fn finish(&mut self) -> Result<Expression, Vec<Diagnostic>> {
        // Unclosed groups are reported, all of them, innermost first.
        let mut errors: Vec<Diagnostic> = Vec::new();
        for frame in self.frames.iter().rev() {
            if let Some(open) = frame.open() {
                errors.push(self.diagnostic(
                    "expected-closing-parenthesis",
                    open,
                    Severity::Error,
                    "this `(` is never closed".to_owned(),
                ));
            }
        }
        if !errors.is_empty() {
            return Err(errors);
        }
        // Reduce the operators that are still waiting.
        while matches!(self.frames.last(), Some(Frame::Operator { .. })) {
            self.reduce(self.end_span(), true)?;
        }
        if self.values.len() != 1 {
            // Defensive: the checks at every token make this unreachable.
            return Err(vec![self.unexpected_end_of_input(self.end_span())]);
        }
        Ok(self
            .values
            .pop()
            .expect("the value count was checked just above"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Associativity;

    fn simple() -> Dialect {
        Dialect::builder()
            .with_operator(Operator::binary("&", 1, Associativity::Right))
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
            Expression::infix(
                Expression::prefix("!", Expression::identifier("a", Span::new(2, 3))),
                "&",
                Expression::identifier("b", Span::new(8, 9)),
            ),
        );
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
