//! The `.aeon` parser: a line-oriented reader on top of the shared expression layer.
//!
//! A `.aeon` file is a sequence of lines; each line is
//!
//! - a comment (`#` followed by text, but not `#!`),
//! - an annotation (`#!` followed by path segments and a value),
//! - an update function (`$target: expression`), or
//! - a regulation (`source -sign target`, where the sign is `>`, `|` or `?` and a trailing `?`
//!   marks the regulation as non-observable),
//!
//! with blank lines ignored. This reader reports every problem with its position, recovers at
//! the next line, and never skips unknown content silently.
//!
//! Beyond the line grammar, the parser checks what the reference implementation of the format
//! checks once the whole file is read: one regulation per ordered pair, one update function per
//! target, and — inside the functions — that a name is either a variable or an uninterpreted
//! function and not both, and that every use of a function name takes the same number of
//! arguments (a bare use counts as zero).

use std::collections::HashSet;

use biodivine_lib_io_core::{
    Diagnostic, Dialect, Expression, ParseError, Parsed, Severity, Span, TextInput,
    parse_expression,
};

use crate::dialect::{aeon_dialect, is_constant_text};
use crate::model::{
    AeonModel, Annotation, Element, ModelError, Regulation, Sign, UpdateFunction, VariableName,
};

/// Characters that may appear in a line but are never part of a name. A failure at one of them
/// is a structural problem of the line; a failure at any other character that is not whitespace
/// means the text tried to be a name but is not one (diagnostic `invalid-name`).
const STRUCTURAL: &[char] = &['-', '>', '|', '?', '(', ')', ',', ':', '$'];

/// Parses a `.aeon` file. See [`AeonModel::parse`].
pub(crate) fn parse(input: &str) -> Result<Parsed<AeonModel>, ParseError> {
    let input = TextInput::new(input);
    let text = input.text();
    let dialect = aeon_dialect();
    let mut state = ParseState::default();

    let mut offset = 0;
    while offset < text.len() {
        let rest = &text[offset..];
        // The line without its line end, and the number of bytes the line consumes. The `\r` of
        // a CRLF line end belongs to the line end, not to the line.
        let (line, consumed) = match rest.find('\n') {
            Some(position) => {
                let raw = &rest[..position];
                (raw.strip_suffix('\r').unwrap_or(raw), position + 1)
            }
            None => (rest, rest.len()),
        };
        let line_start = offset;
        offset += consumed;

        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue; // blank lines carry no information and are not model elements
        }
        if let Some(annotation) = trimmed.strip_prefix("#!") {
            state
                .elements
                .push(Element::Annotation(parse_annotation(annotation)));
            continue;
        }
        if let Some(comment) = trimmed.strip_prefix('#') {
            state.elements.push(Element::Comment(comment.to_owned()));
            continue;
        }
        if trimmed.starts_with('$') {
            parse_function_line(&input, &dialect, line_start, line, &mut state);
            continue;
        }
        parse_regulation_line(&input, line_start, line, &mut state);
    }

    // The consistency checks that need the whole file: the names inside the functions. The
    // variables are the regulation endpoints and the function targets, in file order.
    let mut variables: HashSet<&str> = HashSet::new();
    for element in &state.elements {
        match element {
            Element::Regulation(regulation) => {
                variables.insert(regulation.source().as_str());
                variables.insert(regulation.target().as_str());
            }
            Element::UpdateFunction(function) => {
                variables.insert(function.target().as_str());
            }
            _ => {}
        }
    }
    for (index, base) in &state.pending_functions {
        if let Element::UpdateFunction(function) = &state.elements[*index] {
            check_consistent_names(
                &input,
                function.function(),
                *base,
                &variables,
                &mut state.errors,
            );
        }
    }

    match ParseError::new(state.errors) {
        Some(error) => Err(error),
        None => Ok(Parsed::new(
            AeonModel {
                elements: state.elements,
            },
            state.warnings,
        )),
    }
}

