//! The `.cfg` file: the run configuration of a MaBoSS simulation.
//!
//! A `.cfg` file holds a sequence of declarations, in the order the file writes them:
//!
//! ```text
//! Decl        = Parameter | Setting | NodeAttribute | NodeSchedule | IStateGroup | Empty | Comment;
//! Parameter   = "$" Name "=" Expr ";"            (* a parameter of the model, e.g. a rate *)
//! Setting     = Key "=" Expr ";"                 (* a run setting: time_tick, max_time, … *)
//! NodeAttribute = Name "." Attr "=" Expr ";"     (* istate, is_internal, refstate, in_graph, … *)
//! NodeSchedule  = Name "." Attr "=" Time ":" Expr { "," … } ";"
//! IStateGroup   = "[" Name { "," Name } "] "." Attr "=" Primary "[" Levels "]" { "," … } ";"
//! Empty       = ";"
//! Comment     = "//" { any but a line break } | "/*" … "*/";
//! ```
//!
//! The expression of a declaration is the expression of [`crate::dialect`], restricted to the
//! operators the lexer of the format can produce: `!`, `+`, `-`, `*`, `/`, `<`, `>`, `^`, the
//! conditional `c ? a : b`, calls, names, parameters and numbers — `TRUE` and `FALSE` included,
//! which the lexer reads as the numbers 1 and 0. The reference grammar file declares wider
//! logical and comparison tokens (`&&`, `==`, `<=`, …); its lexer has no rule for them, so the
//! reference implementation never sees them and this crate does not read them either.
//!
//! # What the model holds
//!
//! Everything the file says: the declarations in order — parameter values, run settings, the
//! attributes of nodes (the initial states `istate` included, with the probabilistic form
//! `[A, B].istate = 0.5[0], 0.5[1];`), the schedules, and the comments with their kind and
//! text. The model does not interpret the settings: which keys the reference implementation
//! knows (`time_tick`, `max_time`, `sample_count`, `seed_pseudorandom`, …) is its business; the
//! model keeps every key with the expression it was given, and a conversion can report what it
//! did not carry. Only whitespace and the spelling of equivalent operators are lost: for every
//! model `m`, `parse(m.to_string())` equals `m`.
//!
//! # Population models
//!
//! A `.cfg` file belongs to a *population* model when it writes a `pop_istate` group, a
//! `custom_pop_output` expression or the `#cell(…)` marker. This crate reads and writes Boolean
//! models and rejects those with the `population-model` diagnostic. The key `init_pop` is a run
//! setting like any other and is not a marker: a plain model may set it.

use std::fmt::{self, Display};
use std::str::FromStr;

use biodivine_lib_io_core::{
    Diagnostic, Expression, ParseError, Parsed, Severity, Span, TextInput,
};

use crate::comment::{Comment, CommentKind};
use crate::dialect::FileKind;
use crate::expr::{ExprParser, Stop};
use crate::lexer::{self, Tok, TokKind};

/// A parsed `.cfg` file: the declarations of the run configuration, in file order.
///
/// # Example
///
/// ```
/// use biodivine_lib_io_maboss::RunConfigModel;
///
/// let text = "\
/// // the parameters of the model
/// $rate = 1/4;
/// max_time = 100;
/// A.istate = 1;
/// [B].istate = 0.5[0], 0.5[1];
/// ";
/// let model = RunConfigModel::parse(text).expect("the file is valid").into_value();
/// assert_eq!(model.parameters().count(), 1);
/// assert_eq!(model.run_settings().count(), 1);
/// assert_eq!(model.istate_groups().count(), 1);
/// let written = model.to_string();
/// assert_eq!(
///     RunConfigModel::parse(&written)
///         .expect("the writing parses back")
///         .into_value(),
///     model
/// );
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct RunConfigModel {
    elements: Vec<RunConfigElement>,
}

impl RunConfigModel {
    /// An empty configuration: no declarations at all.
    pub fn new() -> Self {
        Self {
            elements: Vec::new(),
        }
    }

