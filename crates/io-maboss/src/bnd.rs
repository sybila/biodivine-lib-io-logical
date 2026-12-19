//! The `.bnd` file: a Boolean network whose dynamics are stochastic transition rates.
//!
//! A `.bnd` file holds a sequence of declarations, in the order the file writes them:
//!
//! ```text
//! Decl     = NodeDecl | Shorthand | SingleExpression | TargetsFactorsHeader | Comment;
//! NodeDecl = "node" Name "{" { Item } "}"
//!          | Name ":" Expr [ ";" ]              (* the logic of a node, written compactly *)
//!          | Name "," Expr [ ";" ]              (* the same, with a comma; `targets , factors`
//!                                                  is the header of the old `.bnet` shape and
//!                                                  is not a node — the reference grammar drops
//!                                                  it, this crate keeps it as its own element *)
//! Item     = Name "=" ( Expr | String ) ";" | Comment;
//! Comment  = "//" { any but a line break } | "/*" … "*/" | "#" { any but a line break };
//! ```
//!
//! An expression is the arithmetic and Boolean expression of [`crate::dialect`]: names of nodes,
//! parameters `$name`, aliases `@name` of the attributes of the node, numbers, the operators of
//! the table, calls of the functions a user links into the simulation, and the conditional
//! `c ? a : b`. The rates of the format are such expressions — the reference implementation
//! evaluates them to get the dynamics; this crate reads and writes them, and says nothing about
//! what they mean.
//!
//! # What the model holds
//!
//! Everything the file says: the declarations in order, the attributes of every node under the
//! name the file gave them (`logic`, `rate_up`, `rate_down` and any other), their expressions or
//! strings, the comments with their kind and text, and the compact declarations with the
//! separator and the optional semicolon they were written with. Only whitespace, redundant
//! parentheses and the spelling of equivalent operators are lost: for every model `m`,
//! `parse(m.to_string())` equals `m`.
//!
//! # Population models
//!
//! A `.bnd` file can declare a *population* model — a model of a population of cells, with
//! `DIVISION { … }` and `DEATH { … }` declarations, daughter rates `A.DAUGHTER1 = …` and cell
//! references `#CELL(…)`. This crate reads and writes Boolean models and rejects a population
//! model with the `population-model` diagnostic, naming every marker it met. The reference
//! implementation reads population models with a different parser; the markers are the ones its
//! grammar gates behind that parser.

use std::fmt::{self, Display};
use std::str::FromStr;

use biodivine_lib_io_core::{
    Diagnostic, Expression, ParseError, Parsed, Severity, Span, TextInput,
};

use crate::comment::{Comment, CommentKind};
use crate::dialect::{FileKind, cached};
use crate::expr::{ExprParser, Stop};
use crate::lexer::{self, Tok, TokKind};

/// A parsed `.bnd` file: the declarations of the network, in the order the file writes them.
///
/// # Example
///
/// ```
/// use biodivine_lib_io_maboss::BndModel;
///
/// let text = "\
/// // a two-node network
/// node A {
///     rate_up = 0;
///     rate_down = 0;
/// }
/// node B {
///     logic = A;
///     rate_up = @logic ? 1.0 : 0.0;
///     rate_down = @logic ? 0.0 : 1.0;
/// }
/// ";
/// let model = BndModel::parse(text).expect("the file is valid").into_value();
/// assert_eq!(model.nodes().count(), 2);
/// let written = model.to_string();
/// assert_eq!(
///     BndModel::parse(&written)
///         .expect("the writing parses back")
///         .into_value(),
///     model
/// );
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct BndModel {
    elements: Vec<Element>,
}

impl BndModel {
    /// An empty model: no declarations at all.
    pub fn new() -> Self {
        Self {
            elements: Vec::new(),
        }
    }

