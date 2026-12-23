//! The exceptions, and the rules that hold for all classes.

mod common;

use common::run;

#[test]
fn parse_errors() {
    run(r##"
for kind in [io.AeonModel, io.BnetModel, io.BooleannetModel, io.BndModel, io.RunConfigModel,
        io.TabularQualModel, io.GinsimModel]:
    error = fails(io.ParseError, kind.parse, "?? not a model ??")
    assert error.diagnostics, kind
    assert all(it.message in str(error) for it in error.diagnostics)

error = fails(io.ParseError, io.BnetModel.parse, "targets, factors\na, b &\nb, 7\n")
first, second = error.diagnostics
assert (first.line, second.line, second.column) == (2, 3, 4)
assert (second.code, second.severity) == ("invalid-constant", io.Severity.Error)
assert (second.span_start, second.span_end) == (27, 28)
assert second.code in str(second) and second.code in repr(second)

[warning] = io.BnetModel.parse("targets, factors\na, b => c\n").warnings
assert (warning.code, warning.severity) == ("operator-outside-grammar", io.Severity.Warning)
fails(io.ParseError, io.TabularQualModel.read_parts, [])
fails(io.ParseError, io.MaBoSSModel.read_parts, [])
"##);
}

#[test]
fn invalid_edits() {
    run(r##"
model = io.BnetModel()
error = fails(io.ParseError, model.add_rule, "a", "b &")
assert error.diagnostics[0].line == 1
for function, *arguments in [
    (model.add_rule, "not a name", "a"),
    (model.add_rule, "a", "f(b)"),
    (model.add_rule, "a", "b", 2.0),
    (model.add_rule, "a", "b", float("nan")),
    (model.add_comment, "two\nlines"),
    (io.AeonModel().add_update_function, "true", "a"),
    (io.AeonAnnotation, [""], "a\nb"),
    (io.BooleannetModel().add_rule, "True", "a"),
    (io.BndNode, "node"),
    (io.MaBoSSComment, "*/\n"),
    (io.ScheduleEntry, "-1", "0"),
    (io.IStateGroup, [], []),
    (io.MaBoSSModel, "no-extension", io.BndModel()),
    (io.GinsimVariable, "1"),
    (io.GinsimModel().add_edge, io.GinsimEdge("a", "b")),
    (io.TabularQualModel().add_transition, io.TabularQualTransition("a", "b")),
    (io.Variable, ""),
    (io.LogicalModel().add_regulation, io.Regulation("a", "b")),
]:
    fails(io.ModelError, function, *arguments)
assert model == io.BnetModel()
fails(TypeError, io.BndModel().add_element, "text")
"##);
}

#[test]
fn deep_expressions() {
    run(r##"
deep = "!(" * 100_000 + "a" + ")" * 100_000
fails(io.ParseError, io.BnetModel().add_rule, "a", deep)
fails(io.ParseError, io.maboss_evaluate, deep, {"a": 1})
"##);
}

#[test]
fn missing_files() {
    run(r##"
missing = "/this/does/not/exist"
fails(FileNotFoundError, io.GinsimModel.read_path, missing)
fails(FileNotFoundError, io.TabularQualModel.read_path, missing)
fails(FileNotFoundError, io.TabularQualModel.read_workbook_path, missing)
fails(FileNotFoundError, io.TabularQualModel().write_workbook_path, missing + "/x.xlsx")
"##);
}

/// Every class has documentation and the right module, and objects of immutable classes have a
/// hash.
#[test]
fn all_classes() {
    run(r##"
classes = [it for it in vars(io).values() if isinstance(it, type)]
assert len(classes) > 60
for it in classes:
    assert it.__module__ == "biodivine_sys.io_logical", it
    assert it.__doc__, it
for value in [io.BnetModel(), io.LogicalModel(), io.Variable("a"), io.BndNode("a")]:
    fails(TypeError, hash, value)
    assert value == type(value)(*(["a"] if type(value) in (io.Variable, io.BndNode) else []))
    assert value != 1
assert hash(io.Regulation("a", "b")) == hash(io.Regulation("a", "b"))
assert hash(io.Sign.Dual) == hash(io.Sign.Dual) and io.Sign.Dual != io.Sign.Unrestricted
assert io.__version__
"##);
}