/// Everything the line readers accumulate: the model elements, the diagnostics, and the
/// lookups of the cross-line checks (lookup only — never iterated, so the file order stays).
#[derive(Default)]
struct ParseState {
    elements: Vec<Element>,
    errors: Vec<Diagnostic>,
    warnings: Vec<Diagnostic>,
    regulation_pairs: HashSet<(String, String)>,
    function_targets: HashSet<String>,
    /// The update functions whose name consistency is checked after the whole file is read
    /// (their check needs the variables of every line): (index in `elements`, byte offset of
    /// the expression text within the file).
    pending_functions: Vec<(usize, usize)>,
}

/// Reads one regulation line. The line is not blank and does not start with `#` or `$`.
fn parse_regulation_line(input: &TextInput, line_start: usize, line: &str, state: &mut ParseState) {
    let trimmed = line.trim();
    let indent = line.len() - line.trim_start().len();
    let (source_name, sign, observable, target_name) = match scan_regulation(trimmed) {
        Ok(parts) => parts,
        Err(failure) => {
            push_failure(input, line_start, indent, failure, &mut state.errors);
            return;
        }
    };

    // Defect D12: a constant spelling is never a variable name.
    for (name, offset_in_line) in [
        (&source_name.0, source_name.1),
        (&target_name.0, target_name.1),
    ] {
        if is_constant_text(name) {
            let at = line_start + indent + offset_in_line;
            state.errors.push(Diagnostic::new(
                "constant-name",
                Severity::Error,
                Span::new(at, at + name.len()),
                input.position(at),
                constant_name_message(name),
            ));
            return;
        }
    }

    let source = match VariableName::new(&source_name.0) {
        Ok(name) => name,
        Err(_) => return, // only a constant can fail here, and it was reported above
    };
    let target = match VariableName::new(&target_name.0) {
        Ok(name) => name,
        Err(_) => return,
    };

    if !state
        .regulation_pairs
        .insert((source.to_string(), target.to_string()))
    {
        let at = line_start + indent + source_name.1;
        state.errors.push(Diagnostic::new(
            "duplicate-regulation",
            Severity::Error,
            Span::new(at, at + source_name.0.len()),
            input.position(at),
            format!(
                "`{target}` is already regulated from `{source}`; the format allows one \
                 regulation per ordered pair"
            ),
        ));
        return;
    }

    let regulation = if observable {
        Regulation::new(source, target, sign)
    } else {
        Regulation::unobservable(source, target, sign)
    };
    state.elements.push(Element::Regulation(regulation));
}

/// Reads one update-function line. The line starts with `$` (after trimming).
fn parse_function_line(
    input: &TextInput,
    dialect: &Dialect,
    line_start: usize,
    line: &str,
    state: &mut ParseState,
) {
    let trimmed = line.trim();
    let indent = line.len() - line.trim_start().len();
    let chars: Vec<char> = trimmed.chars().collect();
    let mut pos = 1; // past the `$`
    skip_whitespace(&chars, &mut pos);

    let target_name = scan_name(&chars, &mut pos);
    if target_name.0.is_empty() {
        push_failure(
            input,
            line_start,
            indent,
            empty_name_failure(&chars, pos, "a variable name after `$`", "invalid-function"),
            &mut state.errors,
        );
        return;
    }
    // Defect D12: the target of a function is a variable name.
    if is_constant_text(&target_name.0) {
        let at = line_start + indent + target_name.1;
        state.errors.push(Diagnostic::new(
            "constant-name",
            Severity::Error,
            Span::new(at, at + target_name.0.len()),
            input.position(at),
            constant_name_message(&target_name.0),
        ));
        return;
    }
    skip_whitespace(&chars, &mut pos);
    if pos >= chars.len() || chars[pos] != ':' {
        push_failure(
            input,
            line_start,
            indent,
            colon_failure(&chars, pos),
            &mut state.errors,
        );
        return;
    }
    pos += 1; // the `:`
    skip_whitespace(&chars, &mut pos);
    if pos >= chars.len() {
        let at = line_start + indent + byte_offset(&chars, pos);
        state.errors.push(Diagnostic::new(
            "invalid-function",
            Severity::Error,
            Span::new(at, at),
            input.position(at),
            "expected an update function after `:`; the function is not empty".to_owned(),
        ));
        return;
    }

    // The expression text runs to the end of the line; parse it with the shared expression
    // layer and rebase every diagnostic by the offset of the text within the file.
    let expression_at = line_start + indent + byte_offset(&chars, pos);
    let expression_text: String = chars[pos..].iter().collect();
    let expression = match parse_expression(dialect, &expression_text) {
        Err(error) => {
            for diagnostic in error.diagnostics() {
                push_rebased(input, &mut state.errors, expression_at, diagnostic);
            }
            return;
        }
        Ok(parsed) => {
            for diagnostic in parsed.warnings() {
                push_rebased(input, &mut state.warnings, expression_at, diagnostic);
            }
            parsed.into_value()
        }
    };

    // The target name: `VariableName::new` can only fail on a constant, which was reported.
    let target = match VariableName::new(&target_name.0) {
        Ok(name) => name,
        Err(_) => return,
    };

    // The problems of the names inside the expression that do not need the rest of the model.
    report_expression_names(
        input,
        &expression,
        expression_at,
        &mut state.errors,
        &mut state.warnings,
    );

    if !state.function_targets.insert(target.to_string()) {
        let at = line_start + indent + target_name.1;
        state.errors.push(Diagnostic::new(
            "duplicate-function",
            Severity::Error,
            Span::new(at, at + target_name.0.len()),
            input.position(at),
            format!(
                "`{target}` already has an update function; the format allows one function per \
                 variable"
            ),
        ));
        return;
    }
    state
        .pending_functions
        .push((state.elements.len(), expression_at));
    state
        .elements
        .push(Element::UpdateFunction(UpdateFunction::new(
            target, expression,
        )));
}