    /// Reads a `.cfg` file.
    ///
    /// # Errors
    ///
    /// Returns a [`ParseError`] holding every diagnostic of the file: the lexical problems, the
    /// declarations that do not fit the grammar, and the `population-model` diagnostic of every
    /// marker of a population model.
    pub fn parse(input: &str) -> Result<Parsed<Self>, ParseError> {
        let text_input = TextInput::new(input);
        let (toks, diagnostics) = lexer::lex(&text_input, FileKind::Configuration);
        if !diagnostics.is_empty() {
            return Err(ParseError::new(diagnostics).expect("a lexical problem is a diagnostic"));
        }
        let mut parser = CfgParser::new(&toks, &text_input);
        let elements = parser.parse()?;
        Ok(Parsed::new(Self { elements }, Vec::new()))
    }

    /// The declarations of the model, in file order.
    pub fn elements(&self) -> &[RunConfigElement] {
        &self.elements
    }

    /// The parameter assignments `$name = expr;`, in file order.
    pub fn parameters(&self) -> impl Iterator<Item = &ParameterAssignment> {
        self.elements.iter().filter_map(|element| match element {
            RunConfigElement::Parameter(parameter) => Some(parameter),
            _ => None,
        })
    }

    /// The run settings `key = expr;`, in file order.
    pub fn run_settings(&self) -> impl Iterator<Item = &RunSetting> {
        self.elements.iter().filter_map(|element| match element {
            RunConfigElement::Setting(setting) => Some(setting),
            _ => None,
        })
    }

    /// The node attributes `NAME.attr = expr;`, in file order.
    pub fn node_attributes(&self) -> impl Iterator<Item = &NodeAttribute> {
        self.elements.iter().filter_map(|element| match element {
            RunConfigElement::NodeAttribute(attribute) => Some(attribute),
            _ => None,
        })
    }

    /// The schedules `NAME.attr = time: expr, …;`, in file order.
    pub fn schedules(&self) -> impl Iterator<Item = &NodeSchedule> {
        self.elements.iter().filter_map(|element| match element {
            RunConfigElement::NodeSchedule(schedule) => Some(schedule),
            _ => None,
        })
    }

    /// The initial-state groups `[A, B].istate = …;`, in file order.
    pub fn istate_groups(&self) -> impl Iterator<Item = &IStateGroup> {
        self.elements.iter().filter_map(|element| match element {
            RunConfigElement::IStateGroup(group) => Some(group),
            _ => None,
        })
    }

    /// Appends a declaration to the model.
    pub fn add_element(&mut self, element: RunConfigElement) {
        self.elements.push(element);
    }
}

impl Display for RunConfigModel {
    /// Writes the file: every declaration and every comment in file order.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for element in &self.elements {
            write_element(f, element)?;
        }
        Ok(())
    }
}

impl FromStr for RunConfigModel {
    type Err = ParseError;

    /// Reads a `.cfg` file. A parse never succeeds with complaints, so there are no warnings to
    /// drop; see [`RunConfigModel::parse`].
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Ok(Self::parse(s)?.into_value())
    }
}

/// One declaration of a `.cfg` file, or a comment.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum RunConfigElement {
    /// A parameter assignment `$name = expr;`.
    Parameter(ParameterAssignment),
    /// A run setting `key = expr;`.
    Setting(RunSetting),
    /// A node attribute `NAME.attr = expr;` — the initial state `istate` included.
    NodeAttribute(NodeAttribute),
    /// A schedule `NAME.attr = time: expr, …;`.
    NodeSchedule(NodeSchedule),
    /// An initial-state group `[A, B].istate = base[levels], …;`.
    IStateGroup(IStateGroup),
    /// The empty declaration `;`.
    Empty,
    /// A comment.
    Comment(Comment),
}

/// A parameter assignment `$name = expr;`: a value the rate expressions of the network read.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ParameterAssignment {
    name: String,
    expression: Expression,
}

impl ParameterAssignment {
    /// A parameter assignment for the parameter `name`, without its `$`.
    pub fn new(name: impl Into<String>, expression: Expression) -> Self {
        Self {
            name: name.into(),
            expression,
        }
    }

    /// The name of the parameter, without its `$`.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The expression that gives the value.
    pub fn expression(&self) -> &Expression {
        &self.expression
    }
}

