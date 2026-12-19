//! The `.bnet` parser: a line-oriented reader on top of the shared expression layer.
//!
//! The grammar is the one of the R package BoolNet (`boolnet-loadNetwork.Rd`): a header line
//! `targets, factors` (the documentation also records `targets, functions`, and a probabilistic
//! file may declare a third column `probabilities`), then rule lines
//! `target, function[, probability]` and `#` comment lines. This reader reports every problem
//! with its position, recovers at the next line, and never skips unknown content silently.

use biodivine_lib_io_core::{
    Diagnostic, Expression, ParseError, Parsed, Severity, Span, TextInput, parse_expression,
};

use crate::dialect::dialect;
use crate::model::{BnetModel, Element, Header, Rule, VariableName};

/// Parses a `.bnet` file. See [`BnetModel::parse`].
pub(crate) fn parse(input: &str) -> Result<Parsed<BnetModel>, ParseError> {
    let input = TextInput::new(input);
    let text = input.text();
    let mut errors: Vec<Diagnostic> = Vec::new();
    let mut warnings: Vec<Diagnostic> = Vec::new();
    let mut elements: Vec<Element> = Vec::new();
    let mut header: Option<Header> = None;
    // Set when the header was resolved, or when a header was looked for and failed, so that no
    // later line is ever mistaken for a header: `targets , factors` must be recognized as a
    // header whatever the spacing and the case, and never parsed as a variable regulated by
    // `factors`; a misspelled header must not either.
    let mut header_decided = false;

    let mut offset = 0;
    while offset <= text.len() {
        if offset == text.len() {
            break;
        }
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

        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(comment) = trimmed.strip_prefix('#') {
            elements.push(Element::Comment(comment.to_owned()));
            continue;
        }
        if !header_decided {
            if let Some(parsed_header) = match_header(trimmed) {
                header = Some(parsed_header);
                header_decided = true;
                continue;
            }
            if looks_like_header(trimmed) {
                errors.push(line_diagnostic(
                    &input,
                    "invalid-header",
                    line_start,
                    line,
                    "the first line looks like a header but is not one of the accepted spellings \
                     `targets, factors`, `targets, functions`, or the same with a third column \
                     `probabilities`",
                ));
                header_decided = true;
                continue;
            }
            errors.push(line_diagnostic(
                &input,
                "missing-header",
                line_start,
                line,
                "the file has no `targets, factors` header; the grammar of the format requires \
                 one before the rules",
            ));
            header_decided = true;
            // Fall through: parse this line as a rule, so the rest of the file is still read.
        }
        parse_rule_line(
            &input,
            line_start,
            line,
            &mut elements,
            &mut errors,
            &mut warnings,
        );
    }

    if header.is_none() && errors.is_empty() {
        // An empty input: the header is required by the grammar.
        let at = text.len();
        errors.push(Diagnostic::new(
            "missing-header",
            Severity::Error,
            Span::new(at, at),
            input.position(at),
            "the file is empty; the grammar of the format requires a `targets, factors` header",
        ));
    }

    match ParseError::new(errors) {
        Some(error) => Err(error),
        None => Ok(Parsed::new(
            BnetModel {
                header: header.unwrap_or_default(),
                elements,
            },
            warnings,
        )),
    }
}