    /// Reads a `.bnd` file.
    ///
    /// # Errors
    ///
    /// Returns a [`ParseError`] holding every diagnostic of the file: the lexical problems, the
    /// declarations that do not fit the grammar, and the `population-model` diagnostic of every
    /// marker of a population model. A population model is rejected, not read.
    pub fn parse(input: &str) -> Result<Parsed<Self>, ParseError> {
        let text_input = TextInput::new(input);
        let (toks, mut diagnostics) = lexer::lex(&text_input, FileKind::Network);
        if !diagnostics.is_empty() {
            return Err(ParseError::new(diagnostics).expect("a lexical problem is a diagnostic"));
        }
        let mut parser = BndParser::new(&toks, &text_input);
        let elements = parser.parse()?;
        diagnostics.extend(parser.into_diagnostics());
        if !diagnostics.is_empty() {
            return Err(ParseError::new(diagnostics).expect("a problem is a diagnostic"));
        }
        Ok(Parsed::new(Self { elements }, Vec::new()))
    }

    /// The declarations of the model, in file order: nodes, compact declarations, single
    /// expressions, the `targets , factors` header and comments.
    pub fn elements(&self) -> &[Element] {
        &self.elements
    }

    /// The `node NAME { … }` declarations, in file order.
    pub fn nodes(&self) -> impl Iterator<Item = &NodeDecl> {
        self.elements.iter().filter_map(|element| match element {
            Element::Node(node) => Some(node),
            _ => None,
        })
    }

    /// The compact declarations `NAME : expr` and `NAME , expr`, in file order. Each one is a
    /// node of the network whose logic is its expression.
    pub fn shorthand_nodes(&self) -> impl Iterator<Item = &ShorthandNode> {
        self.elements.iter().filter_map(|element| match element {
            Element::Shorthand(node) => Some(node),
            _ => None,
        })
    }

    /// The declaration of the node called `name`, written `node NAME { … }`, if the model holds
    /// one.
    pub fn find_node(&self, name: &str) -> Option<&NodeDecl> {
        self.nodes().find(|node| node.name() == name)
    }

    /// The declaration of the node called `name`, mutably, if the model holds one.
    ///
    /// This is the way to edit an existing node: its attributes change in place through
    /// [`NodeDecl::set_attribute`], at the position the declaration holds them.
    pub fn node_mut(&mut self, name: &str) -> Option<&mut NodeDecl> {
        self.elements.iter_mut().find_map(|element| match element {
            Element::Node(node) if node.name() == name => Some(node),
            _ => None,
        })
    }

    /// Appends a declaration to the model.
    ///
    /// This always appends, wherever the declaration stands: the grammar of the format accepts a
    /// node declaration, a shorthand, a single expression, the `targets , factors` header and a
    /// comment in any order and any number of times, so no element can break the round trip
    /// (anything this appends, the parser reads back). A network that declares the same node
    /// twice is refused by the *derivation* of the functions
    /// ([`DerivationError::DuplicateNode`](crate::DerivationError::DuplicateNode)), which is the
    /// layer that gives nodes meaning; use [`BndModel::remove_element`] to take a declaration
    /// out again.
    pub fn add_element(&mut self, element: Element) {
        self.elements.push(element);
    }

    /// Removes and returns the declaration at position `index` of [`BndModel::elements`].
    ///
    /// # Errors
    ///
    /// Returns [`crate::ModelError::IndexOutOfRange`] when there is no such declaration.
    pub fn remove_element(&mut self, index: usize) -> Result<Element, crate::ModelError> {
        if index >= self.elements.len() {
            return Err(crate::ModelError::IndexOutOfRange {
                index,
                len: self.elements.len(),
            });
        }
        Ok(self.elements.remove(index))
    }
}

impl Display for BndModel {
    /// Writes the file: every declaration and every comment in file order.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for element in &self.elements {
            write_element(f, element)?;
        }
        Ok(())
    }
}

impl FromStr for BndModel {
    type Err = ParseError;

    /// Reads a `.bnd` file. A `.bnd` parse never succeeds with complaints, so there are no
    /// warnings to drop; see [`BndModel::parse`].
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Ok(Self::parse(s)?.into_value())
    }
}

