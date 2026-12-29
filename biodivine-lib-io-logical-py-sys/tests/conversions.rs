//! The conversions between the common model and the formats.

mod common;

use common::run;

#[test]
fn all_formats_with_one_file() {
    run(r##"
file = io.BnetModel.parse("targets, factors\n# A toggle.\na, !b\nb, !a\n").value
conversion = io.bnet_to_logical(file)
model = conversion.value
assert type(model) is io.LogicalModel
[entry] = conversion.report
assert (entry.code, entry.variable) == ("comments-dropped", None) and entry.message
assert entry.message in str(entry)

for to_logical, from_logical, kind in [
    (io.aeon_to_logical, io.aeon_from_logical, io.AeonModel),
    (io.bnet_to_logical, io.bnet_from_logical, io.BnetModel),
    (io.booleannet_to_logical, io.booleannet_from_logical, io.BooleannetModel),
    (io.bma_to_logical, io.bma_from_logical, bma.BmaModel),
    (io.ginsim_to_logical, io.ginsim_from_logical, io.GinsimModel),
    (io.sbml_to_logical, io.sbml_from_logical, sbml.Sbml),
    (io.tabular_qual_to_logical, io.tabular_qual_from_logical, io.TabularQualModel),
]:
    written = from_logical(model, None).value
    assert type(written) is kind
    functions = [it.update_function for it in to_logical(written).value.variables]
    assert len(functions) == 2 and None not in functions
assert str(io.booleannet_from_logical(model).value) == "a* = not b\nb* = not a\n"
"##);
}

#[test]
fn maboss() {
    run(r##"
network = io.BndModel.parse("node A {}\nnode B { rate_up = A ? $u : 0; rate_down = A ? 0 : $u; }").value
config = io.RunConfigModel.parse("$u = 10; A.istate = 1;").value
model = io.maboss_to_logical(network, config).value
assert model.find_variable("A").is_input and model.find_variable("A").initial_level == 1

network, config = io.maboss_from_logical(model).value
assert type(network) is io.BndModel and type(config) is io.RunConfigModel
assert network.find_node("B").expression("logic") == "A"
assert io.maboss_to_logical(network, config).value.find_variable("B").update_function is not None

error = fails(io.ConversionError, io.maboss_to_logical, network, io.RunConfigModel())
assert error.reasons[0].variable == "B"
"##);
}

#[test]
fn options_and_errors() {
    run(r##"
options = io.ConversionOptions()
assert (options.renaming, options.dynamics) == (io.Renaming.Forbid, io.Dynamics.Preserve)
model = io.LogicalModel()
variable = io.Variable("NF-kB")
variable.set_max_level(2)
model.add_variable(variable)

error = fails(io.ConversionError, io.bnet_from_logical, model)
assert isinstance(error, io.IoLogicalError)
assert error.reasons and all(type(it) is io.ReportEntry for it in error.reasons)
fails(io.ConversionError, io.bnet_from_logical, model, options.with_renaming(io.Renaming.Allow))

options = options.with_renaming(io.Renaming.Allow).with_dynamics(io.Dynamics.Change)
assert (options.renaming, options.dynamics) == (io.Renaming.Allow, io.Dynamics.Change)
conversion = io.bnet_from_logical(model, options)
assert len(conversion.value.variables) == 2
assert "renamed" in [it.code for it in conversion.report]
"##);
}
