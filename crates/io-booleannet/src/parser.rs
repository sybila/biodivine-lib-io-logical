//! The parser: a line-oriented reader of BooleanNet files on top of the hand-written lexer.
//!
//! A BooleanNet file holds statements, one per line (the reference implementation tokenizes and
//! executes one line at a time):
//!
//! ```text
//! Statement  = [Rank] Update | Initial | Comment;
//! Rank       = Integer ":";               (* a label such as `5:`; it orders the updates *)
//! Update     = Name "*" "=" Expression;   (* `x* = f` updates `x` to the value of `f` *)
//! Initial    = Name { "=" Name } "=" ("True" | "False" | "Random");
//! Comment    = "#" rest-of-line;
//! Expression = Name | "True" | "False" | "Random"
//!            | "not" Expression
//!            | "(" Expression ")"
//!            | Expression "and" Expression
//!            | Expression "or" Expression;
//! ```
//!
//! with `and` binding tighter than `or`, and `not` tighter than both — the precedence table of
//! the reference grammar (`ruleparser.py`: `OR` loosest, then `AND`, then `NOT`).
//!
//! Every problem is reported with its position, and parsing recovers at the next line after a
//! bad one, so one file yields all of its diagnostics together. Unknown content is never
//! skipped silently: a line that is not a statement is an error
//! (`invalid-statement`), and so is a statement the format does not define.
//!
//! # The expression parser
//!
//! The shared expression parser of `biodivine-lib-io-core` tokenizes an operator symbol
//! greedily, before identifiers, which would split the name `andy` into `and` and `y`; the
//! reference lexer of this format does the opposite — it scans a maximal identifier and only
//! then recognises the reserved words. This crate therefore lexes and parses expressions itself
//! (an iterative shunting-yard loop, so that no input can overflow the stack), and builds the
//! expression trees of `biodivine-lib-io-core`, which print and compare iteratively as well.

use biodivine_lib_io_core::{
    Diagnostic, Expression, ParseError, Parsed, Severity, Span, TextInput,
};

use crate::lexer::{self, Kind, Tok};
use crate::model::{BooleannetModel, Element, InitialValue, Rule, VariableName};

/// How deep an expression may nest (grouping parentheses and applications of `not`).
///
/// The limit is far above the default of the shared expression layer, as in the `.bnet` reader:
/// expressions may come from source formats whose binary operators are right-associative, and a
/// right-deep chain prints with one parenthesis per term, so real models can nest deeply even
/// though their files look flat. The parser is an iterative loop, and the expression trees,
/// their printing, comparison and drop are iterative too, so even the deepest expression costs
/// memory proportional to the file and never the stack. Inputs deeper than the limit still
/// receive the `nesting-too-deep` diagnostic.
pub(crate) const NESTING_LIMIT: usize = 1_000_000;

/// Parses a BooleanNet file. See [`BooleannetModel::parse`].
pub(crate) fn parse(input: &str) -> Result<Parsed<BooleannetModel>, ParseError> {
    let input = TextInput::new(input);
    let text = input.text();
    let mut errors: Vec<Diagnostic> = Vec::new();
    let mut warnings: Vec<Diagnostic> = Vec::new();
    let mut elements: Vec<Element> = Vec::new();

    let mut offset = 0;
    while offset < text.len() {
        let rest = &text[offset..];
        // The line without its line end, and the number of bytes the line consumes. The `\r` of
        // a CRLF line end belongs to the line end, not to the line, so spans never cover it.
        let (line, consumed) = match rest.find('\n') {
            Some(position) => {
                let raw = &rest[..position];
                (raw.strip_suffix('\r').unwrap_or(raw), position + 1)
            }
            None => (rest, rest.len()),
        };
        let line_start = offset;
        offset += consumed;

        // The reference reader strips every line and skips the empty ones (`util.split`).
        let lead = line.len() - line.trim_start().len();
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let stmt_offset = line_start + lead;
        let stmt = &text[stmt_offset..stmt_offset + trimmed.len()];
        let stmt_end = stmt_offset + stmt.len();

        // A comment line; the reference reader drops it, this format keeps it in the model.
        if let Some(comment) = stmt.strip_prefix('#') {
            elements.push(Element::Comment(comment.to_owned()));
            continue;
        }

        let lexed = lexer::lex_line(&input, stmt_offset, stmt);
        errors.extend(lexed.errors);
        if let Some(comment) = lexed.comment {
            elements.push(Element::Comment(comment));
        }
        if lexed.tokens.is_empty() {
            continue;
        }
        parse_statement(
            &input,
            text,
            stmt_end,
            lexed.tokens,
            &mut elements,
            &mut errors,
            &mut warnings,
        );
    }

    match ParseError::new(errors) {
        Some(error) => Err(error),
        None => Ok(Parsed::new(BooleannetModel { elements }, warnings)),
    }
}