/// Reads one non-header, non-comment line as a rule, reporting every problem it finds.
fn parse_rule_line(
    input: &TextInput,
    line_start: usize,
    line: &str,
    elements: &mut Vec<Element>,
    errors: &mut Vec<Diagnostic>,
    warnings: &mut Vec<Diagnostic>,
) {
    // Temporal syntax: recognized and rejected with its own code, before anything else looks at
    // the line, so that `A[-1], B` is a temporal-syntax error and not a token error. Every
    // construct in the line is reported.
    let temporals = find_temporal(line);
    if !temporals.is_empty() {
        for (position, description) in temporals {
            let at = line_start + position;
            errors.push(Diagnostic::new(
                "temporal-syntax",
                Severity::Error,
                Span::new(at, at + 1),
                input.position(at),
                format!(
                    "the {description} is temporal syntax, which the .bnet truth-table format \
                     does not define; expected a target and a Boolean function"
                ),
            ));
        }
        return;
    }

    // `=>` is outside the grammar but was accepted by older readers; accept it with a warning.
    for (position, found) in line.match_indices("=>") {
        let at = line_start + position;
        warnings.push(Diagnostic::new(
            "operator-outside-grammar",
            Severity::Warning,
            Span::new(at, at + found.len()),
            input.position(at),
            "`=>` is not part of the .bnet grammar; it is accepted for compatibility and \
             written back as it was read",
        ));
    }

    let fields = split_fields(line);
    let (target_field, function_field, probability_field) = match fields.len() {
        2 => (fields[0], fields[1], None),
        3 => (fields[0], fields[1], Some(fields[2])),
        1 => {
            errors.push(line_diagnostic(
                input,
                "invalid-rule",
                line_start,
                line,
                "a rule is written `target, function` (and optionally `, probability`); this \
                 line has no `,` separating the target from the function",
            ));
            return;
        }
        _ => {
            errors.push(line_diagnostic(
                input,
                "invalid-rule",
                line_start,
                line,
                "a rule has at most three comma-separated columns: target, function, \
                 probability; this line has more",
            ));
            return;
        }
    };

    let target_text = slice(line, target_field).trim();
    if target_text.is_empty() {
        errors.push(field_diagnostic(
            input,
            "invalid-rule",
            line_start,
            target_field,
            "the target of a rule is empty; expected a variable name before the first `,`",
        ));
        return;
    }

    let function_text = slice(line, function_field);
    let function_trimmed = function_text.trim();
    if function_trimmed.is_empty() {
        errors.push(field_diagnostic(
            input,
            "invalid-rule",
            line_start,
            function_field,
            "the function of a rule is empty; expected a Boolean expression after the first `,`",
        ));
        return;
    }
    // Where the (trimmed) function text starts, so expression spans can be rebased to the file.
    let function_start = line_start
        + function_field.start
        + (function_text.len() - function_text.trim_start().len());

    let probability = match probability_field {
        None => None,
        Some(field) => {
            let raw = slice(line, field);
            let text = raw.trim();
            match text.parse::<f64>() {
                Ok(value) if value.is_finite() && (0.0..=1.0).contains(&value) => Some(text),
                _ => {
                    // Point at the written text, not at the whitespace before it.
                    let text_field = Field {
                        start: field.start + (raw.len() - raw.trim_start().len()),
                        end: field.start + raw.trim_end().len(),
                    };
                    errors.push(field_diagnostic(
                        input,
                        "invalid-probability",
                        line_start,
                        text_field,
                        format!(
                            "the probability `{text}` is not a number in [0, 1]; expected a \
                             floating-point number in the third column"
                        ),
                    ));
                    return;
                }
            }
        }
    };

    let dialect = dialect();
    let function = match parse_expression(&dialect, function_trimmed) {
        Ok(parsed) => parsed.into_value(),
        Err(error) => {
            // The expression parser's spans are relative to the function text; rebase them to
            // the whole file.
            for diagnostic in error.diagnostics() {
                let span = Span::new(
                    function_start + diagnostic.span().start(),
                    function_start + diagnostic.span().end(),
                );
                errors.push(Diagnostic::new(
                    diagnostic.code(),
                    diagnostic.severity(),
                    span,
                    input.position(span.start()),
                    diagnostic.message(),
                ));
            }
            return;
        }
    };

    let mut rule_errors: Vec<Diagnostic> = Vec::new();
    validate_calls_and_constants(&function, function_start, input, &mut rule_errors);
    if !rule_errors.is_empty() {
        errors.extend(rule_errors);
        return;
    }

    elements.push(Element::Rule(Rule::new(
        VariableName::new_unchecked(target_text.to_owned()),
        function,
        probability.map(str::to_owned),
    )));
}