/// A run setting `key = expr;`: a value of the simulation itself — `max_time`, `sample_count`,
/// `seed_pseudorandom` and the others the reference implementation knows.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RunSetting {
    key: String,
    expression: Expression,
}

impl RunSetting {
    /// A run setting for the key `key`.
    pub fn new(key: impl Into<String>, expression: Expression) -> Self {
        Self {
            key: key.into(),
            expression,
        }
    }

    /// The key of the setting, as the file wrote it.
    pub fn key(&self) -> &str {
        &self.key
    }

    /// The expression that gives the value.
    pub fn expression(&self) -> &Expression {
        &self.expression
    }
}

/// A node attribute `NAME.attr = expr;`: the initial state `istate` of a node, whether it is
/// internal, its reference state, or anything else the file assigns to it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct NodeAttribute {
    node: String,
    attribute: String,
    expression: Expression,
}

impl NodeAttribute {
    /// The attribute `attribute` of the node `node`.
    pub fn new(
        node: impl Into<String>,
        attribute: impl Into<String>,
        expression: Expression,
    ) -> Self {
        Self {
            node: node.into(),
            attribute: attribute.into(),
            expression,
        }
    }

    /// The name of the node, as the file wrote it.
    pub fn node(&self) -> &str {
        &self.node
    }

    /// The name of the attribute, as the file wrote it.
    pub fn attribute(&self) -> &str {
        &self.attribute
    }

    /// The expression that gives the value.
    pub fn expression(&self) -> &Expression {
        &self.expression
    }
}

/// One entry of a schedule: the expression that takes effect at the given time.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ScheduleEntry {
    time: String,
    expression: Expression,
}

impl ScheduleEntry {
    /// An entry that takes effect at the time written `time` (a number, kept as written).
    pub fn new(time: impl Into<String>, expression: Expression) -> Self {
        Self {
            time: time.into(),
            expression,
        }
    }

    /// The time of the entry, as the file wrote it.
    pub fn time(&self) -> &str {
        &self.time
    }

    /// The expression that takes effect at the time.
    pub fn expression(&self) -> &Expression {
        &self.expression
    }
}

/// A schedule `NAME.attr = time: expr, …;`: the values a node takes at the times of the
/// schedule.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct NodeSchedule {
    node: String,
    attribute: String,
    entries: Vec<ScheduleEntry>,
}

impl NodeSchedule {
    /// The schedule of the attribute `attribute` of the node `node`.
    pub fn new(
        node: impl Into<String>,
        attribute: impl Into<String>,
        entries: Vec<ScheduleEntry>,
    ) -> Self {
        Self {
            node: node.into(),
            attribute: attribute.into(),
            entries,
        }
    }

    /// The name of the node.
    pub fn node(&self) -> &str {
        &self.node
    }

    /// The name of the attribute, `schedule` in every file of the reference implementation.
    pub fn attribute(&self) -> &str {
        &self.attribute
    }

    /// The entries of the schedule, in file order.
    pub fn entries(&self) -> &[ScheduleEntry] {
        &self.entries
    }
}

/// One probabilistic entry of an initial-state group: the base expression and the levels it is
/// drawn between, as `[TNF].istate = 0.5[0], 0.5[1];` writes them.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct IStateTerm {
    base: Expression,
    levels: Vec<Expression>,
}

impl IStateTerm {
    /// The base expression with the levels between which it is drawn.
    pub fn new(base: Expression, levels: Vec<Expression>) -> Self {
        Self { base, levels }
    }

    /// The base expression.
    pub fn base(&self) -> &Expression {
        &self.base
    }

    /// The levels of the entry, in file order.
    pub fn levels(&self) -> &[Expression] {
        &self.levels
    }
}

/// An initial-state group `[A, B].istate = base[levels], …;`: the initial state the nodes of the
/// list take together.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct IStateGroup {
    nodes: Vec<String>,
    attribute: String,
    terms: Vec<IStateTerm>,
}

impl IStateGroup {
    /// The group of the nodes `nodes` for the attribute `attribute`.
    pub fn new(nodes: Vec<String>, attribute: impl Into<String>, terms: Vec<IStateTerm>) -> Self {
        Self {
            nodes,
            attribute: attribute.into(),
            terms,
        }
    }