/// One declaration of a `.bnd` file, or a comment.
///
/// The variants hold the format's own words: a **node** is a variable of the network, its
/// **attributes** are its update function (`logic`), its rates (`rate_up`, `rate_down`) and
/// whatever else the file gives it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Element {
    /// A `node NAME { … }` declaration with its attributes.
    Node(NodeDecl),
    /// A compact declaration `NAME : expr` or `NAME , expr`: a node whose logic is `expr`.
    Shorthand(ShorthandNode),
    /// A `SINGLE_EXPRESSION expr ;` declaration: one expression the file holds on its own. The
    /// reference implementation keeps it as the expression of a single-expression parse; the
    /// model holds it as written.
    SingleExpression(SingleExpression),
    /// The header `targets , factors` of the old `.bnet` shape. The reference grammar recognises
    /// exactly this pair of names and drops it; the model keeps it as its own element, so that
    /// writing the model back gives the file it came from.
    TargetsFactorsHeader,
    /// A comment.
    Comment(Comment),
}

/// A `node NAME { … }` declaration: a node of the network and its attributes, in file order.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct NodeDecl {
    name: String,
    items: Vec<NodeItem>,
}

impl NodeDecl {
    /// A declaration of the node called `name` with no attributes.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            items: Vec::new(),
        }
    }

    /// The name of the node.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The items of the declaration — attributes and comments, in file order.
    pub fn items(&self) -> &[NodeItem] {
        &self.items
    }

    /// The attributes of the node, in file order; the comments of the declaration are not among
    /// them.
    pub fn attributes(&self) -> impl Iterator<Item = &Attribute> {
        self.items.iter().filter_map(|item| match item {
            NodeItem::Attribute(attribute) => Some(attribute),
            _ => None,
        })
    }

    /// The attribute of the node called `name`, the first one when the file names one twice.
    pub fn attribute(&self, name: &str) -> Option<&Attribute> {
        self.attributes().find(|attribute| attribute.name() == name)
    }

    /// Appends an item — an attribute or a comment — to the declaration.
    ///
    /// This appends even when the declaration already holds an attribute of the same name; the
    /// reader of the written file keeps the **first** one, so an edit that must take effect use
    /// [`NodeDecl::set_attribute`] instead.
    pub fn add_item(&mut self, item: NodeItem) {
        self.items.push(item);
    }

    /// Appends an attribute to the declaration.
    ///
    /// This appends even when the declaration already holds an attribute of the same name; the
    /// reader of the written file keeps the **first** one, so an edit that must take effect use
    /// [`NodeDecl::set_attribute`] instead.
    pub fn add_attribute(&mut self, attribute: Attribute) {
        self.items.push(NodeItem::Attribute(attribute));
    }

    /// Sets the attribute called the given name's name: replaces the first attribute of that
    /// name when the declaration holds one, and appends when it holds none.
    ///
    /// This is the way to change an attribute of an existing node (a rate, the `logic`): the
    /// position of the attribute in the declaration stays where the first one with that name
    /// stood, and no duplicate is created.
    pub fn set_attribute(&mut self, attribute: Attribute) {
        match self
            .items
            .iter_mut()
            .find(|item| matches!(item, NodeItem::Attribute(existing) if existing.name() == attribute.name()))
        {
            Some(NodeItem::Attribute(existing)) => *existing = attribute,
            _ => self.items.push(NodeItem::Attribute(attribute)),
        }
    }

    /// Removes and returns the item at position `index` of [`NodeDecl::items`], an attribute or
    /// a comment.
    ///
    /// # Errors
    ///
    /// Returns [`crate::ModelError::IndexOutOfRange`] when there is no such item.
    pub fn remove_item(&mut self, index: usize) -> Result<NodeItem, crate::ModelError> {
        if index >= self.items.len() {
            return Err(crate::ModelError::IndexOutOfRange {
                index,
                len: self.items.len(),
            });
        }
        Ok(self.items.remove(index))
    }
}

