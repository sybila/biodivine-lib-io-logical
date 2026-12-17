//! Helpers shared by the integration tests of this crate.
//!
//! Every test binary of this directory compiles this module, and each one uses only the part it
//! needs; the unused parts of the others are reported as dead code, which is expected here.
#![allow(dead_code)]

use std::path::Path;

use biodivine_lib_io_tabular_qual::TabularQualModel;

/// Reads a fixture directory of the `test-inputs/` tree, relative to the crate root.
pub fn fixture(name: &str) -> TabularQualModel {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("test-inputs")
        .join(name);
    match TabularQualModel::read_path(&path) {
        Ok(parsed) => parsed.into_value(),
        Err(error) => panic!("the fixture `{name}` does not read: {error}"),
    }
}
