//! Tests of the public API of the crate.

mod archives;
mod editing;
mod errors;
mod reading;
mod update_functions;

use crate::{GinsimModel, ParseError, Parsed, Severity};

/// Creates a document whose graph has the given content.
fn document(graph: &str) -> String {
    format!(
        "<gxl xmlns:xlink=\"http://www.w3.org/1999/xlink\">\n\
         <graph id=\"g\" class=\"regulatory\">{graph}</graph></gxl>"
    )
}

/// Reads a document without warnings, and checks that both ways to write it keep the model.
fn read(graph: &str) -> GinsimModel {
    let parsed = GinsimModel::parse(&document(graph)).expect("valid");
    assert_eq!(parsed.warnings(), []);
    let model = parsed.into_value();
    check_writing(&model);
    model
}

fn check_writing(model: &GinsimModel) {
    let archive = model.write_bytes();
    let again = GinsimModel::read_bytes(&archive).expect("valid");
    assert_eq!(again.value(), model);
    assert_eq!(again.value().write_bytes(), archive);

    // A document has all content except for the other files.
    let again: GinsimModel = model.to_string().parse().expect("valid");
    assert_eq!(again.to_string(), model.to_string());
}

/// The codes of the errors, or of the warnings when there are no errors.
fn codes(result: Result<Parsed<GinsimModel>, ParseError>) -> (Option<Severity>, Vec<String>) {
    let (severity, problems) = match &result {
        Ok(parsed) => (Severity::Warning, parsed.warnings()),
        Err(error) => (Severity::Error, error.diagnostics()),
    };
    let problems = problems.iter().filter(|p| p.severity() == severity);
    let codes: Vec<_> = problems.map(|p| p.code().to_owned()).collect();
    ((!codes.is_empty()).then_some(severity), codes)
}