/// Checks the function calls and the numeric literals of a parsed expression:
///
/// - only `all`, `any`, `maj`, `sumgt` and `sumlt` may be called;
/// - `sumgt` and `sumlt` need at least two arguments and an integer threshold last;
/// - the only constants of the format are `0` and `1`.
///
/// The walk is iterative, so a chain of a hundred thousand operators is safe.
fn validate_calls_and_constants(
    expression: &Expression,
    base: usize,
    input: &TextInput,
    errors: &mut Vec<Diagnostic>,
) {
    let mut stack: Vec<&Expression> = vec![expression];
    while let Some(node) = stack.pop() {
        match node {
            Expression::Call {
                name,
                arguments,
                span,
            } => match name.as_str() {
                "all" | "any" | "maj" => {
                    if arguments.is_empty() {
                        errors.push(node_diagnostic(
                            input,
                            "invalid-function",
                            base + span.start(),
                            &format!("the function `{name}` needs at least one argument"),
                        ));
                    }
                    stack.extend(arguments.iter());
                }
                "sumgt" | "sumlt" => {
                    if arguments.len() < 2 {
                        errors.push(node_diagnostic(
                            input,
                            "invalid-function",
                            base + span.start(),
                            &format!(
                                "the function `{name}` needs at least two arguments: the \
                                     conditions and an integer threshold"
                            ),
                        ));
                        stack.extend(arguments.iter());
                    } else {
                        let (threshold, conditions) =
                            arguments.split_last().expect("at least two arguments");
                        if matches!(threshold, Expression::Literal { .. }) {
                            stack.extend(conditions.iter());
                        } else {
                            errors.push(node_diagnostic(
                                input,
                                "invalid-function",
                                base + span.start(),
                                &format!(
                                    "the last argument of `{name}` must be an integer \
                                         threshold"
                                ),
                            ));
                            stack.extend(conditions.iter());
                        }
                    }
                }
                _ => {
                    errors.push(node_diagnostic(
                        input,
                        "invalid-function",
                        base + span.start(),
                        &format!(
                            "the function `{name}` is not part of the .bnet grammar; the \
                                 format knows all, any, maj, sumgt and sumlt"
                        ),
                    ));
                    stack.extend(arguments.iter());
                }
            },
            Expression::Literal { text, span } => {
                if text != "0" && text != "1" {
                    errors.push(node_diagnostic(
                        input,
                        "invalid-constant",
                        base + span.start(),
                        &format!(
                            "the constant `{text}` is not part of the .bnet grammar; the only \
                             constants of the format are 0 and 1"
                        ),
                    ));
                }
            }
            Expression::Prefix { operand, .. } => stack.push(operand),
            Expression::Infix { left, right, .. } => {
                stack.push(left);
                stack.push(right);
            }
            // The parser of the format never builds a conditional, so this walk never meets
            // one; the arm keeps the walk total and visits the branches anyway.
            Expression::Conditional {
                condition,
                on_true,
                on_false,
            } => {
                stack.push(condition);
                stack.push(on_true);
                stack.push(on_false);
            }
            Expression::Identifier { .. } => {}
        }
    }
}

/// A span of one field of a rule line: `[start, end)` byte offsets into the line.
#[derive(Debug, Clone, Copy)]
struct Field {
    start: usize,
    end: usize,
}

/// Splits a rule line on the commas that are not inside parentheses.
///
/// Commas only occur as column separators and inside call argument lists, so tracking the
/// parenthesis depth separates the columns exactly.
fn split_fields(line: &str) -> Vec<Field> {
    let mut fields = Vec::new();
    let mut depth = 0usize;
    let mut start = 0;
    for (position, character) in line.char_indices() {
        match character {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                fields.push(Field {
                    start,
                    end: position,
                });
                start = position + 1;
            }
            _ => {}
        }
    }
    fields.push(Field {
        start,
        end: line.len(),
    });
    fields
}

fn slice(line: &str, field: Field) -> &str {
    line.get(field.start..field.end)
        .expect("field bounds are in the line")
}

/// Recognizes the temporal syntax of the extended format and says what was found.
///
/// Returns the byte position in the line and a description of the construct. The check runs
/// before the line is parsed, so every temporal construct is rejected with the `temporal-syntax`
/// code instead of surfacing as a generic token error.
fn find_temporal(line: &str) -> Vec<(usize, String)> {
    let mut found: Vec<(usize, String)> = Vec::new();
    // Square brackets belong to the temporal specifications and to the temporal iterators
    // (`gene[-1]`, `all[i=1..2](...)`); no other construct of the format uses them.
    for (position, _) in line.match_indices('[') {
        found.push((
            position,
            "square brackets of a temporal specification or iterator".to_owned(),
        ));
    }
    for (position, word) in words(line) {
        let lower = word.to_ascii_lowercase();
        if matches!(lower.as_str(), "timeis" | "timegt" | "timelt") {
            // A temporal operator call, `timeis(3)` and the like.
            let rest = &line[position + word.len()..];
            if rest.trim_start().starts_with('(') {
                found.push((position, format!("the temporal operator `{word}`")));
            }
        }
        if lower == "timestep" {
            found.push((position, "the `timeStep` setting".to_owned()));
        }
    }
    if line.trim().eq_ignore_ascii_case("time") {
        found.push((0, "`time` line".to_owned()));
    }
    found.sort_by_key(|(position, _)| *position);
    found.dedup();
    found
}

/// Yields the identifier-like words of a line with their byte positions, in order.
fn words(line: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut position = 0;
    std::iter::from_fn(move || {
        while position < line.len() {
            let character = line[position..]
                .chars()
                .next()
                .expect("a position below the length is on a character boundary");
            if character.is_ascii_alphabetic() || character == '_' {
                let start = position;
                let mut end = position;
                while end < line.len() {
                    let character = line[end..]
                        .chars()
                        .next()
                        .expect("a position below the length is on a character boundary");
                    if character.is_ascii_alphanumeric() || character == '_' {
                        end += character.len_utf8();
                    } else {
                        break;
                    }
                }
                let word = line.get(start..end)?;
                position = end;
                return Some((start, word));
            }
            position += character.len_utf8();
        }
        None
    })
}

