//! Reading, editing and writing the models of all formats.

mod common;

use common::run;

#[test]
fn aeon() {
    run(r##"
text = "#! version: 1\n# A comment.\na -> b\nb -|? a\n$a: !b\n"
parsed = io.AeonModel.parse(text)
model = parsed.value
assert parsed.warnings == []
assert model.variables == ["a", "b"]
assert [(it.source, it.target, it.sign, it.is_essential) for it in model.regulations] == [
    ("a", "b", io.AeonSign.Positive, True), ("b", "a", io.AeonSign.Negative, False)]
assert model.find_update_function("a").function == "!b"
assert model.find_update_function("b") is None
assert [it.strip() for it in model.comments] == ["A comment."]
assert (model.annotations[0].path, model.annotations[0].value) == (["version"], "1")
assert io.AeonModel.parse(str(model)).value == model
assert repr(model) == "AeonModel(variables=2)"

built = io.AeonModel()
built.add_annotation(io.AeonAnnotation(["version"], "1"))
assert io.AeonAnnotation.parse("version: 1") == io.AeonAnnotation(["version"], "1")
built.add_comment(model.comments[0])
built.add_regulation(io.AeonRegulation("a", "b", io.AeonSign.Positive))
built.add_regulation(io.AeonRegulation("b", "a", io.AeonSign.Negative).with_essential(False))
built.add_update_function("a", "b")
built.set_update_function("a", "!b")
assert built == model

assert built.remove_regulation(1) == model.regulations[1]
assert built.remove_update_function(0).target == "a"
assert built.remove_comment(0) == model.comments[0]
assert built.remove_annotation(0) == model.annotations[0]
assert built != model
fails(IndexError, built.remove_comment, 0)
"##);
}

#[test]
fn bnet() {
    run(r##"
model = io.BnetModel.parse("targets, factors, probabilities\n# C\na, !b, 0.5\na, 1, 0.5\nb, a").value
assert model.variables == ["a", "b"]
assert [it.probability for it in model.rules] == [0.5, 0.5, None]
assert [it.function for it in model.rules_for("a")] == ["!b", "1"]
assert model.find_rule("b").function == "a" and model.find_rule("c") is None
assert io.BnetModel.parse(str(model)).value == model

built = io.BnetModel()
built.add_comment(model.comments[0])
built.add_rule("a", "b")
built.set_rule("a", "!b", 0.5)
built.add_rule("a", "1", probability=0.5)
built.add_rule("b", "a")
assert built == model, str(built)
assert built.remove_rule(2).target == "b"
assert built.remove_comment(0) == model.comments[0]
fails(IndexError, built.remove_rule, 2)
"##);
}

#[test]
fn booleannet() {
    run(r##"
model = io.BooleannetModel.parse("# C\na = True\nb = Random\n1: a* = not b\n2: b* = a\n").value
assert model.variables == ["a", "b"]
assert model.initial_values == [("a", io.InitialValue.True_), ("b", io.InitialValue.Random)]
assert model.find_initial_value("b") == io.InitialValue.Random
assert [(it.target, it.rank, it.function) for it in model.rules] == [
    ("a", 1, "not b"), ("b", 2, "a")]
assert model.rules_for("a") == model.rules[:1]
assert io.BooleannetModel.parse(str(model)).value == model

built = io.BooleannetModel()
built.add_comment(model.comments[0])
built.add_initial_value("a", io.InitialValue.True_)
built.add_initial_value("b", io.InitialValue.Random)
built.add_rule("a", "b")
built.set_rule("a", "not b", 1)
built.add_rule("b", "a", rank=2)
assert built == model, str(built)
assert built.remove_initial_value(1) == ("b", io.InitialValue.Random)
assert built.remove_rule(0).rank == 1
assert built.remove_comment(0) == model.comments[0]
fails(IndexError, built.remove_initial_value, 1)
"##);
}

#[test]
fn maboss_network() {
    run(r##"
text = """// First.
node A { logic = B; rate_up = @logic ? $u : 0; description = "Gene"; }
node B { /* Input. */ }
"""
model = io.BndModel.parse(text).value
assert [type(it) for it in model.elements] == [io.MaBoSSComment, io.BndNode, io.BndNode]
a = model.find_node("A")
assert a.expression("rate_up") == "@logic ? $u : 0" and a.text("description") == "Gene"
assert [(it.name, it.expression, it.text) for it in a.attributes][::2] == [
    ("logic", "B", None), ("description", None, "Gene")]
assert type(model.nodes[1].items[0]) is io.MaBoSSComment
assert io.BndModel.parse(str(model)).value == model

# A node is a copy, so the model changes only with `set_node`.
a.set_attribute(io.BndAttribute.with_expression("logic", "!B"))
a.add_item(io.BndAttribute.with_text("note", "N"))
assert a.remove_item(2).name == "description"
assert model.find_node("A").expression("logic") == "B"
model.set_node(a)
assert model.find_node("A") == a
fails(io.ModelError, model.set_node, io.BndNode("C"))
model.add_element(io.BndNode("C"))
model.add_element(io.MaBoSSComment("Last."))
assert model.remove_element(3).name == "C" and model.remove_element(3).text == "Last."
fails(IndexError, model.remove_element, 3)

[derived, constant] = model.derive_functions({"u": 1.0})
assert derived.name == "A" and derived.source == io.DynamicsSource.Rates
assert derived.logic_comparison == io.LogicComparison.Agrees, derived.logic_comparison
assert "B" in derived.function
assert constant.source == io.DynamicsSource.Neither

assert io.maboss_evaluate("A ? 2 * $u : 0", {"A": 1, "$u": 0.5}) == 1.0
fails(io.EvaluationError, io.maboss_evaluate, "A", {})
error = fails(io.DerivationError, model.derive_functions, {})
assert (error.node, error.attribute) == ("A", "rate_up"), str(error)
"##);
}

#[test]
fn maboss_files() {
    run(r##"
text = """// First.
$u = 2 * 3;
max_time = 10;
A.istate = 1;
A.schedule = 0: 1, 20: $u;
[A, B].istate = 0.5 [0, 1], 0.5 [1, 0];
"""
model = io.RunConfigModel.parse(text).value
built = io.RunConfigModel()
built.add_element(io.MaBoSSComment(" First."))
built.add_element(io.ParameterAssignment("u", "2 * 3"))
built.add_element(io.RunSetting("max_time", "10"))
built.add_element(io.NodeAttribute("A", "istate", "1"))
entries = [io.ScheduleEntry("0", "1"), io.ScheduleEntry("20", "$u")]
built.add_element(io.NodeSchedule("A", "schedule", entries))
terms = [io.IStateTerm("0.5", ["0", "1"]), io.IStateTerm("0.5", ["1", "0"])]
built.add_element(io.IStateGroup(["A", "B"], terms))

assert built == model, str(built)
assert io.RunConfigModel.parse(str(built)).value == built
assert built.elements[1:] == (built.parameters + built.settings + built.node_attributes
    + built.schedules + built.istate_groups)
assert (built.parameters[0].name, built.parameters[0].value) == ("u", "2 * 3")
assert (built.settings[0].key, built.settings[0].value) == ("max_time", "10")
attribute = built.node_attributes[0]
assert (attribute.node, attribute.name, attribute.value) == ("A", "istate", "1")
schedule = built.schedules[0]
assert (schedule.node, schedule.name, schedule.entries) == ("A", "schedule", entries)
assert (entries[1].time, entries[1].value) == ("20", "$u")
group = built.istate_groups[0]
assert (group.nodes, group.terms) == (["A", "B"], terms)
assert (terms[0].probability, terms[0].states) == ("0.5", ["0", "1"])
assert built.parameter_values() == {"u": 6.0}
assert built.remove_element(0).text == " First."

network = io.BndModel.parse("node A {}").value
model = io.MaBoSSModel("m.bnd", network)
model.add_config("m.cfg", built)
assert model.network_name == "m.bnd" and model.network == network
assert model.configs == [("m.cfg", built)]
assert io.MaBoSSModel.read_parts(model.write_parts()).value == model
model.set_config("m.cfg", io.RunConfigModel())
model.set_network(io.BndModel())
assert repr(model) == "MaBoSSModel(nodes=0, configs=1)"
assert model.configs[0][1].elements == []
fails(io.ModelError, model.set_config, "other.cfg", built)
"##);
}

#[test]
fn tabular_qual() {
    run(r##"
import pathlib, tempfile

model = io.TabularQualModel()
info = io.TabularQualInfo()
info.set_field("Name", "Toy")
info.set_field("Mood", "Good")
info.add_creator("Doe, Jane")
info.add_contributor("Roe, Richard")
info.add_note("A note")
assert (info.name, info.id, info.field("Mood")) == ("Toy", None, "Good")
assert info.other_fields == [("Mood", "Good")] and len(info.fields) == 5
assert (info.creators, info.contributors, info.notes) == (["Doe, Jane"], ["Roe, Richard"], ["A note"])
model.set_info(info)
assert model.info == info

a = io.TabularQualSpecies("A")
a.set_name("Gene A")
a.set_compartment("cell")
a.set_species_type(io.TabularQualSpeciesType.Input)
a.set_constant(True)
a.set_initial_level(1)
a.set_max_level(2)
a.add_annotation("is", "uniprot:P1")
a.add_note("N")
a.set_comments("C")
a.set_other_cell("Color", "red")
assert (a.id, a.name, a.compartment) == ("A", "Gene A", "cell")
assert (a.species_type, a.constant) == (io.TabularQualSpeciesType.Input, True)
assert (a.initial_level, a.max_level) == (1, 2)
assert (a.annotations, a.notes, a.comments) == ([("is", "uniprot:P1")], ["N"], "C")
assert a.other_cells == [("Color", "red")]
fails(io.ModelError, a.set_other_cell, "Name", "x")
model.add_species(a)
model.add_species(io.TabularQualSpecies("B"))

transition = io.TabularQualTransition("B", "A:2")
transition.set_level(1)
transition.set_id("t1")
transition.set_name("T")
assert (transition.id, transition.name, transition.target) == ("t1", "T", "B")
assert (transition.level, transition.rule) == (1, "A >= 2")
model.add_transition(transition)
transition.set_rule("A >= 1")
assert model.set_transition(0, transition).rule == "A >= 2"
interaction = io.TabularQualInteraction("A", "B")
interaction.set_sign(io.TabularQualSign.Positive)
assert (interaction.source, interaction.target) == ("A", "B")
model.add_interaction(interaction)
assert model.interactions[0].sign == io.TabularQualSign.Positive
sheet = io.TabularQualSheet("Extra", [["x", "y"], ["z"]])
model.add_other_sheet(sheet)
assert (sheet.name, sheet.rows) == ("Extra", [["x", "y"], ["z"]])

assert model.find_species("Gene A") == a
assert model.update_functions == [(model.species[1], [transition])]
assert model.constants == [a]

# All ways to write the model give the same content.
for parsed in [
    io.TabularQualModel.parse(str(model)),
    io.TabularQualModel.read_parts(model.write_parts()),
    io.TabularQualModel.read_workbook_bytes(model.write_workbook_bytes()),
]:
    assert parsed.value.species == model.species
    assert parsed.value.transitions == model.transitions
with tempfile.TemporaryDirectory() as directory:
    directory = pathlib.Path(directory)
    model.write_path(directory / "csv")
    assert io.TabularQualModel.read_path(directory / "csv").value.info == info
    model.write_workbook_path(directory / "model.xlsx")
    parsed = io.TabularQualModel.read_workbook_path(directory / "model.xlsx")
    assert parsed.value.other_sheets == [sheet]
    fails(io.ParseError, io.TabularQualModel.read_workbook_path, directory / "model.xlsx",
        max_unpacked_bytes=10)

fails(io.ModelError, model.remove_species, 0)
assert model.remove_transition(0) == transition
assert model.remove_interaction(0) == interaction
fails(IndexError, model.set_interaction, 0, interaction)
assert model.set_species(1, io.TabularQualSpecies("C")).id == "B"
assert model.remove_species(1).id == "C"
assert model.remove_other_sheet(0) == sheet
fails(IndexError, model.remove_species, 7)
fails(IndexError, model.remove_transition, 7)
"##);
}

#[test]
fn ginsim() {
    run(r##"
import pathlib, tempfile

model = io.GinsimModel()
model.set_id("toy")
assert model.id == "toy"
fails(io.ModelError, model.set_id, "a b")
a = io.GinsimVariable("A")
a.set_name("Gene A")
a.set_max_level(2)
a.make_input()
a.set_position(10, 20)
a.set_annotation(io.GinsimAnnotation(["uniprot:P1"], "Note"))
assert (a.id, a.name, a.max_level, a.is_input, a.position) == ("A", "Gene A", 2, True, (10, 20))
assert (a.annotation.links, a.annotation.comment) == (["uniprot:P1"], "Note")
assert io.GinsimAnnotation().is_empty
model.add_variable(a)
b = io.GinsimVariable("B")
b.set_base_level(0)
b.set_parameters([io.GinsimParameter(1, ["A:B"])])
model.add_variable(b)
assert b.base_level == 0 and b.parameters[0].interactions == ["A:B"]

edge = io.GinsimEdge("A", "B")
edge.set_min_level(2)
edge.set_max_level(None)
edge.set_sign(io.GinsimSign.Positive)
assert (edge.id, edge.source, edge.target) == ("A:B", "A", "B")
assert (edge.min_level, edge.max_level, edge.sign) == (2, None, io.GinsimSign.Positive)
assert edge.effects == [] and edge.annotation.is_empty and edge.unknown_elements == []
model.add_edge(edge)
assert model.edges == [edge]

function = model.update_function("B")
assert (function.terms[0].level, function.terms[0].condition) == (1, "A >= 2")
assert function.evaluate({"A": 2}) == 1 and function.evaluate({"A": 1}) == 0
assert fails(KeyError, function.evaluate, {}).args == ("A",)
assert model.update_functions()[1] == ("B", function)

# A variable is a copy, so the model changes only with `set_variable`.
b.make_internal()
b.set_parameters([])
b.set_expression_terms([io.GinsimExpressionTerm(1, ["!A"])])
assert model.find_variable("B") != b
model.set_variable(b)
assert model.variables == [a, b]
assert (b.expression_terms[0].level, b.expression_terms[0].expressions) == (1, ["!A"])

state = io.GinsimInitialState("start", [("B", [0, 1])])
model.set_initial_states([state])
model.set_initial_input_states([io.GinsimInitialState("on", [("A", [2])])])
assert model.initial_states == [state] and state.levels == [("B", [0, 1])]
assert model.initial_input_states[0].name == "on"
model.set_annotation(io.GinsimAnnotation(comment="Model"))
assert model.annotation.comment == "Model"

archive = model.write_bytes()
assert type(archive) is bytes
read = io.GinsimModel.read_bytes(archive).value
assert read.variables == model.variables and read.initial_states == [state]
assert io.GinsimModel.parse(str(read)).value.edges == [edge]
assert read.other_entries == [] and read.unknown_elements == []
assert read.id is not None and read.document_type is not None
fails(io.ParseError, io.GinsimModel.read_bytes, archive, max_entries=0)
with tempfile.TemporaryDirectory() as directory:
    path = pathlib.Path(directory) / "model.zginml"
    path.write_bytes(archive)
    assert io.GinsimModel.read_path(path).value == read
    fails(io.ParseError, io.GinsimModel.read_path, path, max_total_bytes=10)

element = model.find_variable("A").element
assert element.name == "node" and element.attribute("id") == "A"
assert ("id", "A") in element.attributes
annotation = element.find_child("annotation")
assert annotation in element.child_elements and annotation in element.children
assert "Note" in annotation.text

assert model.remove_edge(0) == edge
fails(IndexError, model.remove_edge, 0)
assert model.remove_variable("B") == b
fails(io.ModelError, model.remove_variable, "B")
"##);
}

#[test]
fn ginsim_keeps_unknown_content() {
    run(r##"
import io as python_io, zipfile

model = io.GinsimModel()
model.add_variable(io.GinsimVariable("A"))
document = str(model).replace("</graph>", "<extra>x<b/></extra></graph>")
buffer = python_io.BytesIO()
with zipfile.ZipFile(buffer, "w") as archive:
    archive.writestr("GINsim-data/regulatoryGraph.ginml", document)
    archive.writestr("GINsim-data/mutant", b"\x00data")
model = io.GinsimModel.read_bytes(buffer.getvalue()).value
[entry] = model.other_entries
assert (entry.name, entry.content) == ("GINsim-data/mutant", b"\x00data")
[extra] = model.unknown_elements
assert extra.children[0] == "x" and extra.children[1].name == "b"
"##);
}

#[test]
fn model_format() {
    run(r##"
import pathlib

assert io.ModelFormat.from_path("x.aeon") == io.ModelFormat.Aeon
assert io.ModelFormat.from_path(pathlib.Path("x.unknown")) is None
assert io.ModelFormat.from_content(b"targets, factors\n") == io.ModelFormat.Bnet
assert io.ModelFormat.detect("x.bnet", b"a* = b\n") == io.ModelFormat.BooleanNet
assert io.ModelFormat.detect("x.bnet", b"") == io.ModelFormat.Bnet
"##);
}