/// Reads one statement line and appends what it holds to `elements`.
fn parse_statement(
    input: &TextInput,
    text: &str,
    stmt_end: usize,
    tokens: Vec<Tok>,
    elements: &mut Vec<Element>,
    errors: &mut Vec<Diagnostic>,
    warnings: &mut Vec<Diagnostic>,
) {
    let mut index = 0;
    let mut rank: Option<u64> = None;
    if tokens[0].kind == Kind::Label {
        let label = text_of(text, tokens[0]);
        let digits = label.strip_suffix(':').unwrap_or(label);
        match digits.parse::<u64>() {
            Ok(value) => rank = Some(value),
            Err(_) => {
                errors.push(error(
                    input,
                    token_span(tokens[0]),
                    "invalid-label",
                    format!(
                        "the rank label `{digits}` is too large to be a rank; expected a number \
                         that fits in a 64-bit integer"
                    ),
                ));
                return;
            }
        }
        index = 1;
    }
    let rest = &tokens[index..];

    if rest.is_empty() {
        errors.push(error(
            input,
            token_span(tokens[0]),
            "invalid-statement",
            "a rank label must be followed by an update rule `name* = function`",
        ));
        return;
    }

    match rest[0].kind {
        Kind::Identifier => {}
        Kind::State => {
            errors.push(error(
                input,
                token_span(rest[0]),
                "invalid-statement",
                format!(
                    "`{}` is a reserved word of the format and cannot be a name; expected a \
                     variable name",
                    text_of(text, rest[0])
                ),
            ));
            return;
        }
        _ => {
            errors.push(error(
                input,
                token_span(rest[0]),
                "invalid-statement",
                format!(
                    "this line is not a statement of the format: expected a variable name, \
                     found `{}`",
                    text_of(text, rest[0])
                ),
            ));
            return;
        }
    }

    if rest.len() == 1 {
        let name = text_of(text, rest[0]);
        errors.push(error(
            input,
            token_span(rest[0]),
            "invalid-statement",
            format!(
                "a line with only the name `{name}` is not a statement; expected an update rule \
                 `{name}* = function` or an initial value `{name} = True`"
            ),
        ));
        return;
    }

    let target = VariableName::new_unchecked(text_of(text, rest[0]).to_owned());

    match rest[1].kind {
        Kind::Assign => {
            if rest.len() < 3 || rest[2].kind != Kind::Equal {
                let found = if rest.len() >= 3 {
                    format!("found `{}`", text_of(text, rest[2]))
                } else {
                    "found the end of the line".to_owned()
                };
                errors.push(error(
                    input,
                    token_span(rest[1]),
                    "invalid-statement",
                    format!(
                        "expected `=` after the update marker `*`, {found}; an update rule is \
                         written `name* = function`"
                    ),
                ));
                return;
            }
            if let Some(function) =
                parse_expression(input, text, stmt_end, &rest[3..], errors, warnings)
            {
                elements.push(Element::Rule(Rule::new(target, rank, function)));
            }
        }
        Kind::Equal => {
            if rank.is_some() {
                errors.push(error(
                    input,
                    token_span(tokens[index]),
                    "invalid-statement",
                    "a rank label orders update rules only; an initial-value statement has no \
                     rank",
                ));
                return;
            }
            parse_initial(input, text, rest, target, elements, errors);
        }
        _ => {
            errors.push(error(
                input,
                token_span(rest[1]),
                "invalid-statement",
                format!(
                    "expected the update marker `*` or the initial-value `=`, found `{}`; an \
                     update rule is written `name* = function`",
                    text_of(text, rest[1])
                ),
            ));
        }
    }
}

