//! The parser of an expression, a loop over explicit stacks that builds the trees of
//! `biodivine-lib-io-core`.
//!
//! The grammar is the one both files of the format share (see [`crate::dialect`] for the table
//! and the reference grammars it comes from): a conditional, then the binary operators in
//! precedence order, then prefix operators, then calls, names, parameters, aliases and numbers.
//! The conditional `c ? a : b` takes three operands, which the operator table of the shared
//! expression layer cannot describe, so this parser handles it itself and builds the
//! [`Expression::Conditional`] node of the shared tree.
//!
//! The work is a shunting-yard loop: an operand stack, an operator stack and, for the arguments
//! of a call, one argument list per open call. Nothing recurses on the token stream — a chain of
//! a hundred thousand operators and a thousand-deep nesting are ordinary inputs — and the tree
//! prints, compares, clones and drops iteratively as well. The nesting of grouping constructs
//! (parentheses, call argument lists, prefix applications, conditionals) is counted, and beyond
//! the limit of [`crate::dialect::NESTING_LIMIT`] the `nesting-too-deep` diagnostic ends the
//! expression.
//!
//! Two spellings of one operator are one operator, canonicalised to the symbol of the tree:
//! `&&`, `&` and `AND` are `&`; `||`, `|` and `OR` are `|`; `XOR` and `^` are `^`; `NOT` and `!`
//! are `!`. A `.cfg` file accepts the single-character operators only, as its lexer produces
//! them; anything else is the `unexpected-token` diagnostic.

use biodivine_lib_io_core::{Diagnostic, Expression, Severity, Span, TextInput};

use crate::dialect::{FileKind, NESTING_LIMIT, cached, canonical_binary, canonical_prefix};
use crate::lexer::{Tok, TokKind};

/// Where an expression ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stop {
    /// At the `;` that ends the declaration.
    Semicolon,
    /// At the `;` of the declaration, or — when the declaration writes none — at the first token
    /// that starts the next declaration: a name that follows a complete expression.
    Shorthand,
    /// At the `,` that separates the entries of a schedule, or at the `;` that ends the
    /// declaration.
    CommaOrSemicolon,
    /// At the token with this index, which the caller has located (the `)` of a parenthesised
    /// group, say).
    Index(usize),
}

/// The outcome of parsing one expression: the tree when there is one, and the index of the
/// first token after the expression — its terminator, not consumed.
pub(crate) struct ExprOutcome {
    /// The tree, or [`None`] when diagnostics were recorded.
    pub expression: Option<Expression>,
    /// The index of the first token the caller has not consumed.
    pub end: usize,
}

/// One item of the operator stack.
#[derive(Debug, Clone, Copy)]
enum OpItem {
    /// A binary operator, canonicalised.
    Bin(&'static str),
    /// A prefix operator, canonicalised.
    Pre(&'static str),
    /// A `?` whose condition is complete; the middle branch follows.
    Question,
    /// A `:` whose condition and middle branch are complete; the right branch follows.
    Colon,
    /// An open `(`.
    Paren,
    /// An open call argument list; the index locates the base of the arguments on the operand
    /// stack and the name of the function.
    Call {
        /// The index of the function name token.
        name: usize,
        /// The number of operands on the stack when the call opened.
        base: usize,
    },
}

/// Parses the expressions of both files. One value parses one expression; the structural parsers
/// of the crate build one per expression they read.
pub(crate) struct ExprParser<'a> {
    toks: &'a [Tok],
    text: &'a str,
    input: &'a TextInput,
    file: FileKind,
    // The comments the expression skipped, in the order they were read: a comment can stand
    // inside an expression, where the grammar gives it no place of its own; the structural
    // parser keeps them after the declaration they came from.
    comments: Vec<Tok>,
}

impl<'a> ExprParser<'a> {
    /// A parser over the token stream of one file.
    pub(crate) fn new(toks: &'a [Tok], input: &'a TextInput, file: FileKind) -> Self {
        Self {
            toks,
            text: input.text(),
            input,
            file,
            comments: Vec::new(),
        }
    }

