use crate::dialect::dialect;
use crate::model::{
    BooleannetModel, Element, InitialValue, Rule, VariableName, find_constant,
    standardize_constants,
};
use biodivine_lib_io_core::{
    Diagnostic, Expression, ParseError, Parsed, Severity, Span, TextInput, TokenKind,
    parse_expression_at, tokenize,
};

/// Parses a BooleanNet file. See [`BooleannetModel::parse`].
pub(crate) fn parse(input: &str) -> Result<Parsed<BooleannetModel>, ParseError> {
    let input = TextInput::new(input);
    let mut parser = Parser {
        input: &input,
        diagnostics: Vec::new(),
    };
    let mut elements = Vec::new();

    for line in input.lines() {
        let mut statement = line;
        if let Some(offset) = parser.text(line).find('#') {
            let start = line.start() + offset;
            // The whitespace at the end is a part of the comment.
            let comment = parser.text(Span::new(start + 1, line.end()));
            elements.push(Element::Comment(comment.to_owned()));
            statement = Span::new(line.start(), start);
        }
        let statement = statement.trim(input.text());
        if statement.start() < statement.end() {
            elements.extend(parser.parse_statement(statement));
        }
    }
    Parsed::from_diagnostics(BooleannetModel { elements }, parser.diagnostics)
}

struct Parser<'a> {
    input: &'a TextInput,
    diagnostics: Vec<Diagnostic>,
}