/// Reads an initial-value statement: a name, then any number of `= name` pairs, and finally one
/// of the literals `True`, `False` and `Random`.
fn parse_initial(
    input: &TextInput,
    text: &str,
    rest: &[Tok],
    first: VariableName,
    elements: &mut Vec<Element>,
    errors: &mut Vec<Diagnostic>,
) {
    let mut targets = vec![first];
    let mut k = 2;
    while k + 1 < rest.len() && rest[k].kind == Kind::Identifier && rest[k + 1].kind == Kind::Equal
    {
        targets.push(VariableName::new_unchecked(
            text_of(text, rest[k]).to_owned(),
        ));
        k += 2;
    }
    if k < rest.len()
        && rest[k].kind == Kind::State
        && let Some(value) = InitialValue::from_name(text_of(text, rest[k]))
    {
        elements.push(Element::Initial { targets, value });
        return;
    }
    let (span, found) = if k < rest.len() {
        (
            token_span(rest[k]),
            format!("found `{}`", text_of(text, rest[k])),
        )
    } else {
        (
            Span::new(text.len(), text.len()),
            "found the end of the line".to_owned(),
        )
    };
    errors.push(error(
        input,
        span,
        "invalid-initial-value",
        format!(
            "an initial value must be `True`, `False` or `Random`, {found}; an initial-value \
             statement is written `name = True`, or chains several names into one value as \
             `a = b = True`"
        ),
    ));
}

/// One entry of the operator stack of the expression parser.
#[derive(Debug, Clone, Copy)]
enum Op {
    Or,
    And,
    Not,
    LeftParenthesis,
}

impl Op {
    /// The precedence of the operator; `None` for the marker of a parenthesis.
    fn precedence(&self) -> Option<u8> {
        match self {
            Op::Or => Some(1),
            Op::And => Some(2),
            Op::Not => Some(3),
            Op::LeftParenthesis => None,
        }
    }

    /// Whether the operator combines two operands (as opposed to one, or opening a group).
    fn is_binary(&self) -> bool {
        matches!(self, Op::Or | Op::And)
    }
}