/// The message of the `constant-name` diagnostic (defect D12).
fn constant_name_message(name: &str) -> String {
    format!(
        "`{name}` is one of the constants of the format (`true`, `false`, `0`, `1` and the \
         legacy `True`, `False`); inside an update function it is the constant, never a \
         variable, so it cannot name a variable"
    )
}

/// Adds one diagnostic, shifting its span by `base` (the offsets inside an expression text are
/// relative to that text; the file offsets are absolute).
fn push_rebased(
    input: &TextInput,
    diagnostics: &mut Vec<Diagnostic>,
    base: usize,
    diagnostic: &Diagnostic,
) {
    let span = Span::new(
        base + diagnostic.span().start(),
        base + diagnostic.span().end(),
    );
    diagnostics.push(Diagnostic::new(
        diagnostic.code(),
        diagnostic.severity(),
        span,
        input.position(span.start()),
        diagnostic.message(),
    ));
}

/// Reports the problems of the names inside one expression that do not need the rest of the
/// model: the legacy `True`/`False` constants (a warning) and the calls of a constant name (an
/// error). The clash checks that need the whole model run after every line is read.
fn report_expression_names(
    input: &TextInput,
    expression: &Expression,
    base: usize,
    errors: &mut Vec<Diagnostic>,
    warnings: &mut Vec<Diagnostic>,
) {
    let collected = collect_name_uses(expression);
    for (name, span) in collected.constant_calls {
        let at = base + span.start();
        errors.push(Diagnostic::new(
            "constant-name",
            Severity::Error,
            Span::new(at, base + span.end()),
            input.position(at),
            format!(
                "`{name}` is one of the constants of the format and cannot be called as a \
                 function"
            ),
        ));
    }
    for span in collected.legacy_constants {
        let at = base + span.start();
        warnings.push(Diagnostic::new(
            "constant-outside-grammar",
            Severity::Warning,
            Span::new(at, base + span.end()),
            input.position(at),
            "`True` and `False` are outside the documented .aeon grammar (the constants are \
             `true`, `false`, `0` and `1`); they are accepted because older readers accepted \
             them, and written back as they were read",
        ));
    }
}

/// One name use inside an expression: a bare identifier (arity 0) or a call (its number of
/// arguments).
struct NameUse {
    name: String,
    arity: usize,
    span: Span,
    is_call: bool,
}

/// What an iterative walk of one expression found.
struct CollectedUses {
    /// The bare identifiers and the calls, ordered by their position in the expression.
    uses: Vec<NameUse>,
    /// The calls whose name is a constant spelling.
    constant_calls: Vec<(String, Span)>,
    /// The identifiers `True` and `False`.
    legacy_constants: Vec<Span>,
}

