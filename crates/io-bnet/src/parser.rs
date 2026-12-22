use crate::function::parse_function;
use crate::model::{BnetModel, Element, Header, Probability, Rule, VariableName};
use biodivine_lib_io_core::{
    Diagnostic, Expression, ParseError, Parsed, Severity, Span, TextInput,
};

/// Parses a `.bnet` file. See [`BnetModel::parse`].
pub(crate) fn parse(input: &str) -> Result<Parsed<BnetModel>, ParseError> {
    let input = TextInput::new(input);
    let mut parser = Parser {
        input: &input,
        diagnostics: Vec::new(),
    };
    let mut elements = Vec::new();
    let mut header = None;

    for line in input.lines() {
        let line_end = line.end();
        let line = line.trim(input.text());
        if line.start() == line.end() {
            continue;
        }
        if parser.text(line).starts_with('#') {
            // The whitespace at the end is a part of the comment.
            let comment = parser.text(Span::new(line.start() + 1, line_end));
            elements.push(Element::Comment(comment.to_owned()));
            continue;
        }
        if header.is_none() {
            let (value, is_header) = parser.parse_header(line);
            header = Some(value);
            if is_header {
                continue;
            }
        }
        elements.extend(parser.parse_rule(line).map(Element::Rule));
    }

    if header.is_none() {
        let end = input.text().len();
        let message = "expected the header `targets, factors`, found the end of the file";
        parser.error("missing-header", Span::new(end, end), message);
    }
    let header = header.unwrap_or_default();
    Parsed::from_diagnostics(BnetModel { header, elements }, parser.diagnostics)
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

    /// Reads the first line of the file, and decides if it is a header at all. When it is not, it
    /// must be read as a rule, so that all problems of the file are found.
    fn parse_header(&mut self, line: Span) -> (Header, bool) {
        let text = self.text(line).to_ascii_lowercase();
        let columns: Vec<&str> = text.split(',').map(str::trim).collect();
        let (uses_functions, has_probabilities) = match columns.as_slice() {
            ["targets", "factors"] => (false, false),
            ["targets", "functions"] => (true, false),
            ["targets", "factors", "probabilities"] => (false, true),
            ["targets", "functions", "probabilities"] => (true, true),
            ["targets", ..] => {
                let message = "expected `targets, factors` or `targets, functions`, optionally \
                               followed by `, probabilities`";
                self.error("invalid-header", line, message);
                (false, false)
            }
            _ => {
                let message = "expected the header `targets, factors` before the rules";
                self.error("missing-header", line, message);
                return (Header::default(), false);
            }
        };
        let header = Header {
            uses_functions,
            has_probabilities,
        };
        (header, true)
    }

    /// Reads a line as a rule. Returns `None` when the line has an error.
    fn parse_rule(&mut self, line: Span) -> Option<Rule> {
        let errors_before = self.diagnostics.len();
        for (offset, _) in self.text(line).match_indices('[') {
            let start = line.start() + offset;
            let message = "`[` is temporal syntax, which is only a part of the extended format";
            self.error("temporal-syntax", Span::new(start, start + 1), message);
        }
        if self.diagnostics.len() > errors_before {
            return None;
        }

        let columns = self.split_columns(line);
        let (target, function, probability) = match columns.as_slice() {
            [target, function] => (*target, *function, None),
            [target, function, probability] => (*target, *function, Some(*probability)),
            columns => {
                let message = format!(
                    "expected `target, function` or `target, function, probability`, but the \
                     number of columns is {}",
                    columns.len()
                );
                self.error("invalid-rule", line, message);
                return None;
            }
        };

        // Each column is checked, even if there is an error in another one.
        let target = self.parse_target(target);
        let function = self.parse_rule_function(function);
        let probability = match probability {
            Some(span) => self.parse_probability(span).map(Some),
            None => Some(None),
        };
        Some(Rule {
            target: target?,
            function: function?,
            probability: probability?,
        })
    }

    /// Splits a line at the commas that are not between the arguments of a call.
    fn split_columns(&self, line: Span) -> Vec<Span> {
        let mut columns = Vec::new();
        let mut start = line.start();
        let mut open = 0usize;
        for (offset, c) in self.text(line).char_indices() {
            match c {
                '(' => open += 1,
                ')' => open = open.saturating_sub(1),
                ',' if open == 0 => {
                    let end = line.start() + offset;
                    columns.push(Span::new(start, end));
                    start = end + 1;
                }
                _ => {}
            }
        }
        columns.push(Span::new(start, line.end()));
        let trim = |column: Span| column.trim(self.input.text());
        columns.into_iter().map(trim).collect()
    }

    fn parse_target(&mut self, span: Span) -> Option<VariableName> {
        match VariableName::new(self.text(span)) {
            Ok(name) => Some(name),
            Err(error) => {
                self.error("invalid-name", span, error.to_string());
                None
            }
        }
    }

    fn parse_rule_function(&mut self, span: Span) -> Option<Expression> {
        let function = match parse_function(self.input, span) {
            Ok(function) => function,
            Err(error) => {
                self.diagnostics.extend_from_slice(error.diagnostics());
                return None;
            }
        };
        for (offset, operator) in self.text(span).match_indices("=>") {
            let start = span.start() + offset;
            let span = Span::new(start, start + operator.len());
            let message = "`=>` is not a part of the grammar, but it is accepted";
            self.report("operator-outside-grammar", Severity::Warning, span, message);
        }
        Some(function)
    }

    fn parse_probability(&mut self, span: Span) -> Option<Probability> {
        let text = self.text(span);
        let probability = Probability::parse(text);
        if probability.is_none() {
            let message = format!("expected a number between 0 and 1, found `{text}`");
            self.error("invalid-probability", span, message);
        }
        probability
    }
}
