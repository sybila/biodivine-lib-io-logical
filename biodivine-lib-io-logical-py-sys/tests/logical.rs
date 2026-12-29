//! The common model and its parts.

mod common;

use common::run;

#[test]
fn building_and_editing() {
    run(r##"
C, Op = io.Condition, io.ComparisonOperator

a = io.Variable("a")
a.set_display_name("Gene A")
a.set_max_level(2)
a.set_initial_level(1)
no_b = C.comparison("b", Op.Equal, 0)
a.set_update_function(io.UpdateFunction([io.Term(2, no_b)], 0))
assert (a.name, a.display_name, a.max_level, a.initial_level) == ("a", "Gene A", 2, 1)
assert (a.update_function.default_level, a.update_function.terms[0].level) == (0, 2)
assert a.update_function.selects_at_least(1) == no_b == a.update_function.terms[0].condition
b = io.Variable("b")
assert b.update_function is None and b.initial_level is None and b.annotations.is_empty

model = io.LogicalModel()
model.add_variable(a)
model.add_variable(b)
function = io.UpdateFunction.boolean(C.comparison("a", Op.Less, 2))
model.set_update_function("b", function)
assert model.find_variable("b").update_function == function
assert model.find_variable("c") is None

regulation = io.Regulation("a", "b").with_sign(io.Sign.Negative)
regulation = regulation.with_essentiality(io.Essentiality.Essential)
assert (regulation.source, regulation.target) == ("a", "b")
assert (regulation.sign, regulation.essentiality) == (io.Sign.Negative, io.Essentiality.Essential)
default = io.Regulation("a", "b")
assert default.sign == io.Sign.Unrestricted
assert default.essentiality == io.Essentiality.Unrestricted
unused = default.with_essentiality(io.Essentiality.Inessential)
assert unused.essentiality == io.Essentiality.Inessential
model.add_regulation(regulation)
assert model.regulations == model.regulations_of("b") == [regulation]
assert model.regulations_of("a") == []
assert model.find_regulation("a", "b") == regulation and model.find_regulation("b", "a") is None
fails(io.ModelError, model.add_regulation, default)

# A variable is a copy, so its methods do not change the model.
a.set_initial_level(None)
assert model.find_variable("a").initial_level == 1
model.set_initial_level("a", None)
assert model.variables[0] == a
model.set_display_name("b", "Gene B")
fails(io.ModelError, model.set_max_level, "a", 1)
model.set_max_level("b", 2)
b = model.find_variable("b")
assert (b.display_name, b.max_level) == ("Gene B", 2)
model.set_max_level("b", 1)

assert model.validate() == []
encoded = model.boolean_encoding()
assert [it.name for it in encoded.variables] == ["a_b1", "a_b2", "b"]
before = str(model.variables)
model.make_terms_disjoint()
assert str(model.variables) == before

model.rename_variables({"a": "x"})
assert model.regulations[0].source == "x"
assert model.remove_regulation("x", "b").source == "x"
fails(io.ModelError, model.remove_regulation, "x", "b")
assert model.remove_variable("x").name == "x"
fails(io.ModelError, model.remove_variable, "x")
for change, value in [(model.set_display_name, None), (model.set_max_level, 1),
        (model.set_initial_level, None), (model.set_update_function, None),
        (model.set_variable_annotations, io.Annotations())]:
    fails(io.ModelError, change, "x", value)
"##);
}

#[test]
fn inputs() {
    run(r##"
model = io.LogicalModel()
model.add_variable(io.Variable("a"))
model.add_variable(io.Variable("b"))
model.add_regulation(io.Regulation("a", "b"))
a, b = model.variables
assert not a.is_input and not a.is_fully_specified
model.turn_unknown_constants_into_inputs()
a, b = model.variables
assert a.is_input and a.is_fully_specified and not b.is_input and not b.is_fully_specified
assert not model.is_fully_specified
model.set_update_function("b", io.UpdateFunction.from_expression("a", 1))
assert model.is_fully_specified
model.turn_inputs_into_unknown_constants()
assert model.find_variable("a").update_function is None
"##);
}

#[test]
fn conditions() {
    run(r##"
C, Op = io.Condition, io.ComparisonOperator
a, b = C.comparison("a", Op.GreaterOrEqual, 1), C.comparison("b", Op.Less, 2)
assert (a.kind, a.variable, a.operator, a.level) == ("comparison", "a", Op.GreaterOrEqual, 1)
assert a.expression == io.LevelExpression.variable_level("a") and a.children == []
for condition, kind, children in [
    (C.true_condition(), "true", []),
    (C.false_condition(), "false", []),
    (C.and_condition([a, b]), "and", [a, b]),
    (C.or_condition([a, b]), "or", [a, b]),
    (C.not_condition(a), "not", [a]),
]:
    assert (condition.kind, condition.children) == (kind, children)
    assert condition.variable is condition.operator is condition.level is None
    assert condition.expression is None
assert C.and_condition([]) == C.true_condition()
assert C.not_condition(C.not_condition(a)) == a
assert C.implies(a, b) == C.or_condition([C.not_condition(a), b])
both, none = C.and_condition([a, b]), [C.not_condition(it) for it in [a, b]]
assert C.iff(a, b) == C.or_condition([both, C.and_condition(none)])
assert C.xor(a, b) == C.or_condition([C.and_condition([a, none[1]]), C.and_condition([none[0], b])])
assert len({a, b, C.comparison("a", Op.GreaterOrEqual, 1)}) == 2

# The depth has a limit, so no operation can exceed the stack.
E = io.LevelExpression
deep = E.variable_level("a")
for level in range(499):
    deep = E.call("f", [deep])
fails(io.ModelError, E.call, "f", [deep])
deep = C.comparison(deep, Op.Equal, 1)
for create in [lambda: E.call("f", [deep]), lambda: C.not_condition(deep),
        lambda: C.implies(deep, a), lambda: C.iff(deep, a), lambda: C.xor(a, deep)]:
    fails(io.ModelError, create)
model = io.LogicalModel()
variable = io.Variable("a")
variable.set_update_function(io.UpdateFunction.boolean(deep))
model.add_variable(variable)
model.add_function(io.FunctionSymbol.boolean("f", 1))
model.boolean_encoding().validate()
repr(deep), hash(deep), deep == deep
fails(io.ConversionError, io.bnet_from_logical, model)
"##);
}

#[test]
fn level_expressions() {
    run(r##"
C, E, Op = io.Condition, io.LevelExpression, io.ComparisonOperator
x, b = E.variable_level("x"), C.comparison("b", Op.Greater, 0)
assert (x.kind, x.variable, x.function, x.arguments, x.condition) == ("variable", "x", None, [], None)
value = E.condition_value(b)
assert (value.kind, value.variable, value.condition) == ("condition", None, b)
call = E.call("f", ["x", b, E.call("g", [])])
assert (call.kind, call.function, call.condition) == ("call", "f", None)
assert call.arguments == [x, value, E.call("g", [])]
condition = C.comparison(call, Op.Equal, 2)
assert (condition.kind, condition.expression, condition.variable) == ("comparison", call, None)
assert condition.level == 2 and condition.children == []
# The comparison of a condition is a simpler condition.
assert C.comparison(b, Op.Equal, 1) == b
assert C.comparison(b, Op.Equal, 0) == C.not_condition(b)
fails(io.ModelError, E.variable_level, "")
fails(io.ModelError, C.comparison, "", Op.Equal, 1)
fails(TypeError, C.comparison, 1, Op.Equal, 1)

function = io.UpdateFunction.from_expression("x", 2)
assert [term.level for term in function.terms] == [2, 1]
assert function.selects_at_least(2) == C.comparison("x", Op.GreaterOrEqual, 2)
fails(io.ModelError, io.UpdateFunction.from_expression, "x", 101)
"##);
}

#[test]
fn unknown_functions_become_symbols() {
    run(r##"
model = io.LogicalModel()
x = io.Variable("x")
x.set_max_level(2)
model.add_variable(x)
model.add_variable(io.Variable("a"))
model.add_regulation(io.Regulation("a", "x").with_sign(io.Sign.Positive))
encoded = model.boolean_encoding()
model.turn_unknown_functions_into_symbols()
f = io.FunctionSymbol("f_x", [1], 2)
assert model.functions == [f, io.FunctionSymbol.boolean("f_a", 0)]
assert (f.argument_levels, f.max_level, f.arity) == ([1], 2, 1)
assert repr(f) == 'FunctionSymbol("f_x", [1], 2)'
call = io.LevelExpression.call("f_x", ["a"])
assert model.find_variable("x").update_function == io.UpdateFunction.from_expression(call, 2)
assert encoded == model.boolean_encoding()
assert [function.name for function in encoded.functions] == ["f_x_b1", "f_x_b2", "f_a"]
from_a = [it for it in encoded.regulations if it.source == "a"]
assert [(it.target, it.sign) for it in from_a] == [("x_b1", io.Sign.Positive), ("x_b2", io.Sign.Positive)]
"##);
}

#[test]
fn annotations() {
    run(r##"
link = io.Annotation("is", "https://identifiers.org/uniprot:P1")
place = io.Property(["layout", "x"], "10")
assert (link.qualifier, link.resource) == ("is", "https://identifiers.org/uniprot:P1")
assert (place.path, place.value) == (["layout", "x"], "10")
everything = io.Annotations(links=[link], notes=["N"], properties=[place])
assert (everything.links, everything.notes, everything.properties) == ([link], ["N"], [place])
assert io.Annotations().is_empty and not everything.is_empty

model = io.LogicalModel()
model.add_variable(io.Variable("a"))
model.add_regulation(io.Regulation("a", "a"))
model.add_function(io.FunctionSymbol.boolean("f", 0))
model.set_annotations(everything)
model.set_variable_annotations("a", everything)
model.set_regulation_annotations("a", "a", everything)
model.set_function_annotations("f", everything)
for part in [model, model.variables[0], model.regulations[0], model.functions[0]]:
    assert part.annotations == everything
fails(io.ModelError, model.set_regulation_annotations, "a", "b", everything)
fails(io.ModelError, model.set_function_annotations, "g", everything)

variable = io.Variable("a")
variable.set_annotations(everything)
assert variable == model.variables[0]
assert io.Regulation("a", "a").with_annotations(everything) == model.regulations[0]
assert io.FunctionSymbol.boolean("f", 0).with_annotations(everything) == model.functions[0]
"##);
}

#[test]
fn name_and_history() {
    run(r##"
person = io.Person(family="Doe", given="Jane", organization="Org", email="jane@example.org")
assert (person.family, person.given) == ("Doe", "Jane")
assert (person.organization, person.email) == ("Org", "jane@example.org")
history = io.ModelHistory(creators=[person], contributors=[io.Person()], created="2020",
    modified="2021")
assert history.creators == [person] and history.contributors[0].family is None
assert (history.created, history.modified) == ("2020", "2021")
assert io.ModelHistory().is_empty and not history.is_empty
model = io.LogicalModel()
assert model.name is None and model.history.is_empty
model.set_history(history)
model.set_name("My model")
assert (model.name, model.history) == ("My model", history)
model.add_variable(io.Variable("a"))
again = io.sbml_to_logical(io.sbml_from_logical(model).value).value
assert (again.name, again.history) == ("My model", history)
"##);
}

#[test]
fn validation() {
    run(r##"
model = io.LogicalModel()
model.add_variable(io.Variable("a"))
unknown = io.Condition.comparison("b", io.ComparisonOperator.Equal, 1)
model.set_update_function("a", io.UpdateFunction.boolean(unknown))
[issue] = model.validate()
assert issue.severity == io.Severity.Error and issue.variable == "a"
assert issue.code.startswith("unknown-variable") and "`b`" in issue.message
assert str(issue) == issue.message

# Without enough steps, the analysis cannot decide anything.
C, Op = io.Condition, io.ComparisonOperator
terms = [io.Term(level, C.comparison("a", Op.Equal, 1)) for level in [0, 1]]
model.set_update_function("a", io.UpdateFunction(terms, 0))
[conflict, unused] = sorted(model.validate(), key=lambda it: it.code)
assert (conflict.code, unused.code) == ("conflicting-terms", "unreachable-term")
[issue] = model.validate(max_steps=0)
assert (issue.code, issue.severity) == ("analysis-too-large", io.Severity.Warning)
model.make_terms_disjoint(max_steps=0)
assert len(model.variables[0].update_function.terms) == 2
model.make_terms_disjoint()
assert len(model.variables[0].update_function.terms) == 1

# This depends on the uninterpreted functions.
for name in ["f", "g"]:
    model.add_function(io.FunctionSymbol.boolean(name, 0))
terms = [io.Term(level, C.comparison(io.LevelExpression.call(name, []), Op.Equal, 1))
    for level, name in enumerate(["f", "g"])]
model.set_update_function("a", io.UpdateFunction(terms, 0))
[issue] = model.validate()
assert (issue.code, issue.severity) == ("not-decidable", io.Severity.Info)
"##);
}

#[test]
fn uninterpreted_functions() {
    run(r##"
model = io.aeon_to_logical(io.AeonModel.parse("b -> a\n$a: f(b, g)\n").value).value
f, g = io.FunctionSymbol.boolean("f", 2), io.FunctionSymbol.boolean("g", 0)
assert model.functions == [f, g] and model.validate() == []
assert (f.name, f.arity) == ("f", 2) and repr(f) == 'FunctionSymbol("f", [1, 1], 1)'
assert not any(it.is_fully_specified for it in model.variables)
assert model.find_function("g") == g and model.find_function("h") is None
assert model.remove_function("f") == f
fails(io.ModelError, model.remove_function, "f")
fails(io.ModelError, model.add_function, g)
fails(io.ModelError, io.FunctionSymbol.boolean, "", 0)
fails(io.ModelError, io.FunctionSymbol, "f", [101], 1)
assert [issue.code for issue in model.validate()] == ["unknown-function"]
model.add_function(io.FunctionSymbol.boolean("f", 1))
assert [issue.code for issue in model.validate()] == ["wrong-argument-count"]
"##);
}

/// Extreme levels are either accepted or rejected, but they never cause a panic.
#[test]
fn extreme_levels() {
    run(r##"
C, Op = io.Condition, io.ComparisonOperator
highest = 2**32 - 1
fails(OverflowError, io.Term, highest + 1, C.true_condition())
fails(OverflowError, io.Term, -1, C.true_condition())
fails(io.ModelError, io.Variable("a").set_max_level, highest)
operators = [Op.Less, Op.LessOrEqual, Op.Equal, Op.GreaterOrEqual, Op.Greater]
for operator in operators:
    for level in [0, 1, 2, highest]:
        for max_level in [0, 1, 2, 100]:
            model = io.LogicalModel()
            variable = io.Variable("a")
            variable.set_max_level(max_level)
            condition = C.comparison("a", operator, level)
            variable.set_update_function(io.UpdateFunction([io.Term(0, condition)], max_level))
            model.add_variable(variable)
            model.validate()
            model.make_terms_disjoint()
            options = io.ConversionOptions().with_dynamics(io.Dynamics.Change)
            model.boolean_encoding()
            for convert in [io.aeon_from_logical, io.bnet_from_logical, io.booleannet_from_logical,
                    io.maboss_from_logical, io.bma_from_logical]:
                try:
                    convert(model, options)
                except io.ConversionError:
                    pass
"##);
}