/// Parses the tokens of one update function.
///
/// Returns the expression, or `None` after pushing an error onto `errors`. `not` binds
/// tightest, then `and`, then `or`; `and` and `or` are left-associative.
fn parse_expression(
    input: &TextInput,
    text: &str,
    stmt_end: usize,
    tokens: &[Tok],
    errors: &mut Vec<Diagnostic>,
    warnings: &mut Vec<Diagnostic>,
) -> Option<Expression> {
    if tokens.is_empty() {
        errors.push(error(
            input,
            Span::new(stmt_end, stmt_end),
            "unexpected-end-of-input",
            "the update function is empty; expected a Boolean expression",
        ));
        return None;
    }

    // A first pass checks that operands and operators alternate the way the grammar allows, so
    // that the shunting-yard loop below never meets two expressions in a row and can report a
    // missing operand at the operator that lacks it.
    let mut expect_operand = true;
    for &tok in tokens {
        match tok.kind {
            Kind::Identifier | Kind::State | Kind::Number => {
                if !expect_operand {
                    errors.push(error(
                        input,
                        token_span(tok),
                        "unexpected-token",
                        format!(
                            "expected the end of the update function, found `{}`; two \
                             expressions in a row are not a statement",
                            text_of(text, tok)
                        ),
                    ));
                    return None;
                }
                expect_operand = false;
            }
            // `not` and `(` begin an expression, so one is still expected after them.
            Kind::Not | Kind::LeftParenthesis => {
                if !expect_operand {
                    errors.push(error(
                        input,
                        token_span(tok),
                        "unexpected-token",
                        format!(
                            "expected the end of the update function, found `{}`",
                            text_of(text, tok)
                        ),
                    ));
                    return None;
                }
            }
            Kind::And | Kind::Or => {
                if expect_operand {
                    errors.push(error(
                        input,
                        token_span(tok),
                        "unexpected-token",
                        format!(
                            "expected a Boolean expression before `{}`",
                            text_of(text, tok)
                        ),
                    ));
                    return None;
                }
                expect_operand = true;
            }
            Kind::RightParenthesis => {
                if expect_operand {
                    errors.push(error(
                        input,
                        token_span(tok),
                        "unexpected-token",
                        "expected a Boolean expression before `)`".to_owned(),
                    ));
                    return None;
                }
            }
            Kind::Comma => {
                errors.push(error(
                    input,
                    token_span(tok),
                    "plde-triplet",
                    "found `,` in an expression; a parenthesised list of three numbers is the \
                     simulation triplet `(concentration, decay, threshold)` of the PLDE mode, \
                     which this crate does not support; expected a Boolean expression"
                        .to_owned(),
                ));
                return None;
            }
            Kind::Assign | Kind::Equal | Kind::Label => {
                errors.push(error(
                    input,
                    token_span(tok),
                    "unexpected-token",
                    format!(
                        "found `{}` inside an update function; expected a Boolean expression",
                        text_of(text, tok)
                    ),
                ));
                return None;
            }
        }
    }
    if expect_operand {
        errors.push(error(
            input,
            Span::new(stmt_end, stmt_end),
            "unexpected-end-of-input",
            "the update function ends before an expression does; expected a name, `True`, \
             `False`, `Random`, `not`, or a parenthesised expression",
        ));
        return None;
    }

    // The shunting-yard loop: operands go on one stack, operators on another; an operator is
    // applied when an operator of lower (or, for the left-associative `and` and `or`, equal)
    // precedence arrives, and at the end of the tokens.
    let mut operands: Vec<Expression> = Vec::new();
    let mut ops: Vec<(Op, Tok)> = Vec::new();
    let mut depth = 0usize;

    for &tok in tokens {
        match tok.kind {
            Kind::Identifier | Kind::State => {
                operands.push(Expression::identifier(
                    text_of(text, tok),
                    Span::new(tok.start, tok.end),
                ));
            }
            Kind::Number => {
                // A bare number is outside the grammar of the format (the reference grammar has
                // numbers only inside the PLDE triplet, which this crate refuses); it is
                // accepted with a warning, as the older readers accepted it.
                warnings.push(Diagnostic::new(
                    "number-outside-grammar",
                    Severity::Warning,
                    Span::new(tok.start, tok.end),
                    input.position(tok.start),
                    format!(
                        "the number `{}` is outside the grammar of the format, which defines \
                         numbers only inside the simulation triplet `(c, d, t)`; it is kept as \
                         a constant",
                        text_of(text, tok)
                    ),
                ));
                operands.push(Expression::literal(
                    text_of(text, tok),
                    Span::new(tok.start, tok.end),
                ));
            }
            Kind::Not => {
                depth += 1;
                if depth > NESTING_LIMIT {
                    errors.push(error(
                        input,
                        token_span(tok),
                        "nesting-too-deep",
                        format!(
                            "the expression nests deeper than {NESTING_LIMIT} applications of \
                             `not` and parentheses"
                        ),
                    ));
                    return None;
                }
                ops.push((Op::Not, tok));
            }
            Kind::And | Kind::Or => {
                let op = if matches!(tok.kind, Kind::And) {
                    Op::And
                } else {
                    Op::Or
                };
                let precedence = op.precedence().expect("`and` and `or` have a precedence");
                // `and` and `or` are left-associative: an operator of equal or higher precedence
                // applies first. `not` (precedence 3) applies before a looser binary operator.
                while let Some(&(top, _)) = ops.last()
                    && let Some(top_precedence) = top.precedence()
                    && (top_precedence > precedence
                        || (top_precedence == precedence && top.is_binary()))
                {
                    ops.pop();
                    if !apply(top, tok, &mut operands, errors, input) {
                        return None;
                    }
                }
                ops.push((op, tok));
            }
            Kind::LeftParenthesis => {
                depth += 1;
                if depth > NESTING_LIMIT {
                    errors.push(error(
                        input,
                        token_span(tok),
                        "nesting-too-deep",
                        format!(
                            "the expression nests deeper than {NESTING_LIMIT} applications of \
                             `not` and parentheses"
                        ),
                    ));
                    return None;
                }
                ops.push((Op::LeftParenthesis, tok));
            }
            Kind::RightParenthesis => {
                let mut closed = false;
                while let Some(&(top, _)) = ops.last() {
                    if matches!(top, Op::LeftParenthesis) {
                        ops.pop();
                        depth -= 1;
                        closed = true;
                        break;
                    }
                    ops.pop();
                    if !apply(top, tok, &mut operands, errors, input) {
                        return None;
                    }
                }
                if !closed {
                    errors.push(error(
                        input,
                        token_span(tok),
                        "expected-closing-parenthesis",
                        "found `)` without an opening `(`".to_owned(),
                    ));
                    return None;
                }
                // The prefix operators above the closed parenthesis apply to its expression.
                while let Some(&(Op::Not, _)) = ops.last() {
                    ops.pop();
                    if !apply(Op::Not, tok, &mut operands, errors, input) {
                        return None;
                    }
                }
            }
            Kind::Comma | Kind::Assign | Kind::Equal | Kind::Label => {
                unreachable!("the first pass rejected these tokens")
            }
        }
    }

    while let Some((op, _)) = ops.pop() {
        if matches!(op, Op::LeftParenthesis) {
            let open = tokens
                .iter()
                .find(|t| matches!(t.kind, Kind::LeftParenthesis))
                .copied();
            errors.push(error(
                input,
                open.map_or(Span::new(stmt_end, stmt_end), token_span),
                "expected-closing-parenthesis",
                "an opening `(` has no closing `)` at the end of the line".to_owned(),
            ));
            return None;
        }
        if !apply(op, tokens[tokens.len() - 1], &mut operands, errors, input) {
            return None;
        }
    }

    match operands.len() {
        1 => operands.pop(),
        // The first pass guarantees exactly one operand remains; the guards of `apply` cover
        // the malformed token sequences it lets through (`)` without `(`).
        _ => {
            errors.push(error(
                input,
                Span::new(stmt_end, stmt_end),
                "unexpected-end-of-input",
                "the update function is not a single expression".to_owned(),
            ));
            None
        }
    }
}