/// Walks `expression` with an explicit stack — a chain of operators can be a hundred thousand
/// levels deep and may not use the call stack.
fn collect_name_uses(expression: &Expression) -> CollectedUses {
    let mut uses = Vec::new();
    let mut constant_calls = Vec::new();
    let mut legacy_constants = Vec::new();
    let mut stack: Vec<&Expression> = vec![expression];
    while let Some(current) = stack.pop() {
        match current {
            Expression::Identifier { name, span } => {
                if is_constant_text(name) {
                    if name == "True" || name == "False" {
                        legacy_constants.push(*span);
                    }
                } else {
                    uses.push(NameUse {
                        name: name.clone(),
                        arity: 0,
                        span: *span,
                        is_call: false,
                    });
                }
            }
            Expression::Literal { .. } => {
                // The dialect has no numeric literals; nothing to collect.
            }
            Expression::Call {
                name,
                arguments,
                span,
            } => {
                if is_constant_text(name) {
                    constant_calls.push((name.clone(), *span));
                } else {
                    uses.push(NameUse {
                        name: name.clone(),
                        arity: arguments.len(),
                        span: *span,
                        is_call: true,
                    });
                }
                stack.extend(arguments.iter());
            }
            Expression::Prefix { operand, .. } => stack.push(operand),
            Expression::Infix { left, right, .. } => {
                stack.push(left);
                stack.push(right);
            }
            // The dialect of the format has no conditional, so the parser never builds one;
            // the arm keeps the walk total and collects the names of the branches anyway.
            Expression::Conditional {
                condition,
                on_true,
                on_false,
            } => {
                stack.push(condition);
                stack.push(on_true);
                stack.push(on_false);
            }
        }
    }
    // A deterministic order, independent of the tree's shape.
    uses.sort_by_key(|use_| (use_.span.start(), use_.span.end(), use_.name.clone()));
    CollectedUses {
        uses,
        constant_calls,
        legacy_constants,
    }
}

/// The whole-model clash check for one function: a variable may not be called as a function,
/// and every use of a function name must take the same number of arguments. Spans are relative
/// to the expression text and are rebased by `base`.
fn check_consistent_names(
    input: &TextInput,
    expression: &Expression,
    base: usize,
    variables: &HashSet<&str>,
    errors: &mut Vec<Diagnostic>,
) {
    let collected = collect_name_uses(expression);
    // The arities seen per function name, in order of first appearance; the name is only a
    // clash when two different arities meet.
    let mut arities: Vec<(&str, Vec<usize>, Span)> = Vec::new();
    for use_ in &collected.uses {
        if variables.contains(use_.name.as_str()) {
            if use_.is_call {
                let at = base + use_.span.start();
                errors.push(Diagnostic::new(
                    "variable-function-clash",
                    Severity::Error,
                    Span::new(at, base + use_.span.end()),
                    input.position(at),
                    format!(
                        "`{}` is a variable of the model and is called as a function; a name is \
                         either a variable or an uninterpreted function, never both",
                        use_.name
                    ),
                ));
            }
            continue;
        }
        match arities.iter_mut().find(|(name, ..)| *name == use_.name) {
            Some((_, seen, first)) => {
                if !seen.contains(&use_.arity) {
                    seen.push(use_.arity);
                    if seen.len() == 2 {
                        let at = base + use_.span.start();
                        let other = input.position(base + first.start());
                        errors.push(Diagnostic::new(
                            "inconsistent-function-arity",
                            Severity::Error,
                            Span::new(at, base + use_.span.end()),
                            input.position(at),
                            format!(
                                "the function name `{}` is used with {} argument{} here, but with {} argument{} at line {}, column {}; every use of a function name must take the same number of arguments",
                                use_.name,
                                use_.arity,
                                if use_.arity == 1 { "" } else { "s" },
                                seen[0],
                                if seen[0] == 1 { "" } else { "s" },
                                other.line(),
                                other.column(),
                            ),
                        ));
                    }
                }
            }
            None => arities.push((use_.name.as_str(), vec![use_.arity], use_.span)),
        }
    }
}

