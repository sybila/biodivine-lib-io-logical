use crate::comment::Comment;
use crate::file_kind::FileKind;
use biodivine_lib_io_core::{
    Diagnostic, Expression, ParseError, Parsed, Severity, Span, TextInput,
};
use std::collections::VecDeque;

/// What the parsers of the two files have in common: comments, names, and finding the end of an
/// expression.
///
/// A method that returns `None` has reported a problem.
pub(crate) struct Reader<'a> {
    kind: FileKind,
    input: &'a TextInput,
    /// The input, but with spaces in place of comments and of the content of strings. Everything
    /// that is not a space is therefore a part of a declaration. Offsets are the same.
    code: TextInput,
    /// The comments that were not taken yet, with the offsets where they start.
    comments: VecDeque<(usize, Comment)>,
    position: usize,
    diagnostics: Vec<Diagnostic>,
}

impl<'a> Reader<'a> {
    pub(crate) fn new(kind: FileKind, input: &'a TextInput) -> Self {
        let mut reader = Self {
            kind,
            input,
            code: TextInput::new(""),
            comments: VecDeque::new(),
            position: 0,
            diagnostics: Vec::new(),
        };
        reader.code = TextInput::new(&reader.read_comments());
        reader
    }

    /// Finds the comments and strings of the whole file, and returns the text of
    /// [`Reader::code`].
    fn read_comments(&mut self) -> String {
        let text = self.input.text();
        let mut code = String::with_capacity(text.len());
        let mut position = 0;
        while let Some(offset) = text[position..].find(['/', '#', '"']) {
            let start = position + offset;
            code.push_str(&text[position..start]);
            if let Some(length) = self.read_comment(start) {
                push_spaces(&mut code, length);
                position = start + length;
                continue;
            }
            code.push_str(&text[start..start + 1]);
            position = start + 1;
            let rest = &text[position..];
            if self.kind == FileKind::Network && text[start..].starts_with('"') {
                let length = string_length(rest);
                push_spaces(&mut code, length);
                position += length;
                if position < text.len() {
                    code.push('"');
                    position += 1;
                } else {
                    let message = "this string is never closed";
                    self.error("unterminated-string", Span::new(start, start + 1), message);
                }
            } else if text[start..].starts_with('#')
                && rest
                    .get(..4)
                    .is_some_and(|word| word.eq_ignore_ascii_case("cell"))
            {
                self.population_error(Span::new(start, start + 5), "`#cell`");
            }
        }
        code.push_str(&text[position..]);
        code
    }

    /// Reads the comment at the given offset, if there is one, and returns its length.
    fn read_comment(&mut self, start: usize) -> Option<usize> {
        let text = self.input.text();
        let rest = &text[start..];
        if let Some(comment) = rest.strip_prefix("/*") {
            let end = comment.find("*/").unwrap_or_else(|| {
                let message = "this comment is never closed";
                self.error("unterminated-comment", Span::new(start, start + 2), message);
                comment.len()
            });
            self.add_comment(start, &comment[..end]);
            return Some(rest.len().min(end + 4));
        }
        // The mark `#` starts a comment only at the beginning of a line.
        let is_line_start = start == 0 || text[..start].ends_with(['\n', '\r']);
        let mark = if self.kind == FileKind::Network && is_line_start && rest.starts_with('#') {
            // The text of an annotation is the same as in the comment `//#!`.
            usize::from(!rest.starts_with("#!"))
        } else if rest.starts_with("//") {
            2
        } else {
            return None;
        };
        let end = rest.find(['\n', '\r']).unwrap_or(rest.len());
        self.add_comment(start, &rest[mark..end]);
        Some(end)
    }

    fn add_comment(&mut self, start: usize, text: &str) {
        let comment = Comment::new(text).expect("a comment with several lines ends at `*/`");
        self.comments.push_back((start, comment));
    }

    /// The result of parsing. A population model has many parts that look like errors, so only the
    /// reason why it cannot be read is reported.
    pub(crate) fn finish<T>(mut self, value: T) -> Result<Parsed<T>, ParseError> {
        let is_population = |diagnostic: &Diagnostic| diagnostic.code() == "population-model";
        if self.diagnostics.iter().any(is_population) {
            self.diagnostics.retain(is_population);
        }
        self.diagnostics
            .sort_by_key(|diagnostic| diagnostic.span().start());
        Parsed::from_diagnostics(value, self.diagnostics)
    }

    pub(crate) fn error(&mut self, code: &str, span: Span, message: impl Into<String>) {
        let diagnostic = Diagnostic::at(self.input, code, Severity::Error, span, message);
        self.diagnostics.push(diagnostic);
    }

    pub(crate) fn population_error(&mut self, span: Span, what: &str) {
        let message = format!(
            "{what} is a part of a model with a population of cells, which is not supported"
        );
        self.error("population-model", span, message);
    }

