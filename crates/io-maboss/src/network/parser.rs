use super::{Attribute, AttributeValue, BndModel, Element, NodeDecl, NodeItem};
use crate::file_kind::FileKind;
use crate::reader::Reader;
use biodivine_lib_io_core::{Expression, ParseError, Parsed, Span, TextInput};

/// Parses a `.bnd` file. See [`BndModel::parse`].
pub(super) fn parse(input: &str) -> Result<Parsed<BndModel>, ParseError> {
    let input = TextInput::new(input);
    let mut parser = Parser(Reader::new(FileKind::Network, &input));
    let mut elements = Vec::new();
    loop {
        let next = parser.0.peek();
        // This includes the comments inside of the previous declaration.
        let comments = parser.0.take_comments();
        elements.extend(comments.into_iter().map(Element::Comment));
        if next.is_none() {
            return parser.0.finish(BndModel { elements });
        }
        match parser.declaration() {
            Some(node) => elements.extend(node.map(Element::Node)),
            None => parser.skip_declaration(),
        }
    }
}

/// A method that returns `None` has reported a problem, and the caller must skip the declaration.
struct Parser<'a>(Reader<'a>);

impl Parser<'_> {
    /// Reads one declaration. The result is `Some(None)` when it is complete, but does not declare
    /// a valid node.
    fn declaration(&mut self) -> Option<Option<NodeDecl>> {
        let start = self.0.position();
        let is_word = |c: char| c.is_ascii_alphanumeric() || c == '_';
        let rest = self.0.rest();
        let word = &rest[..rest.find(|c| !is_word(c)).unwrap_or(rest.len())];
        let word_span = Span::new(start, start + word.len());
        if word.eq_ignore_ascii_case("node") {
            self.0.move_to(word_span.end());
            return self.node().map(Some);
        }

        let is_population = ["division", "death"]
            .iter()
            .any(|population| population.eq_ignore_ascii_case(word));
        let name = self.0.name("`node` or the name of a node")?;
        if is_population && self.0.peek() == Some('{') {
            let what = format!("`{name} {{ … }}`");
            self.0.population_error(word_span, &what);
            return None;
        }
        let has_comma = self.0.eat(',');
        if !has_comma && !self.0.eat(':') {
            return self.0.unexpected("`:` or `,` after the name of a node");
        }
        self.0.peek();
        let span = self.short_expression_span();
        let logic = self.0.expression(span);
        self.0.move_to(span.end());
        self.0.eat(';');
        let is_header = |logic: &Expression| {
            has_comma
                && name == "targets"
                && matches!(logic, Expression::Identifier { name, .. } if name == "factors")
        };
        // The header of a `.bnet` file is not a node.
        let node = logic.filter(|logic| !is_header(logic)).map(|logic| {
            let value = AttributeValue::Expression(logic);
            let attribute = Attribute {
                name: "logic".to_owned(),
                value,
            };
            NodeDecl {
                name: name.clone(),
                items: vec![NodeItem::Attribute(attribute)],
            }
        });
        Some(node)
    }

    /// The part of the code with the expression that starts here, when there can be no `;` after
    /// it. Then the expression ends before the first operand that has no operator before it.
    fn short_expression_span(&self) -> Span {
        let start = self.0.position();
        let text = self.0.rest();
        let mut open = 0usize;
        let mut has_operand = false;
        let mut offset = 0;
        // Only this expression is read: the rest of the file can be long, and without `;`.
        while let Some(c) = text[offset..].chars().next()
            && !matches!(c, ';' | '{' | '}')
        {
            let word = word_at(&text[offset..]);
            if !word.is_empty() {
                let is_operand = !is_operator(word);
                if is_operand && has_operand && open == 0 {
                    break;
                }
                has_operand = is_operand;
                offset += word.len();
                continue;
            }
            match c {
                '(' => open += 1,
                ')' => open = open.saturating_sub(1),
                _ => {}
            }
            has_operand = c == ')' || (has_operand && c.is_whitespace());
            offset += c.len_utf8();
        }
        Span::new(start, start + offset)
    }

    /// Reads a node after the word `node`.
    fn node(&mut self) -> Option<NodeDecl> {
        let name = self.0.name("the name of a node")?;
        self.0.expect('{')?;
        let mut items = Vec::new();
        loop {
            let next = self.0.peek();
            // This includes the comments inside of the previous attribute.
            let comments = self.0.take_comments();
            items.extend(comments.into_iter().map(NodeItem::Comment));
            match next {
                None => {
                    return self
                        .0
                        .unexpected(&format!("`}}` at the end of the node `{name}`"));
                }
                Some('}') => {
                    self.0.eat('}');
                    break;
                }
                Some(_) => match self.attribute() {
                    Some(attribute) => items.push(NodeItem::Attribute(attribute)),
                    None => {
                        let end = self.0.span_until(&[';', '}']).end();
                        self.0.move_to(end);
                        self.0.eat(';');
                    }
                },
            }
        }
        Some(NodeDecl { name, items })
    }

    /// Reads an attribute.
    fn attribute(&mut self) -> Option<Attribute> {
        let name = self.0.name("the name of an attribute or `}`")?;
        self.0.expect('=')?;
        let value = if self.0.peek() == Some('"') {
            AttributeValue::Text(self.string())
        } else {
            let span = self.0.span_until(&[';', '{', '}']);
            let expression = self.0.expression(span)?;
            self.0.move_to(span.end());
            AttributeValue::Expression(expression)
        };
        self.0.expect(';')?;
        Some(Attribute { name, value })
    }

    /// Reads the string at the current position.
    fn string(&mut self) -> String {
        let start = self.0.position() + 1;
        self.0.move_to(start);
        let content = self.0.span_until(&['"']);
        self.0.move_to(content.end());
        self.0.eat('"');
        unescape(self.0.text(content))
    }

    /// Moves to the end of a declaration that is not valid: after the first `;`, or after the first
    /// block.
    fn skip_declaration(&mut self) {
        let mut end = self.0.span_until(&[';', '{', '}']).end();
        self.0.move_to(end);
        if self.0.peek() == Some('{') {
            end = self.0.span_until(&['}']).end();
            self.0.move_to(end);
        }
        if let Some(c) = self.0.peek() {
            self.0.eat(c);
        }
    }
}