/// The same check for the editing API, where there is no position to report.
pub(crate) fn check_function_consistency(
    function: &UpdateFunction,
    variables: &HashSet<&str>,
) -> Result<(), ModelError> {
    let collected = collect_name_uses(function.function());
    if let Some((name, _)) = collected.constant_calls.first() {
        return Err(ModelError::ConstantName { name: name.clone() });
    }
    let mut arities: Vec<(&str, Vec<usize>)> = Vec::new();
    for use_ in &collected.uses {
        if variables.contains(use_.name.as_str()) {
            if use_.is_call {
                return Err(ModelError::VariableFunctionClash {
                    name: use_.name.clone(),
                });
            }
            continue;
        }
        match arities.iter_mut().find(|(name, ..)| *name == use_.name) {
            Some((_, seen)) => {
                if !seen.contains(&use_.arity) {
                    seen.push(use_.arity);
                    if seen.len() > 1 {
                        return Err(ModelError::InconsistentFunctionArity {
                            name: use_.name.clone(),
                            arities: seen.clone(),
                        });
                    }
                }
            }
            None => arities.push((use_.name.as_str(), vec![use_.arity])),
        }
    }
    Ok(())
}

/// One problem of a regulation or function line. `at` and `length` are byte offsets within the
/// trimmed line.
struct LineFailure {
    code: &'static str,
    at: usize,
    length: usize,
    message: String,
}

fn push_failure(
    input: &TextInput,
    line_start: usize,
    indent: usize,
    failure: LineFailure,
    errors: &mut Vec<Diagnostic>,
) {
    let at = line_start + indent + failure.at;
    errors.push(Diagnostic::new(
        failure.code,
        Severity::Error,
        Span::new(at, at + failure.length),
        input.position(at),
        failure.message,
    ));
}

/// A name scanned out of a line: its text and its byte offset within the trimmed line.
struct ScannedName(String, usize);

/// Scans `source -sign[?] target`.
fn scan_regulation(line: &str) -> Result<(ScannedName, Sign, bool, ScannedName), LineFailure> {
    let chars: Vec<char> = line.chars().collect();
    let mut pos = 0;

    let source = scan_name(&chars, &mut pos);
    if source.0.is_empty() {
        return Err(empty_name_failure(
            &chars,
            pos,
            "a variable name before the regulation arrow",
            "invalid-regulation",
        ));
    }
    skip_whitespace(&chars, &mut pos);
    if pos >= chars.len() || chars[pos] != '-' {
        return Err(arrow_failure(&chars, pos));
    }
    pos += 1; // the `-`
    if pos >= chars.len() || Sign::from_symbol(chars[pos]).is_none() {
        return Err(sign_failure(&chars, pos));
    }
    let sign = Sign::from_symbol(chars[pos]).expect("checked above");
    pos += 1;
    let mut observable = true;
    if pos < chars.len() && chars[pos] == '?' {
        observable = false;
        pos += 1;
    }
    skip_whitespace(&chars, &mut pos);
    let target = scan_name(&chars, &mut pos);
    if target.0.is_empty() {
        return Err(empty_name_failure(
            &chars,
            pos,
            "a target variable name after the arrow",
            "invalid-regulation",
        ));
    }
    skip_whitespace(&chars, &mut pos);
    if pos < chars.len() {
        return Err(trailing_failure(&chars, pos));
    }
    Ok((source, sign, observable, target))
}

/// Scans a name, advancing `pos` past it; the result may be empty.
fn scan_name(chars: &[char], pos: &mut usize) -> ScannedName {
    let start = *pos;
    while *pos < chars.len() && is_name_char(chars[*pos]) {
        *pos += 1;
    }
    ScannedName(
        chars[start..*pos].iter().collect(),
        byte_offset(chars, start),
    )
}

fn skip_whitespace(chars: &[char], pos: &mut usize) {
    while *pos < chars.len() && chars[*pos].is_whitespace() {
        *pos += 1;
    }
}

fn is_name_char(c: char) -> bool {
    crate::dialect::name_chars().contains(c)
}

/// The byte offset of character index `count` within `chars`.
fn byte_offset(chars: &[char], count: usize) -> usize {
    chars[..count.min(chars.len())]
        .iter()
        .map(|c| c.len_utf8())
        .sum()
}