    /// The nodes of the group, in file order.
    pub fn nodes(&self) -> &[String] {
        &self.nodes
    }

    /// The name of the attribute, `istate` in every file of the reference implementation.
    pub fn attribute(&self) -> &str {
        &self.attribute
    }

    /// The probabilistic entries of the group, in file order.
    pub fn terms(&self) -> &[IStateTerm] {
        &self.terms
    }
}

/// Writes one element of a `.cfg` file.
fn write_element(f: &mut fmt::Formatter<'_>, element: &RunConfigElement) -> fmt::Result {
    match element {
        RunConfigElement::Comment(comment) => write!(f, "{comment}"),
        RunConfigElement::Parameter(parameter) => writeln!(
            f,
            "${} = {};",
            parameter.name,
            crate::dialect::cached().print_expression(&parameter.expression)
        ),
        RunConfigElement::Setting(setting) => writeln!(
            f,
            "{} = {};",
            setting.key,
            crate::dialect::cached().print_expression(&setting.expression)
        ),
        RunConfigElement::NodeAttribute(attribute) => writeln!(
            f,
            "{}.{} = {};",
            attribute.node,
            attribute.attribute,
            crate::dialect::cached().print_expression(&attribute.expression)
        ),
        RunConfigElement::NodeSchedule(schedule) => {
            write!(f, "{}.{} = ", schedule.node, schedule.attribute)?;
            for (index, entry) in schedule.entries.iter().enumerate() {
                if index > 0 {
                    f.write_str(", ")?;
                }
                write!(
                    f,
                    "{}: {}",
                    entry.time,
                    crate::dialect::cached().print_expression(&entry.expression)
                )?;
            }
            f.write_str(";\n")
        }
        RunConfigElement::IStateGroup(group) => {
            write!(f, "[")?;
            for (index, node) in group.nodes.iter().enumerate() {
                if index > 0 {
                    f.write_str(", ")?;
                }
                write!(f, "{node}")?;
            }
            write!(f, "].{} = ", group.attribute)?;
            for (index, term) in group.terms.iter().enumerate() {
                if index > 0 {
                    f.write_str(", ")?;
                }
                write!(
                    f,
                    "{}[",
                    crate::dialect::cached().print_expression(&term.base)
                )?;
                for (level_index, level) in term.levels.iter().enumerate() {
                    if level_index > 0 {
                        f.write_str(", ")?;
                    }
                    write!(f, "{}", crate::dialect::cached().print_expression(level))?;
                }
                f.write_str("]")?;
            }
            f.write_str(";\n")
        }
        RunConfigElement::Empty => f.write_str(";\n"),
    }
}

/// The structural parser of a `.cfg` file.
struct CfgParser<'a> {
    toks: &'a [Tok],
    text: &'a str,
    input: &'a TextInput,
    i: usize,
    diagnostics: Vec<Diagnostic>,
    // The comments the parser met inside a declaration, where the grammar gives them no place of
    // their own; they join the elements right after the declaration, so that reading what was
    // written gives the same model.
    pending: Vec<Comment>,
}

impl<'a> CfgParser<'a> {
    fn new(toks: &'a [Tok], input: &'a TextInput) -> Self {
        Self {
            toks,
            text: input.text(),
            input,
            i: 0,
            diagnostics: Vec::new(),
            pending: Vec::new(),
        }
    }

    /// Skips the comment tokens at the current position, collecting them.
    fn skip_comments(&mut self) {
        while self
            .toks
            .get(self.i)
            .is_some_and(|tok| matches!(tok.kind, TokKind::CommentLine | TokKind::CommentBlock))
        {
            let tok = self.toks[self.i];
            self.pending.push(self.comment_of(tok));
            self.i += 1;
        }
    }

    /// Moves the collected comments after the last element written.
    fn flush_pending(&mut self, elements: &mut Vec<RunConfigElement>) {
        if !self.pending.is_empty() {
            let pending = std::mem::take(&mut self.pending);
            elements.extend(pending.into_iter().map(RunConfigElement::Comment));
        }
    }