/// Pops the operands of one operator and pushes the result; `false` after an error.
fn apply(
    op: Op,
    at: Tok,
    operands: &mut Vec<Expression>,
    errors: &mut Vec<Diagnostic>,
    input: &TextInput,
) -> bool {
    match op {
        Op::Not => match operands.pop() {
            Some(operand) => {
                operands.push(Expression::prefix("not", operand));
                true
            }
            None => {
                errors.push(error(
                    input,
                    token_span(at),
                    "unexpected-end-of-input",
                    "`not` has no expression to apply to".to_owned(),
                ));
                false
            }
        },
        binary => {
            let symbol = if matches!(binary, Op::And) {
                "and"
            } else {
                "or"
            };
            let Some(right) = operands.pop() else {
                errors.push(error(
                    input,
                    token_span(at),
                    "unexpected-end-of-input",
                    format!("`{symbol}` has no right operand; expected a Boolean expression"),
                ));
                return false;
            };
            let Some(left) = operands.pop() else {
                errors.push(error(
                    input,
                    token_span(at),
                    "unexpected-end-of-input",
                    format!("`{symbol}` has no left operand; expected a Boolean expression"),
                ));
                return false;
            };
            operands.push(Expression::infix(left, symbol, right));
            true
        }
    }
}

fn text_of(text: &str, tok: Tok) -> &str {
    &text[tok.start..tok.end]
}

fn token_span(tok: Tok) -> Span {
    Span::new(tok.start, tok.end)
}

fn error(input: &TextInput, span: Span, code: &str, message: impl Into<String>) -> Diagnostic {
    Diagnostic::new(
        code,
        Severity::Error,
        span,
        input.position(span.start()),
        message,
    )
}