    /// Reports that something else than `expected` is at the current position.
    pub(crate) fn unexpected<T>(&mut self, expected: &str) -> Option<T> {
        let rest = self.rest();
        let is_word = |c: char| c.is_alphanumeric() || c == '_';
        let word = rest.find(|c| !is_word(c)).unwrap_or(rest.len());
        let symbol = rest.chars().next().map_or(0, char::len_utf8);
        let span = Span::new(self.position, self.position + word.max(symbol));
        match self.text(span) {
            "" => {
                let message = format!("expected {expected}, found the end of the file");
                self.error("unexpected-end-of-input", span, message);
            }
            found => {
                let message = format!("expected {expected}, found `{found}`");
                self.error("unexpected-token", span, message);
            }
        }
        None
    }

    /// The text of the file, with the comments.
    pub(crate) fn text(&self, span: Span) -> &'a str {
        span.text(self.input.text())
            .expect("the span is a part of the input")
    }

    /// The file with spaces in place of comments and of the content of strings.
    pub(crate) fn code(&self) -> &str {
        self.code.text()
    }

    /// The code after the current position.
    pub(crate) fn rest(&self) -> &str {
        &self.code.text()[self.position..]
    }

    pub(crate) fn position(&self) -> usize {
        self.position
    }

    pub(crate) fn move_to(&mut self, position: usize) {
        self.position = position;
    }

    /// Moves to the next part of a declaration, and returns its first character.
    pub(crate) fn peek(&mut self) -> Option<char> {
        self.position = self.code.text().len() - self.rest().trim_start().len();
        self.rest().chars().next()
    }

    /// Reads the character `c`, if it is the next one.
    pub(crate) fn eat(&mut self, c: char) -> bool {
        let found = self.peek() == Some(c);
        if found {
            self.position += c.len_utf8();
        }
        found
    }

    pub(crate) fn expect(&mut self, c: char) -> Option<()> {
        match self.eat(c) {
            true => Some(()),
            false => self.unexpected(&format!("`{c}`")),
        }
    }

    /// Reads a name. The argument says what the name is for.
    pub(crate) fn name(&mut self, expected: &str) -> Option<String> {
        self.peek();
        let is_part = |c: char| c.is_ascii_alphanumeric() || c == '_';
        let rest = self.rest();
        let name = &rest[..rest.find(|c| !is_part(c)).unwrap_or(rest.len())];
        if !self.kind.is_name(name) {
            return self.unexpected(expected);
        }
        let name = name.to_owned();
        self.position += name.len();
        Some(name)
    }

    /// The part of the code from the current position to the next of the `ends`, or to the end of
    /// the file.
    pub(crate) fn span_until(&self, ends: &[char]) -> Span {
        let rest = self.rest();
        let length = rest.find(ends).unwrap_or(rest.len());
        Span::new(self.position, self.position + length)
    }

    /// Splits a part of the code at the commas that are not inside of brackets.
    pub(crate) fn split(&self, span: Span) -> Vec<Span> {
        let mut parts = Vec::new();
        let mut start = span.start();
        let mut open = 0usize;
        for (offset, c) in self.code_of(span).char_indices() {
            match c {
                '(' | '[' => open += 1,
                ')' | ']' => open = open.saturating_sub(1),
                ',' if open == 0 => {
                    let end = span.start() + offset;
                    parts.push(Span::new(start, end));
                    start = end + 1;
                }
                _ => {}
            }
        }
        parts.push(Span::new(start, span.end()));
        parts
    }

    /// The code in the given span.
    pub(crate) fn code_of(&self, span: Span) -> &str {
        span.text(self.code.text())
            .expect("the span is a part of the code")
    }

    /// Parses the expression in the given part of the code.
    pub(crate) fn expression(&mut self, span: Span) -> Option<Expression> {
        match self.kind.parse_expression(&self.code, self.input, span) {
            Ok(expression) => Some(expression),
            Err(error) => {
                self.diagnostics.extend_from_slice(error.diagnostics());
                None
            }
        }
    }

    /// The comments that start before the current position and were not taken yet.
    pub(crate) fn take_comments(&mut self) -> Vec<Comment> {
        let count = self
            .comments
            .iter()
            .take_while(|(start, _)| *start < self.position)
            .count();
        let comments = self.comments.drain(..count);
        comments.map(|(_, comment)| comment).collect()
    }
}

/// The length of the content of a string, up to the closing quote.
fn string_length(text: &str) -> usize {
    let mut is_escaped = false;
    let end = text.find(|c| {
        let is_end = c == '"' && !is_escaped;
        is_escaped = c == '\\' && !is_escaped;
        is_end
    });
    end.unwrap_or(text.len())
}

fn push_spaces(code: &mut String, count: usize) {
    code.extend(std::iter::repeat_n(' ', count));
}
