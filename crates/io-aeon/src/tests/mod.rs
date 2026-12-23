//! Tests of the public API of the crate.

mod editing;
mod errors;
mod reading;

use crate::{AeonModel, Expression, VariableName, dialect};
use biodivine_lib_io_core::parse_expression;

fn name(name: &str) -> VariableName {
    VariableName::new(name).expect("a valid name")
}

fn function(text: &str) -> Expression {
    parse_expression(dialect(), text)
        .expect("valid")
        .into_value()
}

/// Reads a file without warnings, and checks that writing and reading it gives the same model.
fn read(input: &str) -> AeonModel {
    let parsed = AeonModel::parse(input).expect("valid");
    assert_eq!(parsed.warnings(), []);
    let model = parsed.into_value();
    assert_eq!(model.to_string().parse(), Ok(model.clone()));
    model
}
