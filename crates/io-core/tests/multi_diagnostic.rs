//! Multi-diagnostic reporting (defect D20), the never-empty `ParseError` invariant, and the
//! thread-safety of the public types.

use biodivine_lib_io_core::{Diagnostic, ParseError, Parsed, Position, Severity, Span, TextInput};

/// A toy parser over a made-up line format `name = value`, used to exercise multi-diagnostic
/// recovery: it never stops at the first problem, it reports every malformed line with the
/// span and position of the line, and returns them all together.
fn parse_pairs(text: &str) -> Result<Parsed<Vec<(String, String)>>, ParseError> {
    let input = TextInput::new(text);
    let mut pairs = Vec::new();
    let mut diagnostics = Vec::new();
    let mut offset = 0;
    for line in input.text().split('\n') {
        let trimmed = line.trim_end_matches(['\n', '\r']);
        if !trimmed.is_empty() {
            match trimmed.split_once('=') {
                Some((name, value)) => {
                    if name.trim().is_empty() {
                        let span = Span::new(offset, offset + trimmed.len());
                        diagnostics.push(Diagnostic::new(
                            "empty-name",
                            Severity::Error,
                            span,
                            input.position(span.start()),
                            "expected a name before `=`",
                        ));
                    } else {
                        pairs.push((name.trim().to_owned(), value.trim().to_owned()));
                    }
                }
                None => {
                    let span = Span::new(offset, offset + trimmed.len());
                    diagnostics.push(Diagnostic::new(
                        "missing-equals",
                        Severity::Error,
                        span,
                        input.position(span.start()),
                        "expected `=` between the name and the value",
                    ));
                }
            }
        }
        offset += line.len() + 1;
    }
    match ParseError::new(diagnostics) {
        Some(error) => Err(error),
        None => Ok(Parsed::new(pairs, Vec::new())),
    }
}

/// D20: one input yields several diagnostics; every one of them has a line and a column, and
/// all come back together — not only the first.
#[test]
fn test_d20_one_input_yields_all_diagnostics_with_line_and_column() {
    // Three problems: a line without `=`, a line with an empty name, and a line without `=`
    // after a multi-byte character.
    let text = "ok = 1\nbroken line\n = 2\nβ = 3\nalso broken\n";
    let error = parse_pairs(text).unwrap_err();

    let diagnostics = error.diagnostics();
    assert_eq!(
        diagnostics.len(),
        3,
        "every problem is reported, not just the first"
    );

    let expected = [
        ("missing-equals", 2, 1),
        ("empty-name", 3, 1),
        ("missing-equals", 5, 1),
    ];
    let prepared = TextInput::new(text);
    for (diagnostic, (code, line, column)) in diagnostics.iter().zip(expected) {
        assert_eq!(diagnostic.code(), code);
        assert_eq!(diagnostic.position(), Position::new(line, column));
        // The message says what is wrong and what was expected.
        assert!(
            diagnostic.message().contains("expected"),
            "{}",
            diagnostic.message()
        );
        // The span points at the offending line.
        let span_text = diagnostic.span().text(prepared.text()).unwrap();
        assert!(span_text.contains(if code == "empty-name" { "=" } else { "broken" }));
    }

    // The rendered error shows all three, each on its own line, each with line and column.
    let rendered = error.to_string();
    assert_eq!(rendered.lines().count(), 3);
    assert!(rendered.contains("(line 2, column 1)"));
    assert!(rendered.contains("(line 3, column 1)"));
    assert!(rendered.contains("(line 5, column 1)"));
}

/// A `ParseError` can never be empty: the constructor refuses an empty list, and every other
/// constructor needs at least one diagnostic.
#[test]
fn test_parse_error_is_never_empty() {
    let diagnostic = || {
        Diagnostic::new(
            "some-code",
            Severity::Error,
            Span::new(0, 1),
            Position::new(1, 1),
            "expected something, found nothing",
        )
    };
    assert!(ParseError::new(Vec::new()).is_none());
    assert!(ParseError::single(diagnostic()).diagnostics().len() == 1);
    let error = ParseError::new(vec![diagnostic()]).unwrap();
    assert!(!error.diagnostics().is_empty());
    // `first` exists because the list is never empty.
    assert_eq!(error.first().code(), "some-code");
    // Joining keeps the invariant on both sides.
    let joined = error.joined_with(vec![diagnostic(), diagnostic()]);
    assert_eq!(joined.diagnostics().len(), 3);
}

/// Warnings that do not fail the parse travel in `Parsed`, separately from `ParseError`.
#[test]
fn test_parsed_carries_warnings_of_a_successful_parse() {
    let warning = Diagnostic::new(
        "unknown-option",
        Severity::Warning,
        Span::new(0, 3),
        Position::new(1, 1),
        "the option is not known and was ignored",
    );
    let parsed = Parsed::new(7_u32, vec![warning]);
    assert_eq!(*parsed.value(), 7);
    assert_eq!(parsed.into_value(), 7);
    let parsed = Parsed::new(7_u32, Vec::new());
    assert!(parsed.warnings().is_empty());
}

/// The public types cross thread boundaries and live for `'static`.
#[test]
fn test_public_types_are_send_sync_static() {
    fn assert_send_sync_static<T: Send + Sync + 'static>() {}
    assert_send_sync_static::<Diagnostic>();
    assert_send_sync_static::<Severity>();
    assert_send_sync_static::<Position>();
    assert_send_sync_static::<Span>();
    assert_send_sync_static::<ParseError>();
    assert_send_sync_static::<Parsed<String>>();
    assert_send_sync_static::<TextInput>();

    // `ParseError` is usable as a boxed standard error across threads.
    let error: Box<dyn std::error::Error + Send + Sync> =
        Box::new(ParseError::single(Diagnostic::new(
            "a-code",
            Severity::Error,
            Span::new(0, 0),
            Position::new(1, 1),
            "expected more",
        )));
    let handle = std::thread::spawn(move || error.to_string());
    assert!(handle.join().unwrap().contains("a-code"));
}