/// One item of a `node NAME { … }` declaration: an attribute or a comment.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum NodeItem {
    /// An attribute: a name and the expression or the string it is assigned.
    Attribute(Attribute),
    /// A comment.
    Comment(Comment),
}

/// One attribute of a node: a name and the value the file assigns to it.
///
/// The format gives `logic`, `rate_up` and `rate_down` their meaning, and lets every other name
/// through; the model holds all of them alike.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Attribute {
    name: String,
    value: AttributeValue,
}

impl Attribute {
    /// An attribute called `name` whose value is the expression `value`.
    pub fn expression(name: impl Into<String>, value: Expression) -> Self {
        Self {
            name: name.into(),
            value: AttributeValue::Expression(value),
        }
    }

    /// An attribute called `name` whose value is the string `value`, quotes and escapes removed.
    pub fn text(name: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            value: AttributeValue::Text(value.into()),
        }
    }

    /// The name of the attribute, as the file wrote it.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The value of the attribute.
    pub fn value(&self) -> &AttributeValue {
        &self.value
    }
}

/// The value of an attribute: an expression or a string.
///
/// The strings of the format are the descriptions and the annotations of a node; an expression
/// is the logic, the rates and everything else the file computes.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum AttributeValue {
    /// The value is an expression, as a rate or a logic is.
    Expression(Expression),
    /// The value is a string, as a description is: the text between the quotes, with the escapes
    /// resolved the way the reference lexer resolves them.
    Text(String),
}

impl AttributeValue {
    /// The expression of the value, when it is one.
    pub fn as_expression(&self) -> Option<&Expression> {
        match self {
            AttributeValue::Expression(expression) => Some(expression),
            AttributeValue::Text(_) => None,
        }
    }

    /// The string of the value, when it is one.
    pub fn as_text(&self) -> Option<&str> {
        match self {
            AttributeValue::Text(text) => Some(text),
            AttributeValue::Expression(_) => None,
        }
    }
}

/// The separator of a compact declaration: the `:` of `NAME : expr` or the `,` of `NAME , expr`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ShorthandSeparator {
    /// Written `NAME : expr`.
    Colon,
    /// Written `NAME , expr`.
    Comma,
}

/// The optional semicolon that ends a compact declaration.
///
/// The grammar of the format makes the semicolon optional (`term_opt`); the model keeps which of
/// the two the file wrote, so that writing the model back gives the file it came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Terminator {
    /// The declaration ended with `;`.
    Semicolon,
    /// The declaration ended without one.
    Absent,
}

/// A compact declaration: `NAME : expr` or `NAME , expr`, a node whose logic is `expr`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ShorthandNode {
    name: String,
    logic: Expression,
    separator: ShorthandSeparator,
    terminator: Terminator,
}

impl ShorthandNode {
    /// A compact declaration of the node called `name` whose logic is `logic`, written without
    /// the optional semicolon.
    pub fn new(name: impl Into<String>, logic: Expression, separator: ShorthandSeparator) -> Self {
        Self {
            name: name.into(),
            logic,
            separator,
            terminator: Terminator::Absent,
        }
    }

    /// The name of the node.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The logic of the node: the expression of the declaration.
    pub fn logic(&self) -> &Expression {
        &self.logic
    }

    /// The separator the file wrote between the name and the logic.
    pub fn separator(&self) -> ShorthandSeparator {
        self.separator
    }

    /// Whether the declaration ended with a semicolon.
    pub fn terminator(&self) -> Terminator {
        self.terminator
    }

    /// Sets whether the written declaration ends with a semicolon.
    pub fn with_terminator(mut self, terminator: Terminator) -> Self {
        self.terminator = terminator;
        self
    }
}

/// A `SINGLE_EXPRESSION expr ;` declaration.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SingleExpression {
    expression: Expression,
}

impl SingleExpression {
    /// A single-expression declaration holding `expression`.
    pub fn new(expression: Expression) -> Self {
        Self { expression }
    }