    /// Parses the whole file.
    fn parse(&mut self) -> Result<Vec<RunConfigElement>, ParseError> {
        let mut elements: Vec<RunConfigElement> = Vec::new();
        while self.i < self.toks.len() {
            // Every round of the loop reads at least one token: a handler that fails reports its
            // problem and recovers, and a recovery that stands still is moved forward, so that a
            // broken file terminates with its diagnostics instead of looping.
            let before = self.i;
            let tok = self.toks[self.i];
            match tok.kind {
                TokKind::CommentLine | TokKind::CommentBlock => {
                    elements.push(RunConfigElement::Comment(self.comment_of(tok)));
                    self.i += 1;
                }
                TokKind::Semicolon => {
                    elements.push(RunConfigElement::Empty);
                    self.i += 1;
                }
                TokKind::Var => {
                    self.parse_parameter(&mut elements);
                    self.flush_pending(&mut elements);
                }
                TokKind::Ident => {
                    self.parse_ident_declaration(&mut elements);
                    self.flush_pending(&mut elements);
                }
                TokKind::OpenBracket => {
                    self.parse_istate_group(&mut elements);
                    self.flush_pending(&mut elements);
                }
                _ => {
                    self.diagnostics.push(self.error(
                        tok.span(),
                        "unexpected-token",
                        format!(
                            "`{}` cannot start a declaration; a .cfg file holds parameter \
                             assignments `$x = e;`, settings `k = e;`, node attributes \
                             `N.a = e;`, initial-state groups and comments",
                            tok.text(self.text)
                        ),
                    ));
                    self.recover();
                }
            }
            if self.i <= before {
                self.i = before + 1;
            }
        }
        if self.diagnostics.is_empty() {
            Ok(elements)
        } else {
            Err(ParseError::new(std::mem::take(&mut self.diagnostics)).expect("never empty"))
        }
    }

    /// `$name = expr ;`.
    fn parse_parameter(&mut self, elements: &mut Vec<RunConfigElement>) {
        let tok = self.toks[self.i];
        let name = tok.text(self.text)[1..].to_owned();
        self.i += 1;
        if !self.take_equal(&format!("the parameter `{name}`")) {
            self.recover();
            return;
        }
        let Some(expression) =
            self.parse_expression_value(Stop::Semicolon, &format!("the parameter `{name}`"))
        else {
            self.recover();
            return;
        };
        if !self.take_semicolon() {
            self.report_expected("`;` after the value of a parameter assignment");
            self.recover();
            return;
        }
        elements.push(RunConfigElement::Parameter(ParameterAssignment {
            name,
            expression,
        }));
    }

    /// A declaration that starts with a name: a setting, a node attribute, a schedule, or the
    /// `custom_pop_output` of a population model.
    fn parse_ident_declaration(&mut self, elements: &mut Vec<RunConfigElement>) {
        let tok = self.toks[self.i];
        let name = tok.text(self.text).to_owned();
        let next = self.toks.get(self.i + 1).map(|tok| tok.kind);
        if name == "custom_pop_output" && next == Some(TokKind::Equal) {
            self.diagnostics.push(
                self.error(
                    tok.span(),
                    "population-model",
                    "the declaration `custom_pop_output = …` is the output expression of a \
                 population model; this format reader reads Boolean models and rejects \
                 population models"
                        .to_owned(),
                ),
            );
            self.recover();
            return;
        }
        if next == Some(TokKind::Dot) {
            self.parse_node_attribute(elements);
            return;
        }
        if next != Some(TokKind::Equal) {
            self.report_expected(&format!("`=`, `.` after the name `{name}`"));
            self.recover();
            return;
        }
        self.i += 1; // past the name, at the `=`
        if !self.take_equal(&format!("the setting `{name}`")) {
            self.recover();
            return;
        }
        let Some(expression) =
            self.parse_expression_value(Stop::Semicolon, &format!("the setting `{name}`"))
        else {
            self.recover();
            return;
        };
        if !self.take_semicolon() {
            self.report_expected(&format!("`;` after the value of the setting `{name}`"));
            self.recover();
            return;
        }
        elements.push(RunConfigElement::Setting(RunSetting {
            key: name,
            expression,
        }));
    }