fn line_diagnostic(
    input: &TextInput,
    code: &str,
    line_start: usize,
    line: &str,
    message: impl Into<String>,
) -> Diagnostic {
    let span = Span::new(line_start, line_start + line.len());
    Diagnostic::new(
        code,
        Severity::Error,
        span,
        input.position(span.start()),
        message,
    )
}

fn field_diagnostic(
    input: &TextInput,
    code: &str,
    line_start: usize,
    field: Field,
    message: impl Into<String>,
) -> Diagnostic {
    let span = Span::new(line_start + field.start, line_start + field.end);
    Diagnostic::new(
        code,
        Severity::Error,
        span,
        input.position(span.start()),
        message,
    )
}

fn node_diagnostic(input: &TextInput, code: &str, at: usize, message: &str) -> Diagnostic {
    Diagnostic::new(
        code,
        Severity::Error,
        Span::new(at, at + 1),
        input.position(at),
        message,
    )
}

/// Whether a line starts with the word `targets` (any case) followed by optional whitespace and
/// a comma: a header attempt that did not match an accepted spelling.
fn looks_like_header(line: &str) -> bool {
    line.get(.."targets".len())
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("targets"))
        && line["targets".len()..].trim_start().starts_with(',')
}

/// Matches an accepted header spelling, any case and any spacing around the commas.
///
/// The grammar of the format writes `targets, factors`; its documentation also records
/// `targets, functions`, and a probabilistic file may declare a third column `probabilities`
/// The spelling, the case and the spacing are part of what the file says and are kept.
fn match_header(line: &str) -> Option<Header> {
    let columns: Vec<&str> = line.split(',').map(str::trim).collect();
    if !columns[0].eq_ignore_ascii_case("targets") || columns.len() < 2 {
        return None;
    }
    let functions_word = if columns[1].eq_ignore_ascii_case("factors") {
        false
    } else if columns[1].eq_ignore_ascii_case("functions") {
        true
    } else {
        return None;
    };
    let probabilities_column = match columns.len() {
        2 => false,
        3 if columns[2].eq_ignore_ascii_case("probabilities") => true,
        _ => return None,
    };
    Some(Header {
        functions_word,
        probabilities_column,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_split_on_top_level_commas_only() {
        let fields = split_fields("a, maj(b, c), 0.5");
        assert_eq!(fields.len(), 3);
        assert_eq!(slice("a, maj(b, c), 0.5", fields[0]).trim(), "a");
        assert_eq!(slice("a, maj(b, c), 0.5", fields[1]).trim(), "maj(b, c)");
        assert_eq!(slice("a, maj(b, c), 0.5", fields[2]).trim(), "0.5");
    }

    #[test]
    fn header_spellings() {
        assert!(match_header("targets,factors").is_some());
        assert!(match_header("targets , factors").is_some());
        assert!(match_header("TARGETS , Factors").is_some());
        assert!(match_header("targets, functions").is_some());
        assert!(match_header("Targets , Functions , Probabilities").is_some());
        assert!(match_header("targets, foo").is_none());
        assert!(match_header("target, factors").is_none());
        assert!(match_header("targets").is_none());
        // A non-ASCII line must not panic the prefix check.
        assert!(!looks_like_header("tëargets, factors"));
    }

    #[test]
    fn temporal_constructs_are_found() {
        assert_eq!(find_temporal("A[-1], B").len(), 1);
        assert_eq!(find_temporal("A, timeis(1)").len(), 1);
        assert_eq!(find_temporal("A, all[i=1..2](B, C)").len(), 1);
        assert_eq!(find_temporal("timeStep").len(), 1);
        assert_eq!(find_temporal("timeStep = 1").len(), 1);
        assert_eq!(find_temporal("time").len(), 1);
        assert_eq!(find_temporal("A, timelt(3) & timegt(1)").len(), 2);
        assert!(find_temporal("A, B | !C").is_empty());
        // A gene merely named after a temporal word is fine, as long as it is not called with
        // parentheses.
        assert!(find_temporal("timeis, A").is_empty());
        // `timeStep` is rejected anywhere: a gene of that name would be indistinguishable from
        // the setting.
        assert_eq!(find_temporal("timeStep, A").len(), 1);
    }

    #[test]
    fn words_are_found_with_positions() {
        let found: Vec<_> = words("a & timeis(1), b2_x").collect();
        assert_eq!(found, vec![(0, "a"), (4, "timeis"), (15, "b2_x")],);
    }
}