    /// The comments the parsed expression skipped, in file order.
    pub(crate) fn comments(&self) -> &[Tok] {
        &self.comments
    }

    /// Parses the expression that starts at `start` and ends per `stop`.
    ///
    /// Returns the outcome when the expression is complete, and every diagnostic it met when it
    /// is not; the diagnostics are never empty.
    pub(crate) fn parse(
        &mut self,
        start: usize,
        stop: Stop,
    ) -> Result<ExprOutcome, Vec<Diagnostic>> {
        self.comments.clear();
        self.parse_inner(start, stop)
    }

    fn parse_inner(&mut self, start: usize, stop: Stop) -> Result<ExprOutcome, Vec<Diagnostic>> {
        let mut operands: Vec<Expression> = Vec::new();
        let mut operators: Vec<OpItem> = Vec::new();
        // One argument list per open call, in the order the calls opened.
        let mut call_args: Vec<Vec<Expression>> = Vec::new();
        let mut depth = 0usize;
        let mut diagnostics: Vec<Diagnostic> = Vec::new();
        // Whether the previous significant token closed an operand: an operand may not follow an
        // operand, and an operator may not follow an operator, without one being missing.
        let mut last_was_operand = false;

        let mut i = start;
        while i < self.toks.len() {
            // The stop conditions that look at the token itself.
            if stopped(&self.toks[i], stop) {
                break;
            }
            let tok = &self.toks[i];
            // In the shorthand mode the next declaration starts here: `node` and
            // `SINGLE_EXPRESSION` begin a declaration just like a name does.
            if stop == Stop::Shorthand
                && matches!(tok.kind, TokKind::NodeKw | TokKind::SingleExprKw)
            {
                break;
            }
            match tok.kind {
                TokKind::CommentLine | TokKind::CommentBlock | TokKind::CommentHash => {
                    self.comments.push(*tok);
                    i += 1;
                    continue;
                }
                TokKind::Population => {
                    diagnostics.push(self.error(
                        tok.span(),
                        "population-model",
                        format!(
                            "the expression holds the population marker `{}`; a population model \
                             describes a population of cells with division and death rates, and \
                             this format reader reads Boolean models only",
                            tok.text(self.text)
                        ),
                    ));
                    return Err(diagnostics);
                }
                TokKind::Str => {
                    diagnostics.push(self.error(
                        tok.span(),
                        "unexpected-token",
                        format!(
                            "the string `{}` is the value of an attribute; an expression holds \
                             names, parameters, aliases, numbers and operators",
                            tok.text(self.text)
                        ),
                    ));
                    return Err(diagnostics);
                }
                TokKind::Ident | TokKind::Var | TokKind::Alias | TokKind::Number => {
                    if last_was_operand {
                        // An operand follows an operand. At the top level of a shorthand
                        // expression this is where the next declaration starts; everywhere else
                        // it is the problem it looks like.
                        if stop == Stop::Shorthand && !has_barrier(&operators) {
                            break;
                        }
                        diagnostics.push(self.error(
                            tok.span(),
                            "unexpected-token",
                            format!(
                                "two expressions in a row without an operator: `{}` follows a \
                                 complete expression",
                                tok.text(self.text)
                            ),
                        ));
                        return Err(diagnostics);
                    }
                    match tok.kind {
                        TokKind::Ident
                            if self
                                .toks
                                .get(i + 1)
                                .is_some_and(|next| next.kind == TokKind::OpenParen) =>
                        {
                            // A call: the name and the `(` together open the argument list.
                            depth += 1;
                            if depth > NESTING_LIMIT {
                                return Err(self.too_deep(tok.span()));
                            }
                            operators.push(OpItem::Call {
                                name: i,
                                base: operands.len(),
                            });
                            call_args.push(Vec::new());
                            last_was_operand = false;
                            i += 2;
                            continue;
                        }
                        _ => {
                            let expression = match tok.kind {
                                TokKind::Ident | TokKind::Var | TokKind::Alias => {
                                    Expression::identifier(tok.text(self.text), tok.span())
                                }
                                _ => Expression::literal(tok.text(self.text), tok.span()),
                            };
                            operands.push(expression);
                            last_was_operand = true;
                            // A prefix operator above the operand applies to it at once: the
                            // prefix operators bind tighter than every binary operator.
                            if !self.apply_prefixes(
                                &mut operands,
                                &mut operators,
                                &mut depth,
                                &mut diagnostics,
                            ) {
                                return Err(diagnostics);
                            }
                        }
                    }
                    i += 1;
                }
                TokKind::Op => {
                    let written = tok.text(self.text);
                    if last_was_operand {
                        // A binary operator (or a prefix operator where none can stand).
                        match canonical_binary(written) {
                            Some(symbol) if self.file.allows(symbol) => {
                                if !self.push_binary(
                                    &mut operands,
                                    &mut operators,
                                    symbol,
                                    &mut diagnostics,
                                ) {
                                    return Err(diagnostics);
                                }
                                last_was_operand = false;
                            }
                            _ => {
                                diagnostics.push(self.error(
                                    tok.span(),
                                    "unexpected-token",
                                    format!(
                                        "`{written}` cannot follow a complete expression; the \
                                         operators are & | ^ == != <= >= < > + - * / and the \
                                         conditional, in a .bnd file, and ^ < > + - * / and the \
                                         conditional, in a .cfg file"
                                    ),
                                ));
                                return Err(diagnostics);
                            }
                        }
                    } else if let Some(symbol) = canonical_prefix(written) {
                        if self.file.allows_prefix(symbol) {
                            depth += 1;
                            if depth > NESTING_LIMIT {
                                return Err(self.too_deep(tok.span()));
                            }
                            operators.push(OpItem::Pre(symbol));
                            last_was_operand = false;
                        } else {
                            diagnostics.push(self.error(
                                tok.span(),
                                "unexpected-token",
                                format!(
                                    "the prefix operator `{written}` is not an operator of a \
                                     .cfg file"
                                ),
                            ));
                            return Err(diagnostics);
                        }
                    } else {
                        // Not a prefix operator: a binary operator at the start of an expression,
                        // or nothing the format has.
                        match canonical_binary(written) {
                            Some(symbol) if self.file.allows(symbol) => {
                                if !self.push_binary(
                                    &mut operands,
                                    &mut operators,
                                    symbol,
                                    &mut diagnostics,
                                ) {
                                    return Err(diagnostics);
                                }
                                last_was_operand = false;
                            }
                            _ => {
                                diagnostics.push(self.error(
                                    tok.span(),
                                    "unexpected-token",
                                    format!(
                                        "`{written}` is not an operator of the format; an \
                                         expression holds names, parameters, aliases, numbers \
                                         and the operators & | ^ == != <= >= < > + - * / (a .bnd \
                                         file) or ^ < > + - * / (a .cfg file), with ! and the \
                                         conditional"
                                    ),
                                ));
                                return Err(diagnostics);
                            }
                        }
                    }
                    i += 1;
                }
                TokKind::Question => {
                    if !last_was_operand {
                        diagnostics.push(self.error(
                            tok.span(),
                            "unexpected-token",
                            "the conditional `?` is missing the condition it tests".into(),
                        ));
                        return Err(diagnostics);
                    }
                    // Everything pending above belongs to the condition, which is now complete.
                    if !self.apply_binaries(&mut operands, &mut operators, &mut diagnostics) {
                        return Err(diagnostics);
                    }
                    depth += 1;
                    if depth > NESTING_LIMIT {
                        return Err(self.too_deep(tok.span()));
                    }
                    operators.push(OpItem::Question);
                    last_was_operand = false;
                    i += 1;
                }
                TokKind::Colon => {
                    // The `:` of the conditional: the middle branch is complete when it stands
                    // here, and the right branch follows.
                    if !self.reduce_to_question(
                        &mut operands,
                        &mut operators,
                        &mut depth,
                        &mut diagnostics,
                        tok,
                    ) {
                        return Err(diagnostics);
                    }
                    operators.push(OpItem::Colon);
                    last_was_operand = false;
                    i += 1;
                }
                TokKind::Comma => {
                    // The argument separator of a call.
                    if !self.flush_argument(
                        &mut operands,
                        &mut operators,
                        &mut call_args,
                        &mut diagnostics,
                        tok,
                    ) {
                        return Err(diagnostics);
                    }
                    last_was_operand = false;
                    i += 1;
                }
                TokKind::OpenParen => {
                    depth += 1;
                    if depth > NESTING_LIMIT {
                        return Err(self.too_deep(tok.span()));
                    }
                    operators.push(OpItem::Paren);
                    last_was_operand = false;
                    i += 1;
                }
                TokKind::CloseParen => {
                    if !self.apply_binaries(&mut operands, &mut operators, &mut diagnostics) {
                        return Err(diagnostics);
                    }
                    let mut closed = false;
                    loop {
                        match operators.last() {
                            Some(OpItem::Colon) => {
                                if !self.combine_conditionals(
                                    &mut operands,
                                    &mut operators,
                                    &mut diagnostics,
                                ) {
                                    return Err(diagnostics);
                                }
                            }
                            Some(OpItem::Call { .. }) => {
                                if !self.close_call(
                                    &mut operands,
                                    &mut operators,
                                    &mut call_args,
                                    &mut depth,
                                    &mut diagnostics,
                                    tok,
                                ) {
                                    return Err(diagnostics);
                                }
                                // The `)` closes this one call; nothing else closes with it.
                                closed = true;
                            }
                            Some(OpItem::Paren) => {
                                operators.pop();
                                depth = depth.saturating_sub(1);
                                closed = true;
                            }
                            Some(OpItem::Question) => {
                                diagnostics.push(
                                    self.error(
                                        tok.span(),
                                        "unexpected-token",
                                        "the conditional is missing its `:`; the `)` ends the \
                                     expression"
                                            .into(),
                                    ),
                                );
                                return Err(diagnostics);
                            }
                            Some(OpItem::Bin(symbol)) | Some(OpItem::Pre(symbol)) => {
                                diagnostics.push(self.error(
                                    tok.span(),
                                    "unexpected-token",
                                    format!("the operator `{symbol}` is missing an operand"),
                                ));
                                return Err(diagnostics);
                            }
                            None => {
                                diagnostics.push(self.error(
                                    tok.span(),
                                    "unexpected-token",
                                    "a `)` without an opening `(` or an open call".into(),
                                ));
                                return Err(diagnostics);
                            }
                        }
                        if closed {
                            break;
                        }
                        if !self.apply_binaries(&mut operands, &mut operators, &mut diagnostics) {
                            return Err(diagnostics);
                        }
                    }
                    last_was_operand = true;
                    if !self.apply_prefixes(
                        &mut operands,
                        &mut operators,
                        &mut depth,
                        &mut diagnostics,
                    ) {
                        return Err(diagnostics);
                    }
                    i += 1;
                }
                // A structural token of the file: it cannot stand inside an expression.
                _ => {
                    diagnostics.push(self.error(
                        tok.span(),
                        "unexpected-token",
                        format!(
                            "`{}` cannot stand inside an expression",
                            tok.text(self.text)
                        ),
                    ));
                    return Err(diagnostics);
                }
            }
        }

        // The end of the expression: everything pending belongs to it.
        if !self.apply_binaries(&mut operands, &mut operators, &mut diagnostics) {
            return Err(diagnostics);
        }
        while let Some(top) = operators.last() {
            match top {
                OpItem::Colon => {
                    if !self.combine_conditionals(&mut operands, &mut operators, &mut diagnostics) {
                        return Err(diagnostics);
                    }
                }
                OpItem::Question => {
                    diagnostics.push(self.error(
                        Span::new(0, self.text.len()),
                        "unexpected-end-of-input",
                        "the conditional is missing its `:` and its two branches; the expression \
                         ends here"
                            .into(),
                    ));
                    return Err(diagnostics);
                }
                OpItem::Paren => {
                    diagnostics.push(self.error(
                        Span::new(0, self.text.len()),
                        "unexpected-end-of-input",
                        "an opening `(` without its closing `)`; the expression ends here".into(),
                    ));
                    return Err(diagnostics);
                }
                OpItem::Call { .. } => {
                    diagnostics.push(self.error(
                        Span::new(0, self.text.len()),
                        "unexpected-end-of-input",
                        "a call without its closing `)`; the expression ends here".into(),
                    ));
                    return Err(diagnostics);
                }
                OpItem::Bin(symbol) | OpItem::Pre(symbol) => {
                    diagnostics.push(self.error(
                        Span::new(0, self.text.len()),
                        "unexpected-end-of-input",
                        format!(
                            "the operator `{symbol}` is missing an operand; the expression \
                                 ends here"
                        ),
                    ));
                    return Err(diagnostics);
                }
            }
        }
        match operands.len() {
            1 => {}
            0 => {
                diagnostics.push(self.error(
                    Span::new(0, self.text.len()),
                    "unexpected-end-of-input",
                    "the expression is empty; it must hold an expression".into(),
                ));
                return Err(diagnostics);
            }
            _ => {
                diagnostics.push(self.error(
                    Span::new(0, self.text.len()),
                    "unexpected-end-of-input",
                    format!(
                        "{} expressions in a row without an operator",
                        operands.len()
                    ),
                ));
                return Err(diagnostics);
            }
        }
        Ok(ExprOutcome {
            expression: operands.pop(),
            end: i,
        })
    }