impl<'a> Parser<'a> {
    fn text(&self, span: Span) -> &'a str {
        span.text(self.input.text())
            .expect("the span is a part of the input")
    }

    fn report(&mut self, code: &str, severity: Severity, span: Span, message: impl Into<String>) {
        let diagnostic = Diagnostic::at(self.input, code, severity, span, message);
        self.diagnostics.push(diagnostic);
    }

    fn error(&mut self, code: &str, span: Span, message: impl Into<String>) {
        self.report(code, Severity::Error, span, message);
    }

    /// Splits `span` at the first `separator`. The parts are trimmed.
    fn split_once(&self, span: Span, separator: char) -> Option<(Span, Span)> {
        let middle = span.start() + self.text(span).find(separator)?;
        let left = Span::new(span.start(), middle);
        let right = Span::new(middle + separator.len_utf8(), span.end());
        Some((left.trim(self.input.text()), right.trim(self.input.text())))
    }

    /// Reads a rule or an initial value. The result is only used when the file has no errors.
    fn parse_statement(&mut self, statement: Span) -> Option<Element> {
        let (rank, assignment) = self.split_rank(statement);
        let Some((left, right)) = self.split_once(assignment, '=') else {
            let message = "expected an update rule `name* = function` or an initial value \
                           `name = True`";
            self.error("invalid-statement", statement, message);
            return None;
        };

        // Each part is checked, even if there is an error in another one.
        if self.text(left).ends_with('*') {
            let rank = match rank {
                Some(rank) => self.parse_rank(rank).map(Some),
                None => Some(None),
            };
            let target = Span::new(left.start(), left.end() - 1).trim(self.input.text());
            let target = self.parse_name(target);
            let function = self.parse_function(right);
            return Some(Element::Rule(Rule {
                target: target?,
                rank: rank?,
                function: function?,
            }));
        }
        if let Some(rank) = rank {
            let message = "only an update rule `name* = function` can have a rank";
            self.error("invalid-statement", rank, message);
        }
        self.parse_initial(left, right)
    }

    /// Splits the digits of a rank from the rest of a statement.
    fn split_rank(&self, statement: Span) -> (Option<Span>, Span) {
        let text = self.text(statement);
        let digits = text.len() - text.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        if digits == 0 || !text[digits..].starts_with(':') {
            return (None, statement);
        }
        let end = statement.start() + digits;
        let rest = Span::new(end + 1, statement.end());
        (Some(Span::new(statement.start(), end)), rest)
    }

    fn parse_rank(&mut self, span: Span) -> Option<u64> {
        let rank = self.text(span).parse();
        if rank.is_err() {
            let message = format!("expected a rank that is at most {}", u64::MAX);
            self.error("invalid-rank", span, message);
        }
        rank.ok()
    }

    fn parse_name(&mut self, span: Span) -> Option<VariableName> {
        match VariableName::new(self.text(span)) {
            Ok(name) => Some(name),
            Err(error) => {
                self.error("invalid-name", span, error.to_string());
                None
            }
        }
    }

    fn parse_function(&mut self, span: Span) -> Option<Expression> {
        if self.has_triplet(span) {
            return None;
        }
        match parse_expression_at(dialect(), self.input, span) {
            Ok(function) => {
                self.warn_about_variants(span);
                let mut function = function.into_value();
                standardize_constants(&mut function);
                Some(function)
            }
            Err(error) => {
                self.diagnostics.extend_from_slice(error.diagnostics());
                None
            }
        }
    }

    /// Reports the parts of a valid function that BooleanNet itself does not accept.
    fn warn_about_variants(&mut self, function: Span) {
        let text = self.text(function);
        let tokens = tokenize(dialect(), text).expect("the function is valid");
        for token in tokens {
            let text = token.text(text).expect("the token is a part of the text");
            let start = function.start() + token.span().start();
            let span = Span::new(start, start + text.len());
            match token.kind() {
                TokenKind::Number => {
                    let message = format!(
                        "the number `{text}` is not a part of the grammar, but it is accepted; the \
                         constants are `True` and `False`"
                    );
                    self.report("number-outside-grammar", Severity::Warning, span, message);
                }
                TokenKind::Operator => {
                    let is_binary = dialect().infix_operator(text);
                    let operator = is_binary.or_else(|| dialect().prefix_operator(text));
                    let operator = operator.expect("the token is an operator");
                    self.warn_about_spelling(span, operator.symbol());
                }
                TokenKind::Identifier => {
                    if let Some(constant) = find_constant(text) {
                        self.warn_about_spelling(span, constant);
                    }
                }
                _ => {}
            }
        }
    }

    /// Reports an operator or a constant that is not in the `standard` form.
    fn warn_about_spelling(&mut self, span: Span, standard: &str) {
        let text = self.text(span);
        if text != standard {
            let message =
                format!("`{text}` is not a part of the grammar; it is read as `{standard}`");
            self.report("alternative-spelling", Severity::Warning, span, message);
        }
    }

    /// Reads the names and the value of `first = second = ... = value`.
    fn parse_initial(&mut self, first: Span, mut rest: Span) -> Option<Element> {
        let mut names = vec![self.parse_name(first)];
        while let Some((name, others)) = self.split_once(rest, '=') {
            names.push(self.parse_name(name));
            rest = others;
        }
        if self.has_triplet(rest) {
            return None;
        }
        let text = self.text(rest);
        let value = InitialValue::parse(text);
        if value.is_none() {
            let message = format!(
                "expected one of the initial values `True`, `False` and `Random`, found `{text}`; \
                 an update rule is written with `*=`"
            );
            self.error("invalid-initial-value", rest, message);
        } else if let Some(constant) = find_constant(text) {
            self.warn_about_spelling(rest, constant);
        }
        Some(Element::Initial {
            targets: names.into_iter().collect::<Option<_>>()?,
            value: value?,
        })
    }

    /// Reports a comma, which has no meaning except in a triplet of numbers.
    fn has_triplet(&mut self, span: Span) -> bool {
        let Some(offset) = self.text(span).find(',') else {
            return false;
        };
        let start = span.start() + offset;
        let message = "`,` is only a part of a triplet `(concentration, decay, threshold)` of the \
                       PLDE mode, which is not supported";
        self.error("plde-triplet", Span::new(start, start + 1), message);
        true
    }
}
