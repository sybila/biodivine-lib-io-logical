//! The conversion path through the common model: a model converts to a format and back, the
//! report crosses the boundary, and the format detection works from a path and from content.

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

/// The two-variable model every test starts from: `a` is an input, `b` follows it.
const MODEL_SETUP: &str = r#"
model = io.LogicalModel()
model.add_variable(io.Variable("a"))
model.add_variable(io.Variable("b"))
model.add_regulation(io.Regulation("a", "b").with_sign(io.Sign.Positive))
model.set_update_function(
    "b",
    io.UpdateFunction.specified(
        [io.Term(1, io.Condition.comparison("a", io.ComparisonOperator.GreaterOrEqual, 1))],
        0,
    ),
)
assert model.is_input("a")
"#;

/// A model converts to `.aeon`, the text parses back, and the round trip keeps the model.
#[test]
fn the_aeon_round_trip_keeps_the_model() {
    Python::attach(|py| {
        check(
            py,
            &format!(
                r#"{MODEL_SETUP}
conversion = io.aeon_from_logical(model, io.ConversionOptions())
assert isinstance(conversion.value, io.AeonModel)
text = str(conversion.value)
assert text, "the written model is not empty"

again = io.AeonModel.parse(text)
assert isinstance(again.value, io.AeonModel)
back = io.aeon_to_logical(again.value)
assert sorted(v.identifier for v in back.value.variables) == ["a", "b"]
assert back.value.is_input("a")
assert not back.value.is_partially_specified("b")
assert back.value.regulations_of("b"), "the regulation survives"
"#,
            ),
        );
    });
}

/// The `.bnet` export writes every variable a rule — the input as an identity — and reports the
/// regulation the format cannot express.
#[test]
fn every_variable_gets_a_rule_and_the_report_says_what_was_dropped() {
    Python::attach(|py| {
        check(
            py,
            &format!(
                r#"{MODEL_SETUP}
conversion = io.bnet_from_logical(model, io.ConversionOptions())
codes = [entry.code for entry in conversion.report.entries]
# `.bnet` has no place for a regulation; the drop is reported.
assert "regulation-not-expressible" in codes, codes

text = str(conversion.value)
again = io.BnetModel.parse(text)
assert sorted(v for v in again.value.variables) == ["a", "b"]
# The input is written as the identity function.
rule = again.value.find_rule("a")
assert rule is not None
assert rule.function == "a", rule.function
"#,
            ),
        );
    });
}

/// The BooleanNet export round-trips through its own text form.
#[test]
fn the_booleannet_round_trip_keeps_the_model() {
    Python::attach(|py| {
        check(
            py,
            &format!(
                r#"{MODEL_SETUP}
conversion = io.booleannet_from_logical(model, io.ConversionOptions())
text = str(conversion.value)
again = io.BooleannetModel.parse(text)
back = io.booleannet_to_logical(again.value)
assert sorted(v.identifier for v in back.value.variables) == ["a", "b"]
# BooleanNet writes the input as the identity rule, so the read-back model has the function;
# turning identities back into inputs recovers the input.
back.value.turn_identities_into_inputs()
assert back.value.is_input("a")
"#,
            ),
        );
    });
}

/// The strict default refuses a dynamics change; `Dynamics::Allow` performs it and reports.
#[test]
fn the_dynamics_option_gates_the_multi_valued_export() {
    Python::attach(|py| {
        check(
            py,
            &format!(
                r#"{MODEL_SETUP}
# A multi-valued variable makes the Boolean formats refuse under the default dynamics policy.
multi = io.LogicalModel()
x = io.Variable("x")
x.set_max_level(2)
multi.add_variable(x)
multi.add_variable(io.Variable("y"))
multi.add_regulation(io.Regulation("x", "y"))

try:
    io.aeon_from_logical(multi, io.ConversionOptions())
except io.ConversionError as error:
    codes = [entry.code for entry in error.entries]
    assert "multi-level-variable" in codes, codes
else:
    raise AssertionError("the multi-valued model was written to a Boolean format")

options = io.ConversionOptions().with_dynamics(io.Dynamics.Allow)
conversion = io.aeon_from_logical(multi, options)
assert isinstance(conversion.value, io.AeonModel)
"#,
            ),
        );
    });
}

/// The renaming option rewrites the invalid names injectively and reports the mapping.
#[test]
fn the_renaming_option_rewrites_and_reports() {
    Python::attach(|py| {
        check(
            py,
            &format!(
                r#"{MODEL_SETUP}
# `a b` is not a name the Boolean formats can express.
renamed = io.LogicalModel()
renamed.add_variable(io.Variable("a b"))
renamed.add_variable(io.Variable("c"))
renamed.add_regulation(io.Regulation("a b", "c"))
renamed.set_update_function(
    "c",
    io.UpdateFunction.specified(
        [io.Term(1, io.Condition.comparison("a b", io.ComparisonOperator.GreaterOrEqual, 1))],
        0,
    ),
)

options = io.ConversionOptions().with_renaming(io.Renaming.Allow)
conversion = io.booleannet_from_logical(renamed, options)
names = sorted(conversion.value.variables)
assert "a b" not in names
codes = [entry.code for entry in conversion.report.entries]
assert "renamed" in codes, codes
"#,
            ),
        );
    });
}

/// The format detection reads the extension and the content, content first.
#[test]
fn the_format_detection_works_from_path_and_content() {
    Python::attach(|py| {
        check(
            py,
            r##"
assert io.ModelFormat.from_path("model.aeon").kind == "aeon"
assert io.ModelFormat.from_path("model.bnet").kind == "bnet"
assert io.ModelFormat.from_path("model.booleannet.txt").kind == "booleannet"
assert io.ModelFormat.from_path("model.xyz") is None

assert io.ModelFormat.from_content("targets, factors\na, 1\n").kind == "bnet"
assert io.ModelFormat.from_content("# a comment\n\na* = not b\n").kind == "booleannet"
assert io.ModelFormat.from_content("a -> b\n").kind == "aeon"

# The content decides even when the extension would suggest otherwise.
assert io.ModelFormat.detect("model.aeon", "a* = b\n").kind == "booleannet"
# With nothing to read, the extension is the fallback.
assert io.ModelFormat.detect("model.bnet", "# only a comment\n").kind == "bnet"
assert io.ModelFormat.detect(None, "nonsense\n") is None
"##,
        );
    });
}

/// The common model's key operations work from Python: validation, the Boolean encoding, the
/// disjointing and the identity turning.
#[test]
fn the_logical_model_operations_work() {
    Python::attach(|py| {
        check(
            py,
            &format!(
                r#"{MODEL_SETUP}
report = model.validate()
assert report.is_empty, [i.message for i in report.issues]

encoded = model.boolean_encoding()
assert sorted(v.identifier for v in encoded.variables) == ["a", "b"]

disjoint = model.disjoint_update_functions()
assert sorted(v.identifier for v in disjoint.variables) == ["a", "b"]

identities = io.LogicalModel()
for v in model.variables:
    identities.add_variable(v)
identities.turn_inputs_into_identities()
assert not identities.is_input("a")
identities.turn_identities_into_inputs()
assert identities.is_input("a")

# The rewriting entry point: both callables are Python functions.
rewriting = model.rename_invalid_names(
    lambda name: name.isidentifier(),
    lambda name: name.replace(" ", "_"),
)
assert rewriting.mapping == []
"#,
            ),
        );
    });
}