    /// Applies the prefix operators above the top operand. `depth` gives back one per application.
    fn apply_prefixes(
        &self,
        operands: &mut Vec<Expression>,
        operators: &mut Vec<OpItem>,
        depth: &mut usize,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> bool {
        while let Some(OpItem::Pre(symbol)) = operators.last().copied() {
            operators.pop();
            *depth = depth.saturating_sub(1);
            match operands.pop() {
                Some(operand) => operands.push(Expression::prefix(symbol, operand)),
                None => {
                    diagnostics.push(self.error(
                        Span::new(0, self.text.len()),
                        "unexpected-end-of-input",
                        format!("the prefix operator `{symbol}` is missing its operand"),
                    ));
                    return false;
                }
            }
        }
        true
    }

    /// Applies the binary operators that stack above the next barrier. `false` on a diagnostic.
    fn apply_binaries(
        &self,
        operands: &mut Vec<Expression>,
        operators: &mut Vec<OpItem>,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> bool {
        while let Some(OpItem::Bin(symbol)) = operators.last() {
            let symbol = *symbol;
            operators.pop();
            match (operands.pop(), operands.pop()) {
                (Some(right), Some(left)) => operands.push(Expression::infix(left, symbol, right)),
                _ => {
                    diagnostics.push(self.error(
                        Span::new(0, self.text.len()),
                        "unexpected-end-of-input",
                        format!("the operator `{symbol}` is missing an operand"),
                    ));
                    return false;
                }
            }
        }
        true
    }

    /// Pushes a binary operator, applying the ones above it that bind at least as tightly.
    fn push_binary(
        &self,
        operands: &mut Vec<Expression>,
        operators: &mut Vec<OpItem>,
        symbol: &'static str,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> bool {
        let (precedence, left_associative) =
            precedence_of(symbol).expect("the canonical symbols are the operators of the dialect");
        loop {
            match operators.last() {
                Some(OpItem::Bin(top)) => {
                    let top = *top;
                    let (top_precedence, _) =
                        precedence_of(top).expect("the canonical symbols are operators");
                    let pops = if left_associative {
                        top_precedence >= precedence
                    } else {
                        top_precedence > precedence
                    };
                    if !pops {
                        break;
                    }
                    operators.pop();
                    match (operands.pop(), operands.pop()) {
                        (Some(right), Some(left)) => {
                            operands.push(Expression::infix(left, top, right))
                        }
                        _ => {
                            diagnostics.push(self.error(
                                Span::new(0, self.text.len()),
                                "unexpected-end-of-input",
                                format!("the operator `{top}` is missing an operand"),
                            ));
                            return false;
                        }
                    }
                }
                // A prefix operator above a binary one stands where an operand should be.
                Some(OpItem::Pre(prefix)) => {
                    diagnostics.push(self.error(
                        Span::new(0, self.text.len()),
                        "unexpected-end-of-input",
                        format!("the prefix operator `{prefix}` is missing its operand"),
                    ));
                    operators.pop();
                }
                _ => break,
            }
        }
        operators.push(OpItem::Bin(symbol));
        true
    }

    /// Reduces everything above the `?` of the conditional the `:` closes, and pops that `?`.
    fn reduce_to_question(
        &self,
        operands: &mut Vec<Expression>,
        operators: &mut Vec<OpItem>,
        depth: &mut usize,
        diagnostics: &mut Vec<Diagnostic>,
        colon: &Tok,
    ) -> bool {
        loop {
            if !self.apply_binaries(operands, operators, diagnostics) {
                return false;
            }
            match operators.last() {
                Some(OpItem::Colon) => {
                    if !self.combine_conditionals(operands, operators, diagnostics) {
                        return false;
                    }
                }
                Some(OpItem::Question) => {
                    operators.pop();
                    *depth = depth.saturating_sub(1);
                    return true;
                }
                _ => {
                    diagnostics.push(self.error(
                        colon.span(),
                        "unexpected-token",
                        "a `:` without the `?` of a conditional".into(),
                    ));
                    return false;
                }
            }
        }
    }

    /// Combines the three operands of the conditional whose `:` stands on the operator stack.
    fn combine_conditionals(
        &self,
        operands: &mut Vec<Expression>,
        operators: &mut Vec<OpItem>,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> bool {
        operators.pop();
        match (operands.pop(), operands.pop(), operands.pop()) {
            (Some(on_false), Some(on_true), Some(condition)) => {
                operands.push(Expression::conditional(condition, on_true, on_false))
            }
            _ => {
                diagnostics.push(self.error(
                    Span::new(0, self.text.len()),
                    "unexpected-end-of-input",
                    "the conditional is missing its condition, its two branches or its `:`".into(),
                ));
                return false;
            }
        }
        true
    }

    /// Moves the operand above the open call into its argument list.
    fn flush_argument(
        &self,
        operands: &mut Vec<Expression>,
        operators: &mut Vec<OpItem>,
        call_args: &mut [Vec<Expression>],
        diagnostics: &mut Vec<Diagnostic>,
        comma: &Tok,
    ) -> bool {
        loop {
            if !self.apply_binaries(operands, operators, diagnostics) {
                return false;
            }
            match operators.last() {
                Some(OpItem::Call { .. }) => break,
                Some(OpItem::Colon) => {
                    if !self.combine_conditionals(operands, operators, diagnostics) {
                        return false;
                    }
                }
                Some(OpItem::Question) => {
                    diagnostics.push(self.error(
                        comma.span(),
                        "unexpected-token",
                        "the conditional is missing its `:`; the `,` ends the argument".into(),
                    ));
                    return false;
                }
                _ => {
                    diagnostics.push(self.error(
                        comma.span(),
                        "unexpected-token",
                        "a `,` is valid only between the arguments of a call".into(),
                    ));
                    return false;
                }
            }
        }
        // Everything above the base of the call is the argument that just ended.
        if let Some(OpItem::Call { base, .. }) = operators.last() {
            let argument: Vec<Expression> = operands.drain(*base..).collect();
            if argument.len() != 1 {
                diagnostics.push(self.error(
                    comma.span(),
                    "unexpected-token",
                    format!(
                        "an argument of a call holds {} expressions; it must hold one",
                        argument.len()
                    ),
                ));
                return false;
            }
            call_args
                .last_mut()
                .expect("a Call marker on the operator stack has its argument list")
                .push(argument.into_iter().next().expect("one expression"));
        }
        true
    }

    /// Closes the open call: the last argument, the node, and the prefix operators above it.
    #[allow(clippy::too_many_arguments)]
    fn close_call(
        &self,
        operands: &mut Vec<Expression>,
        operators: &mut Vec<OpItem>,
        call_args: &mut Vec<Vec<Expression>>,
        depth: &mut usize,
        diagnostics: &mut Vec<Diagnostic>,
        close: &Tok,
    ) -> bool {
        if !self.apply_binaries(operands, operators, diagnostics) {
            return false;
        }
        let OpItem::Call { name, base } = *operators.last().expect("checked by the caller") else {
            return true;
        };
        operators.pop();
        *depth = depth.saturating_sub(1);
        let argument: Vec<Expression> = operands.drain(base..).collect();
        if argument.len() != 1 {
            diagnostics.push(self.error(
                close.span(),
                "unexpected-token",
                format!(
                    "an argument of a call holds {} expressions; it must hold one",
                    argument.len()
                ),
            ));
            return false;
        }
        let mut arguments = call_args
            .pop()
            .expect("a Call marker has its argument list");
        arguments.push(argument.into_iter().next().expect("one expression"));
        let name = self.toks[name].text(self.text).to_owned();
        operands.push(Expression::call(name, arguments, close.span()));
        true
    }

    fn error(&self, span: Span, code: &str, message: String) -> Diagnostic {
        Diagnostic::new(
            code,
            Severity::Error,
            span,
            self.input.position(span.start()),
            message,
        )
    }

    fn too_deep(&self, span: Span) -> Vec<Diagnostic> {
        vec![self.error(
            span,
            "nesting-too-deep",
            format!(
                "more than {NESTING_LIMIT} grouping constructs — parentheses, call argument \
                 lists, prefix operators and conditionals — open at the same time in one \
                 expression"
            ),
        )]
    }
}

/// Whether the token `stop` says the expression ends here.
fn stopped(tok: &Tok, stop: Stop) -> bool {
    match stop {
        Stop::Semicolon | Stop::Shorthand => tok.kind == TokKind::Semicolon,
        Stop::CommaOrSemicolon => {
            matches!(tok.kind, TokKind::Semicolon | TokKind::Comma)
        }
        Stop::Index(index) => tok.start >= index,
    }
}

/// Whether a conditional, a parenthesis or a call is open: the expression stands inside a
/// grouping construct, and a new declaration cannot start here.
fn has_barrier(operators: &[OpItem]) -> bool {
    operators.iter().any(|op| {
        matches!(
            op,
            OpItem::Question | OpItem::Colon | OpItem::Paren | OpItem::Call { .. }
        )
    })
}

/// The precedence and the associativity of the canonical operator `symbol`, from the dialect of
/// the format.
fn precedence_of(symbol: &str) -> Option<(u8, bool)> {
    cached().find_operator(symbol).map(|op| {
        (
            op.precedence(),
            op.associativity() == biodivine_lib_io_core::Associativity::Left,
        )
    })
}
