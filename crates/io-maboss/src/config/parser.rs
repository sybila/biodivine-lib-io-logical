use super::{
    IStateGroup, IStateTerm, NodeAttribute, NodeSchedule, ParameterAssignment, RunConfigElement,
    RunConfigModel, RunSetting, ScheduleEntry,
};
use crate::file_kind::{FileKind, is_number};
use crate::reader::Reader;
use biodivine_lib_io_core::{Expression, ParseError, Parsed, Span, TextInput};

/// The only setting that is an expression about a population of cells.
pub(super) const POPULATION_SETTING: &str = "custom_pop_output";

/// Parses a `.cfg` file. See [`RunConfigModel::parse`].
pub(super) fn parse(input: &str) -> Result<Parsed<RunConfigModel>, ParseError> {
    let input = TextInput::new(input);
    let mut parser = Parser(Reader::new(FileKind::Config, &input));
    let mut elements = Vec::new();
    loop {
        let next = parser.0.peek();
        // This includes the comments inside of the previous declaration.
        let comments = parser.0.take_comments();
        elements.extend(comments.into_iter().map(RunConfigElement::Comment));
        if next.is_none() {
            return parser.0.finish(RunConfigModel { elements });
        }
        if parser.0.eat(';') {
            continue;
        }
        match parser.declaration() {
            Some(element) => elements.push(element),
            None => parser.skip_declaration(),
        }
    }
}

/// A method that returns `None` has reported a problem, and the caller must skip the declaration.
struct Parser<'a>(Reader<'a>);

impl Parser<'_> {
    fn declaration(&mut self) -> Option<RunConfigElement> {
        let start = self.0.position();
        if self.0.eat('$') {
            if self.0.rest().starts_with(char::is_whitespace) {
                return self.0.unexpected("the name of a parameter");
            }
            let name = self.0.name("the name of a parameter")?;
            self.0.expect('=')?;
            let value = self.last_expression()?;
            let parameter = ParameterAssignment { name, value };
            return Some(RunConfigElement::Parameter(parameter));
        }
        if self.0.eat('[') {
            return self.group().map(RunConfigElement::IStateGroup);
        }

        let name = self.0.name("a declaration")?;
        if name == POPULATION_SETTING && self.0.peek() == Some('=') {
            let span = Span::new(start, start + name.len());
            self.0.population_error(span, "`custom_pop_output`");
            return None;
        }
        if self.0.eat('=') {
            let value = self.last_expression()?;
            let setting = RunSetting { key: name, value };
            return Some(RunConfigElement::Setting(setting));
        }
        if !self.0.eat('.') {
            return self.0.unexpected("`=` or `.`");
        }

        let node = name;
        let name = self.0.name("the name of an attribute")?;
        self.0.expect('=')?;
        self.0.peek();
        let value = self.0.span_until(&[';']);
        if self.schedule_time(value).is_some() {
            let entries = self.0.split(value).into_iter();
            // All entries are read before the result is used, so that all problems are found.
            let entries: Vec<_> = entries.map(|entry| self.schedule_entry(entry)).collect();
            let entries = entries.into_iter().collect::<Option<_>>()?;
            self.end_at(value)?;
            return Some(RunConfigElement::NodeSchedule(NodeSchedule {
                node,
                name,
                entries,
            }));
        }
        let value = self.last_expression()?;
        let attribute = NodeAttribute { node, name, value };
        Some(RunConfigElement::NodeAttribute(attribute))
    }

    /// Reads the expression at the end of a declaration, and the `;` after it.
    fn last_expression(&mut self) -> Option<Expression> {
        let span = self.0.span_until(&[';']);
        let expression = self.0.expression(span)?;
        self.end_at(span)?;
        Some(expression)
    }

    /// Reads the `;` after the last part of a declaration.
    fn end_at(&mut self, last: Span) -> Option<()> {
        self.0.move_to(last.end());
        self.0.expect(';')
    }

    /// The time at the start of a schedule entry, and the offset of the `:` after it. A `:` can also
    /// be a part of an expression, but then the text before it has a `?` and is not a number.
    fn schedule_time(&self, entry: Span) -> Option<(String, usize)> {
        let text = self.0.code_of(entry);
        let colon = text.find(':')?;
        let time = text[..colon].trim();
        is_number(time).then(|| (time.to_owned(), entry.start() + colon))
    }

    fn schedule_entry(&mut self, entry: Span) -> Option<ScheduleEntry> {
        let Some((time, colon)) = self.schedule_time(entry) else {
            self.0.move_to(entry.start());
            self.0.peek();
            return self.0.unexpected("a time and a value, as in `20: 0.5`");
        };
        let value = self.0.expression(Span::new(colon + 1, entry.end()))?;
        Some(ScheduleEntry { time, value })
    }

    /// Reads the initial states of a group of nodes, after the first `[`.
    fn group(&mut self) -> Option<IStateGroup> {
        let mut nodes = vec![self.0.name("the name of a node")?];
        while self.0.eat(',') {
            nodes.push(self.0.name("the name of a node")?);
        }
        self.0.expect(']')?;
        self.0.expect('.')?;
        self.0.peek();
        let start = self.0.position();
        let name = self.0.name("the attribute `istate`")?;
        let span = Span::new(start, self.0.position());
        if name.eq_ignore_ascii_case("pop_istate") {
            self.0.population_error(span, "`pop_istate`");
            return None;
        }
        if !name.eq_ignore_ascii_case("istate") {
            let message = format!("expected the attribute `istate`, found `{name}`");
            self.0.error("unexpected-token", span, message);
            return None;
        }
        self.0.expect('=')?;
        let value = self.0.span_until(&[';']);
        let terms = self.0.split(value).into_iter();
        let terms: Vec<_> = terms.map(|term| self.group_term(term)).collect();
        let terms = terms.into_iter().collect::<Option<_>>()?;
        self.end_at(value)?;
        Some(IStateGroup { nodes, terms })
    }

    fn group_term(&mut self, term: Span) -> Option<IStateTerm> {
        let term = term.trim(self.0.code());
        let text = self.0.code_of(term);
        let Some((probability, _)) = text.split_once('[').filter(|_| text.ends_with(']')) else {
            self.0.move_to(term.start());
            return self
                .0
                .unexpected("a probability and a list of states, as in `0.5 [0, 1]`");
        };
        let open = term.start() + probability.len();
        let probability = self.0.expression(Span::new(term.start(), open));
        let states = self
            .0
            .split(Span::new(open + 1, term.end() - 1))
            .into_iter();
        let states: Vec<_> = states.map(|state| self.0.expression(state)).collect();
        Some(IStateTerm {
            probability: probability?,
            states: states.into_iter().collect::<Option<_>>()?,
        })
    }

    /// Moves to the end of a declaration that is not valid, which is the next `;`.
    fn skip_declaration(&mut self) {
        let end = self.0.span_until(&[';']).end();
        self.0.move_to(end);
        self.0.eat(';');
    }
}