/// Whether the character at `pos` (if any) is a text that tried to be a name: not whitespace
/// and not a structural character.
fn is_name_attempt(chars: &[char], pos: usize) -> bool {
    chars
        .get(pos)
        .is_some_and(|c| !c.is_whitespace() && !STRUCTURAL.contains(c))
}

/// The failure for an empty name at `pos`.
fn empty_name_failure(
    chars: &[char],
    pos: usize,
    expected: &str,
    structure_code: &'static str,
) -> LineFailure {
    if is_name_attempt(chars, pos) {
        let c = chars[pos];
        return LineFailure {
            code: "invalid-name",
            at: byte_offset(chars, pos),
            length: c.len_utf8(),
            message: format!(
                "expected {expected}; `{c}` is not part of the .aeon name grammar, which is \
                 letters, digits, `_`, `{{` and `}}`"
            ),
        };
    }
    LineFailure {
        code: structure_code,
        at: byte_offset(chars, pos),
        length: 0,
        message: format!("expected {expected}"),
    }
}

/// The failure for a missing regulation arrow.
fn arrow_failure(chars: &[char], pos: usize) -> LineFailure {
    let missing_arrow = LineFailure {
        code: "invalid-regulation",
        at: byte_offset(chars, pos),
        length: 0,
        message: "expected the regulation arrow `-` after the source name; a regulation is \
                  written `source -sign target` with the sign `>`, `|` or `?`, and a trailing \
                  `?` marks a non-observable regulation"
            .to_owned(),
    };
    match chars.get(pos) {
        // A name character: the arrow is simply missing (or the line is two names); the name
        // itself is fine, so this is a structural problem of the line.
        Some(c) if is_name_char(*c) => missing_arrow,
        // Any other character that is not whitespace and not structural text tried to continue
        // the name but cannot.
        Some(&c) if !c.is_whitespace() && !STRUCTURAL.contains(&c) => LineFailure {
            code: "invalid-name",
            at: byte_offset(chars, pos),
            length: c.len_utf8(),
            message: format!(
                "expected the regulation arrow `-` after the source name; `{c}` is not part of \
                 the .aeon name grammar (letters, digits, `_`, `{{`, `}}`) and cannot continue \
                 the name"
            ),
        },
        _ => missing_arrow,
    }
}

/// The failure for a missing or wrong regulation sign.
fn sign_failure(chars: &[char], pos: usize) -> LineFailure {
    LineFailure {
        code: "invalid-regulation",
        at: byte_offset(chars, pos.min(chars.len().saturating_sub(1))),
        length: chars.get(pos).map_or(0, |c| c.len_utf8()),
        message: format!(
            "expected the sign of the regulation — `>` (positive), `|` (negative) or `?` \
             (unknown) — after the `-`, found {}",
            describe_char(chars.get(pos).copied()),
        ),
    }
}

/// The failure for text after the target name.
fn trailing_failure(chars: &[char], pos: usize) -> LineFailure {
    LineFailure {
        code: "invalid-regulation",
        at: byte_offset(chars, pos),
        length: chars[pos].len_utf8(),
        message: format!(
            "unexpected {} after the target name; a regulation is `source -sign target` and \
             nothing follows the target",
            describe_char(chars.get(pos).copied()),
        ),
    }
}

/// The failure for a missing `:` after the name of an update function.
fn colon_failure(chars: &[char], pos: usize) -> LineFailure {
    let (code, length) = match chars.get(pos) {
        // A name character: the name has ended and the colon is missing — a structural problem
        // of the line, not a name problem.
        Some(c) if is_name_char(*c) => ("invalid-function", 0),
        // Any other character that is not whitespace and not structural text tried to continue
        // the name but cannot.
        Some(&c) if !c.is_whitespace() && !STRUCTURAL.contains(&c) => {
            ("invalid-name", c.len_utf8())
        }
        _ => ("invalid-function", 0),
    };
    let message = if code == "invalid-name" {
        format!(
            "expected `:` after the name of the updated variable, found {}; `{}` is not part of \
             the .aeon name grammar",
            describe_char(chars.get(pos).copied()),
            chars[pos],
        )
    } else {
        format!(
            "expected `:` after the name of the updated variable, found {}; an update function \
             is written `$name: expression`",
            describe_char(chars.get(pos).copied()),
        )
    };
    LineFailure {
        code,
        at: byte_offset(chars, pos),
        length,
        message,
    }
}