    /// The expression of the declaration.
    pub fn expression(&self) -> &Expression {
        &self.expression
    }
}

/// Writes one element of a `.bnd` file.
fn write_element(f: &mut fmt::Formatter<'_>, element: &Element) -> fmt::Result {
    match element {
        Element::Comment(comment) => write!(f, "{comment}"),
        Element::Node(node) => {
            if node.items.is_empty() {
                writeln!(f, "node {} {{}}", node.name)
            } else {
                writeln!(f, "node {} {{", node.name)?;
                for item in &node.items {
                    match item {
                        NodeItem::Attribute(attribute) => {
                            write!(f, "    {} = ", attribute.name)?;
                            write_attribute_value(f, attribute.value())?;
                            f.write_str(";\n")?;
                        }
                        NodeItem::Comment(comment) => write!(f, "    {comment}")?,
                    }
                }
                writeln!(f, "}}")
            }
        }
        Element::Shorthand(node) => {
            let separator = match node.separator {
                ShorthandSeparator::Colon => ":",
                ShorthandSeparator::Comma => ",",
            };
            let terminator = match node.terminator {
                Terminator::Semicolon => ";",
                Terminator::Absent => "",
            };
            writeln!(
                f,
                "{} {} {}{}",
                node.name,
                separator,
                cached().print_expression(node.logic()),
                terminator
            )
        }
        Element::SingleExpression(single) => {
            writeln!(
                f,
                "SINGLE_EXPRESSION {};",
                cached().print_expression(single.expression())
            )
        }
        Element::TargetsFactorsHeader => f.write_str("targets , factors;\n"),
    }
}

/// Writes the value of an attribute: an expression or a quoted string.
fn write_attribute_value(f: &mut fmt::Formatter<'_>, value: &AttributeValue) -> fmt::Result {
    match value {
        AttributeValue::Expression(expression) => {
            write!(f, "{}", cached().print_expression(expression))
        }
        AttributeValue::Text(text) => write!(f, "\"{}\"", encode_string(text)),
    }
}

/// Encodes a string the way the file writes it: the backslash and the quote escaped, every other
/// character as it is — a line break inside a description stays a line break, as the reference
/// files write them.
fn encode_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            _ => out.push(c),
        }
    }
    out
}

/// Decodes the escapes of a string the way the reference lexer does: `\a`, `\b`, `\f`, `\n`,
/// `\r`, `\t`, `\v`, `\'`, `\"` and `\\` become the character they name, and any other escaped
/// character keeps its backslash.
fn decode_string(inner: &str) -> String {
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('a') => out.push('\u{7}'),
            Some('b') => out.push('\u{8}'),
            Some('f') => out.push('\u{c}'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('v') => out.push('\u{b}'),
            Some('\'') => out.push('\''),
            Some('"') => out.push('"'),
            Some('\\') => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            // A trailing backslash cannot happen: the lexer would have reported the string as
            // unterminated.
            None => out.push('\\'),
        }
    }
    out
}

/// The structural parser of a `.bnd` file: a loop over the tokens that builds the elements.
struct BndParser<'a> {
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

impl<'a> BndParser<'a> {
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

    fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.diagnostics
    }

    /// Parses the whole file.
    fn parse(&mut self) -> Result<Vec<Element>, ParseError> {
        let mut elements: Vec<Element> = Vec::new();
        while self.i < self.toks.len() {
            // Every round of the loop reads at least one token: a handler that fails reports its
            // problem and recovers, and a recovery that stands still is moved forward, so that a
            // broken file terminates with its diagnostics instead of looping.
            let before = self.i;
            let tok = self.toks[self.i];
            match tok.kind {
                TokKind::CommentLine | TokKind::CommentBlock | TokKind::CommentHash => {
                    elements.push(Element::Comment(self.comment_of(tok)));
                    self.i += 1;
                }
                TokKind::NodeKw => {
                    self.i += 1;
                    self.parse_node_declaration(&mut elements);
                    self.flush_pending(&mut elements);
                }
                TokKind::SingleExprKw => {
                    self.i += 1;
                    self.parse_single_expression(&mut elements);
                    self.flush_pending(&mut elements);
                }
                TokKind::Ident => {
                    self.parse_shorthand_or_population(&mut elements);
                    self.flush_pending(&mut elements);
                }
                _ => {
                    self.diagnostics.push(self.error(
                        tok.span(),
                        "unexpected-token",
                        format!(
                            "`{}` cannot start a declaration; a .bnd file holds node \
                             declarations, compact declarations `NAME : expr`, single \
                             expressions and comments",
                            tok.text(self.text)
                        ),
                    ));
                    self.recover_top_level();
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

    /// `node NAME { items }`.
    fn parse_node_declaration(&mut self, elements: &mut Vec<Element>) {
        let Some(name) = self.take_ident() else {
            self.report_expected("the name of the node after `node`");
            self.recover_top_level();
            return;
        };
        self.skip_comments();
        if self
            .toks
            .get(self.i)
            .is_none_or(|tok| tok.kind != TokKind::OpenBrace)
        {
            self.report_expected(&format!("`{{` after the name of the node `{name}`"));
            self.recover_top_level();
            return;
        }
        self.i += 1;
        let mut items: Vec<NodeItem> = Vec::new();
        loop {
            let Some(&tok) = self.toks.get(self.i) else {
                self.diagnostics.push(self.error(
                    Span::new(0, self.text.len()),
                    "unexpected-end-of-input",
                    format!("the node declaration of `{name}` is missing its `}}`"),
                ));
                return;
            };
            match tok.kind {
                TokKind::CommentLine | TokKind::CommentBlock | TokKind::CommentHash => {
                    items.push(NodeItem::Comment(self.comment_of(tok)));
                    self.i += 1;
                }
                TokKind::CloseBrace => {
                    self.i += 1;
                    break;
                }
                TokKind::Ident
                    if self
                        .toks
                        .get(self.i + 1)
                        .is_some_and(|next| next.kind == TokKind::Equal) =>
                {
                    self.parse_attribute(&mut items, &name);
                }
                _ => {
                    self.diagnostics.push(self.error(
                        tok.span(),
                        "unexpected-token",
                        format!(
                            "`{}` cannot stand inside the node declaration of `{name}`; an item \
                             is an attribute `NAME = value;` or a comment",
                            tok.text(self.text)
                        ),
                    ));
                    self.recover_in_block();
                }
            }
        }
        elements.push(Element::Node(NodeDecl { name, items }));
    }

    /// `NAME = value ;`, one attribute of a node.
    fn parse_attribute(&mut self, items: &mut Vec<NodeItem>, node: &str) {
        let name = self.toks[self.i].text(self.text).to_owned();
        self.i += 2; // the name and the `=`
        self.skip_comments();
        let value = match self.toks.get(self.i) {
            Some(tok) if tok.kind == TokKind::Str => {
                let inner = &self.text[tok.start + 1..tok.end.saturating_sub(1)];
                let value = AttributeValue::Text(decode_string(inner));
                self.i += 1;
                value
            }
            Some(_) => {
                let mut parser = ExprParser::new(self.toks, self.input, FileKind::Network);
                match parser.parse(self.i, Stop::Semicolon) {
                    Ok(outcome) => {
                        self.i = outcome.end;
                        self.collect_comments(&parser);
                        match outcome.expression {
                            Some(expression) => AttributeValue::Expression(expression),
                            None => {
                                // The parser returns a tree exactly when it records no problem.
                                self.diagnostics.push(self.error(
                                    Span::new(0, self.text.len()),
                                    "unexpected-end-of-input",
                                    format!(
                                        "the attribute `{name}` of the node `{node}` is missing \
                                         its value"
                                    ),
                                ));
                                return;
                            }
                        }
                    }
                    Err(diagnostics) => {
                        self.collect_comments(&parser);
                        self.diagnostics.extend(diagnostics);
                        return;
                    }
                }
            }
            None => {
                self.diagnostics.push(self.error(
                    Span::new(0, self.text.len()),
                    "unexpected-end-of-input",
                    format!("the attribute `{name}` of the node `{node}` is missing its value"),
                ));
                return;
            }
        };
        self.skip_comments();
        if self
            .toks
            .get(self.i)
            .is_none_or(|tok| tok.kind != TokKind::Semicolon)
        {
            self.report_expected(&format!(
                "`;` after the value of the attribute `{name}` of the node `{node}`"
            ));
            self.recover_in_block();
            return;
        }
        self.i += 1;
        items.push(NodeItem::Attribute(Attribute { name, value }));
    }

    /// `NAME : expr` or `NAME , expr`, and the population declarations `DIVISION { … }` and
    /// `DEATH { … }`.
    fn parse_shorthand_or_population(&mut self, elements: &mut Vec<Element>) {
        let tok = self.toks[self.i];
        let name = tok.text(self.text).to_owned();
        let next = self.toks.get(self.i + 1).map(|tok| tok.kind);
        let lower = name.to_ascii_lowercase();
        if (lower == "division" || lower == "death") && next == Some(TokKind::OpenBrace) {
            self.diagnostics.push(self.error(
                tok.span(),
                "population-model",
                format!(
                    "the declaration `{lower} {{ … }}` is a declaration of a population model: \
                     it gives the division or the death rate of a population of cells; this \
                     format reader reads Boolean models and rejects population models"
                ),
            ));
            self.skip_block();
            return;
        }
        let separator = match next {
            Some(TokKind::Colon) => ShorthandSeparator::Colon,
            Some(TokKind::Comma) => ShorthandSeparator::Comma,
            _ => {
                self.report_expected(&format!("`:` or `,` after the name `{name}`"));
                self.recover_top_level();
                return;
            }
        };
        self.i += 2;
        self.skip_comments();
        let mut parser = ExprParser::new(self.toks, self.input, FileKind::Network);
        let outcome = match parser.parse(self.i, Stop::Shorthand) {
            Ok(outcome) => outcome,
            Err(diagnostics) => {
                self.collect_comments(&parser);
                self.diagnostics.extend(diagnostics);
                self.recover_top_level();
                return;
            }
        };
        self.collect_comments(&parser);
        self.i = outcome.end;
        let Some(logic) = outcome.expression else {
            // The parser returns a tree exactly when it records no problem.
            self.recover_top_level();
            return;
        };
        let terminator = if self
            .toks
            .get(self.i)
            .is_some_and(|tok| tok.kind == TokKind::Semicolon)
        {
            self.i += 1;
            Terminator::Semicolon
        } else {
            Terminator::Absent
        };
        // The `targets , factors` header of the old `.bnet` shape: the reference grammar
        // recognises exactly this pair of names, written as it is. The model keeps it as its own
        // element, so that nothing is lost.
        if separator == ShorthandSeparator::Comma
            && name == "targets"
            && matches!(&logic, Expression::Identifier { name, .. } if name == "factors")
        {
            elements.push(Element::TargetsFactorsHeader);
            return;
        }
        elements.push(Element::Shorthand(ShorthandNode {
            name,
            logic,
            separator,
            terminator,
        }));
    }

    /// `SINGLE_EXPRESSION expr ;`.
    fn parse_single_expression(&mut self, elements: &mut Vec<Element>) {
        self.skip_comments();
        let mut parser = ExprParser::new(self.toks, self.input, FileKind::Network);
        let outcome = match parser.parse(self.i, Stop::Semicolon) {
            Ok(outcome) => outcome,
            Err(diagnostics) => {
                self.collect_comments(&parser);
                self.diagnostics.extend(diagnostics);
                self.recover_top_level();
                return;
            }
        };
        self.collect_comments(&parser);
        self.i = outcome.end;
        let Some(expression) = outcome.expression else {
            self.recover_top_level();
            return;
        };
        if self
            .toks
            .get(self.i)
            .is_none_or(|tok| tok.kind != TokKind::Semicolon)
        {
            self.report_expected("`;` after the expression of a SINGLE_EXPRESSION declaration");
            self.recover_top_level();
            return;
        }
        self.i += 1;
        elements.push(Element::SingleExpression(SingleExpression { expression }));
    }

    /// Keeps the comments an expression skipped: they join the pending comments, after the
    /// declaration they came from.
    fn collect_comments(&mut self, parser: &ExprParser<'_>) {
        for tok in parser.comments() {
            let comment = self.comment_of(*tok);
            self.pending.push(comment);
        }
    }

    /// The comment token as a [`Comment`] of the model: the kind of the token says which syntax
    /// the comment was written with, and its span covers the text only.
    fn comment_of(&self, tok: Tok) -> Comment {
        let kind = match tok.kind {
            TokKind::CommentLine => CommentKind::Line,
            TokKind::CommentBlock => CommentKind::Block,
            _ => CommentKind::Hash,
        };
        Comment::with_span(kind, &self.text[tok.start..tok.end])
    }

    /// Moves the collected comments after the last element written.
    fn flush_pending(&mut self, elements: &mut Vec<Element>) {
        if !self.pending.is_empty() {
            let pending = std::mem::take(&mut self.pending);
            elements.extend(pending.into_iter().map(Element::Comment));
        }
    }

    /// Skips the comment tokens at the current position, collecting them.
    fn skip_comments(&mut self) {
        while self.toks.get(self.i).is_some_and(|tok| {
            matches!(
                tok.kind,
                TokKind::CommentLine | TokKind::CommentBlock | TokKind::CommentHash
            )
        }) {
            let tok = self.toks[self.i];
            self.pending.push(self.comment_of(tok));
            self.i += 1;
        }
    }

    /// Takes the identifier token at the current position, skipping the comments before it.
    fn take_ident(&mut self) -> Option<String> {
        self.skip_comments();
        match self.toks.get(self.i) {
            Some(tok) if tok.kind == TokKind::Ident => {
                let name = tok.text(self.text).to_owned();
                self.i += 1;
                Some(name)
            }
            _ => None,
        }
    }

    /// Reports the token at the current position as not what the grammar expects next, or the end
    /// of the file as such.
    fn report_expected(&mut self, expected: &str) {
        match self.toks.get(self.i) {
            Some(tok) => self.diagnostics.push(self.error(
                tok.span(),
                "unexpected-token",
                format!("expected {expected}, found `{}`", tok.text(self.text)),
            )),
            None => self.diagnostics.push(self.error(
                Span::new(0, self.text.len()),
                "unexpected-end-of-input",
                format!("expected {expected}; the file ends here"),
            )),
        }
    }

    /// Recovers after a problem at the top level: at the next token that can start a
    /// declaration.
    fn recover_top_level(&mut self) {
        while self.i < self.toks.len() {
            match self.toks[self.i].kind {
                TokKind::NodeKw | TokKind::SingleExprKw | TokKind::Ident => return,
                _ => self.i += 1,
            }
        }
    }

    /// Recovers after a problem inside a node declaration: at the next attribute or the `}`.
    fn recover_in_block(&mut self) {
        while self.i < self.toks.len() {
            match self.toks[self.i].kind {
                TokKind::CloseBrace => return,
                TokKind::Ident
                    if self
                        .toks
                        .get(self.i + 1)
                        .is_some_and(|next| next.kind == TokKind::Equal) =>
                {
                    return;
                }
                _ => self.i += 1,
            }
        }
    }

    /// Skips a `{ … }` block, counting the braces.
    fn skip_block(&mut self) {
        let mut depth = 0usize;
        while self.i < self.toks.len() {
            match self.toks[self.i].kind {
                TokKind::OpenBrace => depth += 1,
                TokKind::CloseBrace => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        self.i += 1;
                        return;
                    }
                }
                _ => {}
            }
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