/// The name, number or word operator at the start of `text`. It is empty when there is none.
fn word_at(text: &str) -> &str {
    let is_number = text.starts_with(|c: char| c.is_ascii_digit() || c == '.');
    let is_part = |c: char| c.is_ascii_alphanumeric() || c == '_' || (is_number && c == '.');
    let mark = usize::from(text.starts_with(['$', '@']));
    let length = text[mark..].find(|c| !is_part(c));
    let word = &text[..length.map_or(text.len(), |length| mark + length)];
    // There can be an operator directly after a number, as in `1AND 2`.
    let operator = word.char_indices().find(|(i, _)| is_operator(&word[*i..]));
    match operator {
        Some((number, _)) if is_number => &word[..number],
        _ => word,
    }
}

fn is_operator(word: &str) -> bool {
    let mut operators = ["and", "or", "xor", "not"].iter();
    operators.any(|operator| operator.eq_ignore_ascii_case(word))
}

/// Replaces the escape sequences in the content of a string. MaBoSS keeps the backslash when the
/// sequence is not known.
fn unescape(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            result.push(c);
            continue;
        }
        match chars.next() {
            Some('a') => result.push('\u{7}'),
            Some('b') => result.push('\u{8}'),
            Some('f') => result.push('\u{c}'),
            Some('n') => result.push('\n'),
            Some('r') => result.push('\r'),
            Some('t') => result.push('\t'),
            Some('v') => result.push('\u{b}'),
            Some(c @ ('\'' | '"' | '\\')) => result.push(c),
            other => {
                result.push('\\');
                result.extend(other);
            }
        }
    }
    result
}