    /// `NAME.attr = expr ;` or `NAME.attr = time: expr, …;`.
    fn parse_node_attribute(&mut self, elements: &mut Vec<RunConfigElement>) {
        let node = self.toks[self.i].text(self.text).to_owned();
        self.i += 2; // the name and the `.`
        self.skip_comments();
        let Some(attr_tok) = self.toks.get(self.i) else {
            self.report_end();
            return;
        };
        if attr_tok.kind != TokKind::Ident {
            self.report_expected(&format!("the name of an attribute after `{node}.`"));
            self.recover();
            return;
        }
        let attribute = attr_tok.text(self.text).to_owned();
        self.i += 1;
        self.skip_comments();
        if !self.take_equal(&format!("the attribute `{attribute}` of the node `{node}`")) {
            self.recover();
            return;
        }
        self.skip_comments();
        // The schedule form: a time and a `:` where an expression would start. The two forms of
        // the grammar are told apart by exactly this lookahead.
        if self
            .toks
            .get(self.i)
            .is_some_and(|tok| tok.kind == TokKind::Number)
            && self
                .toks
                .get(self.i + 1)
                .is_some_and(|tok| tok.kind == TokKind::Colon)
        {
            self.parse_schedule(elements, &node, &attribute);
            return;
        }
        let Some(expression) = self.parse_expression_value(
            Stop::Semicolon,
            &format!("the value of `{node}.{attribute}`"),
        ) else {
            self.recover();
            return;
        };
        if !self.take_semicolon() {
            self.report_expected(&format!("`;` after the value of `{node}.{attribute}`"));
            self.recover();
            return;
        }
        elements.push(RunConfigElement::NodeAttribute(NodeAttribute {
            node,
            attribute,
            expression,
        }));
    }

    /// `time: expr, time: expr, … ;`, the value of a schedule.
    fn parse_schedule(
        &mut self,
        elements: &mut Vec<RunConfigElement>,
        node: &str,
        attribute: &str,
    ) {
        let mut entries: Vec<ScheduleEntry> = Vec::new();
        loop {
            self.skip_comments();
            let Some(tok) = self.toks.get(self.i) else {
                self.report_end();
                return;
            };
            if tok.kind != TokKind::Number {
                self.report_expected("the time of a schedule entry, a number");
                return;
            }
            let time = tok.text(self.text).to_owned();
            self.i += 1;
            self.skip_comments();
            if !self
                .toks
                .get(self.i)
                .is_some_and(|tok| tok.kind == TokKind::Colon)
            {
                self.report_expected(&format!("`:` after the time `{time}`"));
                return;
            }
            self.i += 1;
            let Some(expression) = self
                .parse_expression_value(Stop::CommaOrSemicolon, "the value of a schedule entry")
            else {
                return;
            };
            entries.push(ScheduleEntry { time, expression });
            self.skip_comments();
            match self.toks.get(self.i).map(|tok| tok.kind) {
                Some(TokKind::Comma) => {
                    self.i += 1;
                }
                Some(TokKind::Semicolon) => {
                    self.i += 1;
                    break;
                }
                _ => {
                    self.report_expected("`,` or `;` between the entries of a schedule");
                    return;
                }
            }
        }
        elements.push(RunConfigElement::NodeSchedule(NodeSchedule {
            node: node.to_owned(),
            attribute: attribute.to_owned(),
            entries,
        }));
    }

