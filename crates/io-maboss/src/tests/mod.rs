//! Tests of the public API of the crate.

mod derivation;
mod editing;
mod errors;
mod evaluation;
mod parts;
mod reading;

use crate::{BndModel, Expression, RunConfigModel, config_dialect, dialect};
use biodivine_lib_io_core::parse_expression;

/// Parses a `.bnd` file, and checks that the model is equal after it is written and read again.
fn network(text: &str) -> BndModel {
    let network: BndModel = text.parse().expect("valid");
    assert_eq!(network.to_string().parse().as_ref(), Ok(&network));
    network
}

/// Parses a `.cfg` file, and checks that the model is equal after it is written and read again.
fn config(text: &str) -> RunConfigModel {
    let config: RunConfigModel = text.parse().expect("valid");
    assert_eq!(config.to_string().parse().as_ref(), Ok(&config));
    config
}

/// Parses an expression of a `.bnd` file.
fn expression(text: &str) -> Expression {
    parse_expression(dialect(), text)
        .expect("valid")
        .into_value()
}

/// Parses an expression of a `.cfg` file.
fn config_expression(text: &str) -> Expression {
    let parsed = parse_expression(config_dialect(), text);
    parsed.expect("valid").into_value()
}