/// How a character is called in a message.
fn describe_char(c: Option<char>) -> String {
    match c {
        Some(c) if c.is_whitespace() => "whitespace".to_owned(),
        Some(c) => format!("`{c}`"),
        None => "the end of the line".to_owned(),
    }
}

/// Parses the text of one `#!` annotation line (without the `#!`), following the annotation
/// language of the format: a sequence of path segments, each plain `[A-Za-z0-9_]*` or written
/// between backticks, each followed by `:`, and then the value — the rest of the line, trimmed.
/// A value that reads as an escape sequence (`` #`...`# ``) is unwrapped.
///
/// The parse is total: every text is an annotation, as in the reference implementation. (The
/// reference implementation panics on the two-character escape `#``; this one reads it as the
/// literal value `#``.)
fn parse_annotation(text: &str) -> Annotation {
    let mut rest = text.trim_start();
    let mut path: Vec<String> = Vec::new();
    loop {
        if rest.is_empty() {
            break;
        }
        if let Some((segment, after)) = scan_simple_segment(rest) {
            path.push(segment);
            rest = after.trim_start();
            continue;
        }
        if let Some((segment, after)) = scan_escaped_segment(rest) {
            path.push(segment);
            rest = after.trim_start();
            continue;
        }
        break;
    }
    // Unwrap the value escape `` #`...`# `` — but only when there is room for the whole escape:
    // the reference implementation panics on the bare `#``.
    let value = if rest.len() >= 4 && rest.starts_with("#`") && rest.ends_with("`#") {
        &rest[2..rest.len() - 2]
    } else {
        rest
    };
    // The segments and the value come from one line: no segment can contain a backtick or a
    // line break, and the value cannot contain `\n`. A lone `\r` can survive in the middle of a
    // line; the model keeps what the file says, so it is kept here even though the editing API
    // refuses it (as a comment keeps it).
    Annotation::from_parsed(path, value)
}

/// One plain path segment: `[A-Za-z0-9_]*` followed by `:` (surrounding whitespace allowed).
fn scan_simple_segment(text: &str) -> Option<(String, &str)> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut i = 0;
    skip_annotation_whitespace(&chars, &mut i);
    let mut segment = String::new();
    while i < chars.len() && (chars[i].1.is_ascii_alphanumeric() || chars[i].1 == '_') {
        segment.push(chars[i].1);
        i += 1;
    }
    skip_annotation_whitespace(&chars, &mut i);
    if i < chars.len() && chars[i].1 == ':' {
        Some((segment, rest_after(&chars, i, text)))
    } else {
        None
    }
}

/// One escaped path segment: `` `[^`]*` `` followed by `:` (surrounding whitespace allowed).
fn scan_escaped_segment(text: &str) -> Option<(String, &str)> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut i = 0;
    skip_annotation_whitespace(&chars, &mut i);
    if i >= chars.len() || chars[i].1 != '`' {
        return None;
    }
    i += 1;
    let mut segment = String::new();
    while i < chars.len() && chars[i].1 != '`' {
        segment.push(chars[i].1);
        i += 1;
    }
    if i >= chars.len() || chars[i].1 != '`' {
        return None;
    }
    i += 1;
    skip_annotation_whitespace(&chars, &mut i);
    if i < chars.len() && chars[i].1 == ':' {
        Some((segment, rest_after(&chars, i, text)))
    } else {
        None
    }
}

fn skip_annotation_whitespace(chars: &[(usize, char)], i: &mut usize) {
    while *i < chars.len() && chars[*i].1.is_whitespace() {
        *i += 1;
    }
}

/// The text after the character at `at` (the colon), up to the end.
fn rest_after<'a>(chars: &[(usize, char)], at: usize, text: &'a str) -> &'a str {
    let start = match chars.get(at + 1) {
        Some((offset, _)) => *offset,
        None => text.len(),
    };
    &text[start..]
}
