use crate::function::parse_function;
use crate::model::{AeonModel, Element, UpdateFunction};
use crate::{Annotation, ModelError, Regulation, Sign, VariableName};
use biodivine_lib_io_core::{
    Diagnostic, Expression, ParseError, Parsed, Severity, Span, TextInput,
};

/// Parses an `.aeon` file. See [`AeonModel::parse`].
pub(crate) fn parse(input: &str) -> Result<Parsed<AeonModel>, ParseError> {
    let input = TextInput::new(input);
    let mut parser = Parser {
        input: &input,
        diagnostics: Vec::new(),
    };
    let mut model = AeonModel::new();

    for line in input.lines() {
        let line_end = line.end();
        let line = line.trim(input.text());
        let text = parser.text(line);
        let element = if text.is_empty() {
            None
        } else if let Some(annotation) = text.strip_prefix("#!") {
            Some(Element::Annotation(Annotation::parse(annotation)))
        } else if text.starts_with('#') {
            // The whitespace at the end is a part of the comment.
            let comment = parser.text(Span::new(line.start() + 1, line_end));
            Some(Element::Comment(comment.to_owned()))
        } else if text.starts_with('$') {
            parser.parse_update_function(line).map(Element::Function)
        } else {
            parser.parse_regulation(line).map(Element::Regulation)
        };
        // A line with an error is not added, so it does not cause errors in other lines.
        for problem in element.map_or_else(Vec::new, |element| model.insert(element)) {
            parser.model_error(&problem.error, problem.span.unwrap_or(line));
        }
    }
    Parsed::from_diagnostics(model, parser.diagnostics)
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

    fn error(&mut self, code: &str, span: Span, message: impl Into<String>) {
        let diagnostic = Diagnostic::at(self.input, code, Severity::Error, span, message);
        self.diagnostics.push(diagnostic);
    }

    fn model_error(&mut self, error: &ModelError, span: Span) {
        let code = match error {
            ModelError::InvalidName { .. } => "invalid-name",
            ModelError::ConstantName { .. } => "constant-name",
            ModelError::DuplicateRegulation { .. } => "duplicate-regulation",
            ModelError::DuplicateFunction { .. } => "duplicate-function",
            ModelError::VariableFunctionClash { .. } => "variable-function-clash",
            ModelError::InconsistentArity { .. } => "inconsistent-function-arity",
            ModelError::InvalidFunction { .. }
            | ModelError::InvalidComment
            | ModelError::InvalidAnnotation => {
                unreachable!("text that was read from one line can be written again")
            }
        };
        self.error(code, span, error.to_string());
    }

    /// Reads a line `source -> target`. Returns `None` when it has an error.
    fn parse_regulation(&mut self, line: Span) -> Option<Regulation> {
        // A name cannot contain `-`, so the first one is the start of the arrow.
        let Some((source, arrow)) = self.split_at(line, '-') else {
            let message = "expected a regulation such as `source -> target`, an update function \
                           `$target: function`, or a comment `# text`";
            self.error("invalid-regulation", line, message);
            return None;
        };
        let text = self.text(arrow);
        let signs = [
            ('>', Sign::Positive),
            ('|', Sign::Negative),
            ('?', Sign::Unknown),
        ];
        let sign = signs.into_iter().find(|(c, _)| text.starts_with(*c));
        let Some((_, sign)) = sign else {
            let message = "expected the sign `>`, `|` or `?` directly after the `-`";
            self.error("invalid-regulation", arrow, message);
            return None;
        };
        let is_observable = !text[1..].starts_with('?');
        let arrow_length = if is_observable { 1 } else { 2 };
        let target = Span::new(arrow.start() + arrow_length, arrow.end());

        // Both names are checked, even if there is an error in the first one.
        let source = self.parse_name(source);
        let target = self.parse_name(target);
        let new = if is_observable {
            Regulation::new
        } else {
            Regulation::unobservable
        };
        Some(new(source?, target?, sign))
    }

    /// Reads a line `$target: function`. Returns `None` when it has an error.
    fn parse_update_function(&mut self, line: Span) -> Option<UpdateFunction> {
        let content = Span::new(line.start() + 1, line.end());
        let Some((target, function)) = self.split_at(content, ':') else {
            let message = "expected an update function such as `$target: function`";
            self.error("invalid-function", line, message);
            return None;
        };
        let target = self.parse_name(target);
        let function = self.parse_expression(function);
        Some(UpdateFunction {
            target: target?,
            function: function?,
        })
    }

    /// The parts of `span` before and after the first `separator`, which is an ASCII character.
    fn split_at(&self, span: Span, separator: char) -> Option<(Span, Span)> {
        let position = span.start() + self.text(span).find(separator)?;
        let before = Span::new(span.start(), position);
        Some((before, Span::new(position + 1, span.end())))
    }

    fn parse_name(&mut self, span: Span) -> Option<VariableName> {
        let span = span.trim(self.input.text());
        match VariableName::new(self.text(span)) {
            Ok(name) => Some(name),
            Err(error) => {
                self.model_error(&error, span);
                None
            }
        }
    }

    fn parse_expression(&mut self, span: Span) -> Option<Expression> {
        match parse_function(self.input, span.trim(self.input.text())) {
            Ok(function) => {
                self.diagnostics.extend_from_slice(function.warnings());
                Some(function.into_value())
            }
            Err(error) => {
                self.diagnostics.extend_from_slice(error.diagnostics());
                None
            }
        }
    }
}