    /// `[A, B].attr = base[levels], … ;`.
    fn parse_istate_group(&mut self, elements: &mut Vec<RunConfigElement>) {
        self.i += 1; // the `[`
        let mut nodes: Vec<String> = Vec::new();
        loop {
            self.skip_comments();
            let Some(tok) = self.toks.get(self.i) else {
                self.report_end();
                return;
            };
            if tok.kind != TokKind::Ident {
                self.report_expected("the name of a node in the group");
                return;
            }
            nodes.push(tok.text(self.text).to_owned());
            self.i += 1;
            self.skip_comments();
            match self.toks.get(self.i).map(|tok| tok.kind) {
                Some(TokKind::Comma) => {
                    self.i += 1;
                }
                Some(TokKind::CloseBracket) => {
                    self.i += 1;
                    break;
                }
                _ => {
                    self.report_expected("`,` or `]` in the node group");
                    return;
                }
            }
        }
        self.skip_comments();
        if !self
            .toks
            .get(self.i)
            .is_some_and(|tok| tok.kind == TokKind::Dot)
        {
            self.report_expected("`.` after the node group");
            self.recover();
            return;
        }
        self.i += 1;
        self.skip_comments();
        let Some(attr_tok) = self.toks.get(self.i) else {
            self.report_end();
            return;
        };
        if attr_tok.kind != TokKind::Ident {
            self.report_expected("the name of an attribute after the node group");
            self.recover();
            return;
        }
        let attribute = attr_tok.text(self.text).to_owned();
        self.i += 1;
        self.skip_comments();
        if attribute.eq_ignore_ascii_case("pop_istate") {
            self.diagnostics.push(self.error(
                attr_tok.span(),
                "population-model",
                "the group `pop_istate` gives the initial states of a population of cells; this \
                 format reader reads Boolean models and rejects population models"
                    .to_owned(),
            ));
            self.recover();
            return;
        }
        if !self.take_equal("the initial-state group") {
            self.recover();
            return;
        }
        let mut terms: Vec<IStateTerm> = Vec::new();
        loop {
            self.skip_comments();
            let Some(base) = self.parse_primary("an entry of the initial-state group") else {
                return;
            };
            self.skip_comments();
            if !self
                .toks
                .get(self.i)
                .is_some_and(|tok| tok.kind == TokKind::OpenBracket)
            {
                self.report_expected("`[` after the base of an entry of the initial-state group");
                return;
            }
            self.i += 1;
            let mut levels: Vec<Expression> = Vec::new();
            loop {
                self.skip_comments();
                let Some(level) = self.parse_primary("a level of an entry") else {
                    return;
                };
                levels.push(level);
                self.skip_comments();
                match self.toks.get(self.i).map(|tok| tok.kind) {
                    Some(TokKind::Comma) => {
                        self.i += 1;
                    }
                    Some(TokKind::CloseBracket) => {
                        self.i += 1;
                        break;
                    }
                    _ => {
                        self.report_expected("`,` or `]` between the levels of an entry");
                        return;
                    }
                }
            }
            terms.push(IStateTerm { base, levels });
            self.skip_comments();
            match self.toks.get(self.i).map(|tok| tok.kind) {
                Some(TokKind::Comma) => {
                    self.i += 1;
                }
                Some(TokKind::Semicolon) => {
                    self.i += 1;
                    break;
                }
                _ => {
                    self.report_expected("`,` or `;` between the entries of the group");
                    return;
                }
            }
        }
        elements.push(RunConfigElement::IStateGroup(IStateGroup {
            nodes,
            attribute,
            terms,
        }));
    }

    /// One primary expression: a name, a parameter, a number, or a parenthesised expression.
    fn parse_primary(&mut self, what: &str) -> Option<Expression> {
        self.skip_comments();
        let tok = *self.toks.get(self.i)?;
        match tok.kind {
            TokKind::Number | TokKind::Var => {
                let expression = match tok.kind {
                    TokKind::Number => Expression::literal(tok.text(self.text), tok.span()),
                    _ => Expression::identifier(tok.text(self.text), tok.span()),
                };
                self.i += 1;
                Some(expression)
            }
            TokKind::Population => {
                self.diagnostics.push(self.error(
                    tok.span(),
                    "population-model",
                    format!(
                        "the marker `{}` refers to the number of cells of a population; this \
                         format reader reads Boolean models and rejects population models",
                        tok.text(self.text)
                    ),
                ));
                None
            }
            TokKind::OpenParen => {
                // The matching `)`, then the expression inside it.
                let close = self.matching_close_paren()?;
                let mut parser = ExprParser::new(self.toks, self.input, FileKind::Configuration);
                let outcome = match parser.parse(self.i + 1, Stop::Index(close)) {
                    Ok(outcome) => outcome,
                    Err(diagnostics) => {
                        self.collect_comments(&parser);
                        self.diagnostics.extend(diagnostics);
                        return None;
                    }
                };
                self.collect_comments(&parser);
                self.i = outcome.end;
                let expression = outcome.expression?;
                self.i += 1; // the `)`
                Some(expression)
            }
            _ => {
                self.report_expected(&format!("{what}: a name, a parameter or a number"));
                None
            }
        }
    }

