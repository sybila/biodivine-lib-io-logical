//! The diagnostics cross the boundary exactly as the Rust side reports them: the exception
//! carries every diagnostic, each with its `code`, `message`, `line` and `column`.

mod common;

use pyo3::prelude::*;

/// Runs one Python test against the registered module.
fn check(py: Python<'_>, code: &str) {
    let io = common::io_module(py);
    let globals = pyo3::types::PyDict::new(py);
    globals.set_item("io", &io).unwrap();
    py.run(
        &std::ffi::CString::new(code).expect("the test code holds no NUL"),
        Some(&globals),
        None,
    )
    .expect("the Python check runs");
}

/// A parse failure raises `ParseError` whose `diagnostics` carry code, message, line and column.
#[test]
fn parse_errors_carry_code_message_line_and_column() {
    Python::attach(|py| {
        check(
            py,
            r#"
try:
    io.AeonModel.parse("a -> b\nx = 1 +\n")
except io.ParseError as error:
    assert str(error), "the exception has a message"
    diagnostics = error.diagnostics
else:
    raise AssertionError("the broken input parsed")

assert diagnostics, "the exception carries the diagnostics"
for diagnostic in diagnostics:
    assert diagnostic.code, "every diagnostic has a code"
    assert diagnostic.message, "every diagnostic has a message"
    assert diagnostic.severity in (io.Severity.Error, io.Severity.Warning)
    assert isinstance(diagnostic.line, int) and diagnostic.line >= 1
    assert isinstance(diagnostic.column, int) and diagnostic.column >= 1

# The problem is on the second line: the line ends after the operator.
assert diagnostics[0].line == 2, diagnostics[0].line
assert diagnostics[0].column >= 1
"#,
        );
    });
}

/// The columns count characters, not bytes: a multi-byte character before the problem does not
/// shift the column.
#[test]
fn columns_count_characters_in_non_ascii_text() {
    Python::attach(|py| {
        check(
            py,
            r#"
# The second line holds two multi-byte names and an operator the dialect does not know.
try:
    io.AeonModel.parse("αβ -> γδ\nαβ = γδ +\n")
except io.ParseError as error:
    diagnostic = error.diagnostics[0]
else:
    raise AssertionError("the broken input parsed")

assert diagnostic.line == 2
# The line holds eight characters before the `+`; a byte-counting column would be larger.
assert diagnostic.column <= 10, diagnostic.column
"#,
        );
    });
}

/// A conversion failure raises `ConversionError` whose `entries` carry the kebab-case code, the
/// variable and the message.
#[test]
fn conversion_errors_carry_entries() {
    Python::attach(|py| {
        check(
            py,
            r#"
model = io.LogicalModel()
variable = io.Variable("a b")
model.add_variable(variable)

# The default options refuse a name the target format cannot express.
try:
    io.aeon_from_logical(model, io.ConversionOptions())
except io.ConversionError as error:
    assert str(error), "the exception has a message"
    entries = error.entries
else:
    raise AssertionError("the invalid name was accepted")

assert entries, "the exception carries the entries"
entry = entries[0]
assert entry.code, "every entry has a code"
assert entry.code == entry.code.lower(), entry.code
assert " " not in entry.code, "codes are kebab-case"
assert entry.variable == "a b", entry.variable
assert entry.message, "every entry has a message"
"#,
        );
    });
}
