use crate::ModelError;
use crate::dialect::{config_dialect, dialect};
use biodivine_lib_io_core::{
    Diagnostic, Dialect, Expression, IdentifierSpec, ParseError, Severity, Span, TextInput,
    TokenKind, parse_expression_at, tokenize,
};

/// The two files of the format. They have different rules for names and expressions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FileKind {
    /// A `.bnd` file.
    Network,
    /// A `.cfg` file.
    Config,
}

impl FileKind {
    fn dialect(self) -> &'static Dialect {
        match self {
            FileKind::Network => dialect(),
            FileKind::Config => config_dialect(),
        }
    }

    /// Whether `text` is a name in this file.
    pub(crate) fn is_name(self, text: &str) -> bool {
        let reserved: &[&str] = match self {
            FileKind::Network => &["and", "or", "xor", "not", "node", "single_expression"],
            FileKind::Config => &["true", "false"],
        };
        is_identifier(text) && !reserved.iter().any(|word| word.eq_ignore_ascii_case(text))
    }

    /// Returns `name` when it is valid in this file.
    pub(crate) fn check_name(self, name: &str) -> Result<String, ModelError> {
        if self.is_name(name) {
            Ok(name.to_owned())
        } else {
            let name = name.to_owned();
            Err(ModelError::InvalidName { name })
        }
    }

    /// Parses the expression in the given part of `code`. The diagnostics have positions in
    /// `input`, which has the same length but can have other characters in the comments.
    pub(crate) fn parse_expression(
        self,
        code: &TextInput,
        input: &TextInput,
        span: Span,
    ) -> Result<Expression, ParseError> {
        let report = |code: &str, span: Span, message: &str| {
            Diagnostic::at(input, code, Severity::Error, span, message)
        };
        let mut expression = match parse_expression_at(self.dialect(), code, span) {
            Ok(parsed) => parsed.into_value(),
            Err(error) => {
                let problems = error.diagnostics().iter();
                let problems = problems.map(|d| report(d.code(), d.span(), d.message()));
                let error = ParseError::new(problems.collect());
                return Err(error.expect("there is at least one problem"));
            }
        };
        if self == FileKind::Config {
            read_constants(&mut expression);
        }
        let mut problems = Vec::new();
        self.check_names(&expression, &mut |span, message| {
            problems.push(report("unexpected-token", span, message));
        });
        ParseError::new(problems).map_or(Ok(expression), Err)
    }

    /// Returns `expression` when it can be written to this file and read again.
    pub(crate) fn check_expression(self, expression: Expression) -> Result<Expression, ModelError> {
        let invalid = |reason: String| Err(ModelError::InvalidExpression { reason });
        if expression.depth() > Expression::MAX_DEPTH {
            let limit = Expression::MAX_DEPTH;
            return invalid(format!(
                "more than {limit} operators and calls contain each other"
            ));
        }
        let text = self.dialect().print_expression(&expression);
        let input = TextInput::new(&text);
        match self.parse_expression(&input, &input, Span::new(0, input.text().len())) {
            Ok(parsed) if parsed == expression => Ok(expression),
            Ok(_) => invalid(format!(
                "`{text}` has a different structure when it is read again"
            )),
            Err(error) => invalid(error.first().message().to_owned()),
        }
    }

    /// Reports the identifiers that have the form of a name, but are not valid in this file.
    fn check_names(self, expression: &Expression, report: &mut impl FnMut(Span, &str)) {
        match expression {
            Expression::Identifier { name, span } => {
                let is_valid = match name.strip_prefix(['$', '@']) {
                    Some(rest) if name.starts_with('$') => is_identifier(rest),
                    Some(rest) => self == FileKind::Network && self.is_name(rest),
                    None => self == FileKind::Network && self.is_name(name),
                };
                if !is_valid {
                    let expected = match self {
                        FileKind::Network => "a node, a parameter `$name` or a reference `@name`",
                        FileKind::Config => "a parameter `$name`",
                    };
                    report(*span, &format!("expected {expected}, found `{name}`"));
                }
            }
            Expression::Call { name, span, .. } if !self.is_name(name) => {
                report(*span, &format!("`{name}` is not the name of a function"));
            }
            _ => {}
        }
        for child in expression.children() {
            self.check_names(child, report);
        }
    }
}

fn is_identifier(text: &str) -> bool {
    IdentifierSpec::default().matches(text)
}

/// Whether `text` is a number of a `.cfg` file, without a sign.
pub(crate) fn is_number(text: &str) -> bool {
    tokenize(config_dialect(), text).is_ok_and(|tokens| {
        let whole = Span::new(0, text.len());
        matches!(&tokens[..], [token] if token.kind() == TokenKind::Number && token.span() == whole)
    })
}

/// Makes the words `TRUE` and `FALSE` literals, because they are numbers in a `.cfg` file.
fn read_constants(expression: &mut Expression) {
    match expression {
        Expression::Identifier { name, span } => {
            if ["true", "false"]
                .iter()
                .any(|word| word.eq_ignore_ascii_case(name))
            {
                *expression = Expression::literal(std::mem::take(name), *span);
            }
        }
        Expression::Literal { .. } => {}
        Expression::Call { arguments, .. } => arguments.iter_mut().for_each(read_constants),
        Expression::Nary { operands, .. } => operands.iter_mut().for_each(read_constants),
        Expression::Prefix { operand, .. } => read_constants(operand),
        Expression::Infix { left, right, .. } => {
            read_constants(left);
            read_constants(right);
        }
        Expression::Conditional {
            condition,
            on_true,
            on_false,
        } => {
            read_constants(condition);
            read_constants(on_true);
            read_constants(on_false);
        }
    }
}