    /// Parses an expression value that ends at `;`, reporting the diagnostics of the expression.
    fn parse_expression_value(&mut self, stop: Stop, what: &str) -> Option<Expression> {
        let mut parser = ExprParser::new(self.toks, self.input, FileKind::Configuration);
        let outcome = match parser.parse(self.i, stop) {
            Ok(outcome) => outcome,
            Err(diagnostics) => {
                self.collect_comments(&parser);
                self.diagnostics.extend(diagnostics);
                return None;
            }
        };
        self.collect_comments(&parser);
        self.i = outcome.end;
        match outcome.expression {
            Some(expression) => Some(expression),
            None => {
                self.report_expected(&format!("{what}: an expression"));
                None
            }
        }
    }

    /// The index of the `)` that closes the `(` at the current position.
    fn matching_close_paren(&mut self) -> Option<usize> {
        let mut depth = 0usize;
        let mut j = self.i;
        while j < self.toks.len() {
            match self.toks[j].kind {
                TokKind::OpenParen => depth += 1,
                TokKind::CloseParen => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(j);
                    }
                }
                _ => {}
            }
            j += 1;
        }
        self.report_end();
        None
    }

    /// Keeps the comments an expression skipped: they join the pending comments, after the
    /// declaration they came from.
    fn collect_comments(&mut self, parser: &ExprParser<'_>) {
        for tok in parser.comments() {
            let comment = self.comment_of(*tok);
            self.pending.push(comment);
        }
    }

    /// The comment token as a [`Comment`] of the model.
    fn comment_of(&self, tok: Tok) -> Comment {
        let kind = match tok.kind {
            TokKind::CommentLine => CommentKind::Line,
            _ => CommentKind::Block,
        };
        Comment::with_span(kind, &self.text[tok.start..tok.end])
    }

    /// Takes the `=` at the current position, skipping the comments before it.
    fn take_equal(&mut self, what: &str) -> bool {
        self.skip_comments();
        if self
            .toks
            .get(self.i)
            .is_some_and(|tok| tok.kind == TokKind::Equal)
        {
            self.i += 1;
            true
        } else {
            self.report_expected(&format!("`=`, after {what}"));
            false
        }
    }

    /// Takes the `;` at the current position, skipping the comments before it.
    fn take_semicolon(&mut self) -> bool {
        self.skip_comments();
        if self
            .toks
            .get(self.i)
            .is_some_and(|tok| tok.kind == TokKind::Semicolon)
        {
            self.i += 1;
            true
        } else {
            false
        }
    }

    /// Reports the token at the current position as not what the grammar expects next.
    fn report_expected(&mut self, expected: &str) {
        match self.toks.get(self.i) {
            Some(tok) => self.diagnostics.push(self.error(
                tok.span(),
                "unexpected-token",
                format!("expected {expected}, found `{}`", tok.text(self.text)),
            )),
            None => self.report_end(),
        }
    }

    /// Reports the end of the file where the grammar expects more.
    fn report_end(&mut self) {
        self.diagnostics.push(self.error(
            Span::new(0, self.text.len()),
            "unexpected-end-of-input",
            "the file ends where the declaration is not complete".to_owned(),
        ));
    }

    /// Recovers after a problem: at the `;` that ends the broken declaration.
    fn recover(&mut self) {
        while self.i < self.toks.len() && self.toks[self.i].kind != TokKind::Semicolon {
            self.i += 1;
        }
        if self.i < self.toks.len() {
            self.i += 1;
        }
    }

    fn error(&self, span: Span, code: &str, message: impl Into<String>) -> Diagnostic {
        Diagnostic::new(
            code,
            Severity::Error,
            span,
            self.input.position(span.start()),
            message.into(),
        )
    }
}
