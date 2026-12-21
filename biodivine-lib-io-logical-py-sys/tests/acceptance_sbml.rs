//! The acceptance test of the SBML path: a document built by the SBML wrapper's classes is
//! accepted by the io-logical SBML converter through this py-sys, converts to the common model,
//! and converts back to a document the SBML wrapper accepts — one Python class per SBML type,
//! proven in both directions inside one interpreter.
//!
//! The fixture is hand-written (the shell and the transition shape follow the SBML-qual
//! specification and the converter's own fixture tests in `crates/io-logical`); it needs neither
//! the corpus nor the environment.

#![cfg(feature = "sbml")]

mod common;

use biodivine_lib_sbml_sys::PySbml;
use pyo3::prelude::*;

/// A two-species SBML-qual document: `signal` (max 1) drives `target` (max 1).
const DOCUMENT: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<sbml xmlns="http://www.sbml.org/sbml/level3/version1/core" level="3" version="1"
      xmlns:qual="http://www.sbml.org/sbml/level3/version1/qual/version1" qual:required="true">
  <model>
    <listOfCompartments><compartment id="cell" constant="true"/></listOfCompartments>
    <qual:listOfQualitativeSpecies>
      <qual:qualitativeSpecies qual:id="signal" qual:compartment="cell" qual:maxLevel="1"
                               qual:constant="false"/>
      <qual:qualitativeSpecies qual:id="target" qual:compartment="cell" qual:maxLevel="1"
                               qual:constant="false"/>
    </qual:listOfQualitativeSpecies>
    <qual:listOfTransitions>
      <qual:transition>
        <qual:listOfInputs>
          <qual:input qual:qualitativeSpecies="signal" qual:transitionEffect="none"/>
        </qual:listOfInputs>
        <qual:listOfOutputs>
          <qual:output qual:qualitativeSpecies="target" qual:transitionEffect="assignmentLevel"/>
        </qual:listOfOutputs>
        <qual:listOfFunctionTerms>
          <qual:defaultTerm qual:resultLevel="0"/>
          <qual:functionTerm qual:resultLevel="1">
            <math xmlns="http://www.w3.org/1998/Math/MathML">
              <apply><eq/><ci>signal</ci><cn type="integer">1</cn></apply>
            </math>
          </qual:functionTerm>
        </qual:listOfFunctionTerms>
      </qual:transition>
    </qual:listOfTransitions>
  </model>
</sbml>"#;

/// A document made by the SBML wrapper is accepted by the converter, and the converted document
/// is an instance of the SBML wrapper's class that round-trips through it.
#[test]
fn a_wrapper_document_converts_and_converts_back() {
    Python::attach(|py| {
        common::run_both(
            py,
            &format!(
                r#"
doc = sbml.Sbml.read_str({DOCUMENT:?})
assert isinstance(doc, sbml.Sbml)

# The converter accepts the wrapper's document.
conv = io.sbml_to_logical(doc)
model = conv.value
assert isinstance(model, io.LogicalModel)
assert len(model) == 2, "the two species"
names = sorted(v.identifier for v in model.variables)
assert names == ["signal", "target"]

# The conversion back produces a wrapper document.
back = io.sbml_from_logical(model, io.ConversionOptions())
doc2 = back.value
assert isinstance(doc2, sbml.Sbml), "the result is the SBML wrapper's class"

# The SBML wrapper reads the written document again, and the converter reads it again.
xml = doc2.to_xml_string()
doc3 = sbml.Sbml.read_str(xml)
conv3 = io.sbml_to_logical(doc3)
assert sorted(v.identifier for v in conv3.value.variables) == names
"#,
            ),
        )
        .expect("the whole path runs");

        // The Rust side sees the same single class: the converted object downcasts to the
        // wrapper's `PySbml`, which is only possible when both crates share one definition.
        let io = common::io_module(py);
        let sbml = common::sbml_module(py);
        let globals = pyo3::types::PyDict::new(py);
        globals.set_item("io", &io).unwrap();
        globals.set_item("sbml", &sbml).unwrap();
        py.run(
            &std::ffi::CString::new(format!(
                "doc = sbml.Sbml.read_str({DOCUMENT:?}); \
                 conv = io.sbml_to_logical(doc); \
                 result = io.sbml_from_logical(conv.value, io.ConversionOptions()).value"
            ))
            .expect("the test code holds no NUL"),
            Some(&globals),
            None,
        )
        .expect("the conversion runs");
        let result = globals.get_item("result").unwrap().unwrap();
        assert!(
            result.is_instance_of::<PySbml>(),
            "the converted document is an instance of the SBML wrapper's class"
        );
        let _wrapper = result
            .cast::<PySbml>()
            .expect("the downcast to the wrapper class succeeds");
    });
}

/// The converter refuses an object that is not an SBML document, with a `TypeError` that names
/// what it got.
#[test]
fn a_non_document_is_a_type_error() {
    Python::attach(|py| {
        common::run_both(
            py,
            r#"
try:
    io.sbml_to_logical(42)
except TypeError as error:
    assert "Sbml" in str(error), str(error)
else:
    raise AssertionError("a plain object was accepted")
"#,
        )
        .expect("the refusal runs");
    });
}
