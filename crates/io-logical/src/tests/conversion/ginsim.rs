use super::super::random::Random;
use super::super::{at_least, equal, find, function, model, name};
use super::{
    add_regulation, assert_same_behavior, check_level_expressions, check_multi_valued_errors,
    codes, deepest_function, deepest_mixed_function, permissive, reasons, report,
};
use crate::ginsim::{from_logical, to_logical};
use crate::{
    Annotation, Condition, ConversionOptions, Essentiality, Level, LogicalModel, Person, Property,
    Regulation, Sign,
};
use biodivine_lib_io_ginsim::GinsimModel;

/// Reads a file with these elements in the graph.
fn parse(elements: &str) -> GinsimModel {
    let file = format!(
        r#"<gxl><graph class="regulatory" id="default_name" nodeorder="">{elements}</graph></gxl>"#
    );
    file.parse().unwrap_or_else(|error| panic!("{error}"))
}

fn read(file: &GinsimModel) -> LogicalModel {
    to_logical(file).expect("it can be converted").into_value()
}

fn write(model: &LogicalModel) -> GinsimModel {
    let written = from_logical(model, &ConversionOptions::default());
    written.expect("it can be converted").into_value()
}

/// The edges with their first and last level and their sign.
fn edges(model: &GinsimModel) -> Vec<String> {
    let level = |level: Option<u32>| level.map_or("-".to_owned(), |it| it.to_string());
    let edges = model.edges().iter().map(|it| {
        let [first, last] = [it.min_level(), it.max_level()].map(level);
        format!(
            "{} {first} {last} {:?}",
            it.id().unwrap(),
            it.sign().unwrap()
        )
    });
    edges.collect()
}

/// The levels and expressions of a variable.
fn expressions(model: &GinsimModel, variable: &str) -> Vec<String> {
    let terms = model.find_variable(variable).unwrap().expression_terms();
    let terms = terms.map(|it| format!("{}: {}", it.level(), it.expressions().join("; ")));
    terms.collect()
}

#[test]
fn a_model_is_the_same_after_writing_and_reading() {
    for seed in 0..500 {
        let original = Random::new(seed).model_without_calls();
        let written = write(&original);
        let again: GinsimModel = written.to_string().parse().unwrap();
        assert_eq!(again, written);
        let again = to_logical(&again).unwrap();
        assert_same_behavior(&original, again.value());
        // All edges that the functions need exist.
        let written = from_logical(again.value(), &ConversionOptions::default()).unwrap();
        assert!(!codes(written.report()).contains(&"regulations-added"));
        assert_eq!(edges(written.value()), edges(&write(again.value())));
    }
}

#[test]
fn update_functions_are_read() {
    let file = parse(
        r#"<node id="a" maxvalue="2" input="true"/>
        <node id="b" maxvalue="1">
            <value val="1"><exp str="a:1 | b"/><exp str="!a:2"/></value>
            <value val="3"><exp str="a &amp; !b"/></value>
        </node>
        <node id="c" maxvalue="2" basevalue="1"><parameter idActiveInteractions="b:c" val="2"/></node>
        <node id="d" maxvalue="1"/>
        <node id="e" maxvalue="1"/>
        <edge id="a:b:1" from="a" to="b" minvalue="1" maxvalue="1" sign="positive"/>
        <edge id="a:b:2" from="a" to="b" minvalue="2" sign="negative"/>
        <edge id="b:b" from="b" to="b" sign="dual"/>
        <edge id="b:c" from="b" to="c"/>
        <edge id="b:e" from="b" to="e"/>"#,
    );
    assert_eq!(
        report(to_logical(&file)),
        [
            "`b`: the variable uses the level 3, so its maximum level is 3 instead of 1 \
             [maximum-level-raised]",
            "`d`: the variable has no update function, so GINsim keeps it at the level 0 \
             [missing-update-function]",
            "`e`: the variable has no update function, so GINsim keeps it at the level 0 \
             [missing-update-function]",
            "`b`: several regulations by `a` are one regulation [regulations-merged]",
        ]
    );
    let model = read(&file);
    let functions: Vec<_> = model
        .variables()
        .iter()
        .map(|it| it.update_function())
        .collect();
    let b = function(
        &[
            (3, Condition::and([at_least("a", 1), !at_least("b", 1)])),
            (
                1,
                Condition::or([equal("a", 1), at_least("b", 1), !at_least("a", 2)]),
            ),
        ],
        0,
    );
    assert!(find(&model, "a").is_input());
    assert_eq!(functions[1], Some(&b));
    // Without regulators, the variable is a constant. Otherwise, its function is missing.
    assert_eq!(functions[3], Some(&function(&[], 0)));
    assert_eq!(functions[4], None);
    let regulations = model
        .regulations()
        .iter()
        .map(|it| (it.source().as_str(), it.target().as_str(), it.sign()));
    assert_eq!(
        regulations.collect::<Vec<_>>(),
        [
            ("a", "b", Sign::Dual),
            ("b", "b", Sign::Dual),
            ("b", "c", Sign::Unrestricted),
            ("b", "e", Sign::Unrestricted),
        ]
    );
    // The constant does not become an input.
    assert!(!write(&model).find_variable("d").unwrap().is_input());
}

#[test]
fn double_negations_are_not_written() {
    let mut original = model(&[
        ("a", 1, None),
        ("b", 1, Some(function(&[(1, !equal("a", 0))], 0))),
    ]);
    original.turn_unknown_constants_into_inputs();
    let text = write(&original).to_string();
    assert!(text.contains(r#"<exp str="a"/>"#), "{text}");
}

#[test]
fn problems_of_a_file_are_errors() {
    let file = parse(
        r#"<node id="a" maxvalue="101"/>
        <node id="b" maxvalue="1"><value val="1"><exp str="a &amp;"/></value></node>
        <node id="c" maxvalue="1"><value val="1"><exp str="x"/></value></node>"#,
    );
    let error = to_logical(&file).unwrap_err();
    let expected = [
        "missing-update-function",
        "too-many-levels",
        "invalid-function",
        "invalid-function",
    ];
    assert_eq!(codes(error.reasons()), expected[1..]);
    assert_eq!(error.reasons()[1].variable(), Some(&name("b")));
}

#[test]
fn losses_of_reading_are_reported() {
    let file = r#"<gxl xmlns:xlink="http://www.w3.org/1999/xlink"><graph class="regulatory" id="mine" nodeorder="" own="1">
        <node id="i" maxvalue="1" input="true"><value val="1"><exp str="a"/></value></node>
        <node id="a" name="Gene" maxvalue="2" own="1">
            <value val="1"><exp str="i"/></value>
            <annotation><linklist><link xlink:href="pubmed:1"/></linklist><comment>note</comment></annotation>
            <nodevisualsetting><point x="1" y="2"/></nodevisualsetting>
        </node>
        <edge id="a:i" from="a" to="i"><annotation><comment>input</comment></annotation></edge>
        <edge id="i:a" from="i" to="a" minvalue="5"/>
        <edge id="a:a" from="a" to="a" minvalue="1" maxvalue="1" effects="1:positive 2:negative">
            <annotation><comment>edge</comment></annotation>
            <edgevisualsetting/>
        </edge>
        <own/>
        </graph></gxl>"#;
    let model: GinsimModel = file.parse().unwrap();
    assert_eq!(
        report(to_logical(&model)),
        [
            "1 update function is not included [input-functions-dropped]",
            "1 regulation is not included [regulations-dropped]",
            "`a`: several regulations by `a` are one regulation [regulations-merged]",
            "`a`: the edges from `i` begin at other levels than the ones that the update function \
             uses, so these levels are not included [thresholds-dropped]",
            "`a`: the edges from `a` begin at other levels than the ones that the update function \
             uses, so these levels are not included [thresholds-dropped]",
            "2 layout settings are not included [layout-dropped]",
            "3 other elements are not included [unknown-content-dropped]",
        ]
    );
    let model = read(&model);
    let a = &model.variables()[1];
    assert_eq!(a.display_name(), Some("Gene"));
    assert_eq!(a.annotations().links, [Annotation::new("link", "pubmed:1")]);
    assert_eq!(a.annotations().notes, ["note"]);
    assert_eq!(model.regulations()[1].annotations().notes, ["edge"]);
    let id = Property::new(["id"], "mine");
    assert_eq!(model.annotations().properties, [id]);
    assert_eq!(write(&model).id(), Some("mine"));
    let regulations = model.regulations().iter();
    let signs: Vec<_> = regulations.map(Regulation::sign).collect();
    assert_eq!(signs, [Sign::Unrestricted, Sign::Dual]);
}

#[test]
fn one_initial_state_is_kept() {
    let mut original = model(&[
        ("i", 1, None),
        ("a", 2, Some(function(&[(1, Condition::True)], 0))),
        ("b", 1, None),
    ]);
    original.turn_unknown_constants_into_inputs();
    original.variables[0]
        .set_initial_level(Some(Level::ONE))
        .unwrap();
    original.variables[1]
        .set_initial_level(Some(Level::new(2)))
        .unwrap();
    let written = write(&original);
    assert_eq!(written.initial_states().count(), 1);
    assert_eq!(written.initial_input_states().count(), 1);
    let again = to_logical(&written).unwrap();
    assert_eq!(again.report(), []);
    assert_eq!(again.value(), &original);

    let state = |name, levels: &[(&str, &[u32])]| {
        let levels = levels
            .iter()
            .map(|(variable, levels)| (*variable, levels.to_vec()));
        biodivine_lib_io_ginsim::InitialState::new(name, levels).unwrap()
    };
    let mut several = written.clone();
    let states = [state("x", &[("a", &[0])]), state("y", &[("a", &[1])])];
    several.set_initial_states(states).unwrap();
    several
        .set_initial_input_states([state("z", &[("i", &[0, 1]), ("b", &[7])])])
        .unwrap();
    assert_eq!(
        report(to_logical(&several)),
        [
            "2 initial states are not included [initial-states-dropped]",
            "2 initial levels are not included [initial-levels-dropped]",
            "1 initial state name is not included [initial-state-names-dropped]",
        ]
    );
}

/// The model with the variables `a` (up to 3) and `b` with the given function.
fn regulated(terms: &[(u32, Condition)], default: u32) -> LogicalModel {
    let mut model = model(&[("a", 3, None), ("b", 3, Some(function(terms, default)))]);
    model.turn_unknown_constants_into_inputs();
    model
}

#[test]
fn conditions_get_the_edges_that_they_need() {
    let written = |condition: Condition| {
        let model = regulated(&[(1, condition)], 0);
        let written = write(&model);
        let mut result = edges(&written);
        result.extend(expressions(&written, "b"));
        assert_same_behavior(&model, &read(&written));
        result
    };
    assert_eq!(written(at_least("a", 1)), ["a:b - - Unknown", "1: a"]);
    assert_eq!(written(at_least("a", 2)), ["a:b 2 - Unknown", "1: a"]);
    assert_eq!(written(!at_least("a", 2)), ["a:b 2 - Unknown", "1: !a"]);
    assert_eq!(
        written(equal("a", 1)),
        ["a:b:1 1 1 Unknown", "a:b:2 2 - Unknown", "1: a:1"]
    );
    assert_eq!(written(equal("a", 3)), ["a:b 3 - Unknown", "1: a"]);
    assert_eq!(written(equal("a", 0)), ["a:b - - Unknown", "1: !a"]);
    assert_eq!(
        written(Condition::or([equal("a", 1), at_least("a", 3)])),
        [
            "a:b:1 1 1 Unknown",
            "a:b:2 2 2 Unknown",
            "a:b:3 3 - Unknown",
            "1: a:1 | a:3"
        ]
    );
}

#[test]
fn edges_have_the_sign_of_the_regulation() {
    let convert = |condition: Condition, sign| {
        let mut model = regulated(&[(1, condition)], 0);
        let mut regulation = Regulation::new(name("a"), name("b")).with_sign(sign);
        regulation.annotations_mut().notes.push("note".to_owned());
        model.add_regulation(regulation).unwrap();
        // Some of the functions also depend on `b`.
        add_regulation(&mut model, "b", "b");
        let written = from_logical(&model, &ConversionOptions::default()).unwrap();
        assert_eq!(written.report(), []);
        let again = to_logical(written.value()).unwrap();
        assert_eq!(again.value().regulations(), model.regulations());
        assert!(!codes(again.report()).contains(&"thresholds-dropped"));
        let mut edges = edges(written.value());
        assert_eq!(edges.pop().unwrap(), "b:b - - Unknown");
        edges.join(", ")
    };
    let positive = Sign::Positive;
    assert_eq!(convert(at_least("a", 1), positive), "a:b - - Positive");
    assert_eq!(convert(at_least("a", 2), positive), "a:b 2 - Positive");
    assert_eq!(convert(at_least("b", 1), positive), "a:b - - Positive");
    // The signs of the edges follow from the function.
    assert_eq!(
        convert(equal("a", 1), Sign::Dual),
        "a:b:1 1 1 Positive, a:b:2 2 - Negative"
    );
    let depends = Condition::and([equal("a", 1), at_least("b", 1)]);
    let other = Condition::and([!at_least("a", 1), !at_least("b", 1)]);
    assert_eq!(
        convert(Condition::or([depends, other]), Sign::Dual),
        "a:b:1 1 1 Dual, a:b:2 2 - Negative"
    );
    assert_eq!(
        convert(equal("a", 1), Sign::Unrestricted),
        "a:b:1 1 1 Unknown, a:b:2 2 - Unknown"
    );
    // This regulation does not agree with the function.
    let increasing = [equal("a", 1), at_least("a", 2)];
    assert_eq!(
        convert(Condition::or(increasing), Sign::Dual),
        "a:b:1 1 1 Dual, a:b:2 2 - Dual"
    );
}

#[test]
fn regulations_without_an_effect_get_an_edge() {
    let mut model = model(&[
        ("a", 1, None),
        ("b", 1, Some(function(&[(1, !at_least("a", 2))], 0))),
    ]);
    add_regulation(&mut model, "a", "b");
    let written = from_logical(&model, &permissive()).unwrap();
    assert_eq!(edges(written.value()), ["a:b - - Unknown"]);
    let again = to_logical(written.value()).unwrap();
    assert_eq!(again.value().regulations(), model.regulations());
    assert!(!codes(again.report()).contains(&"thresholds-dropped"));
}

#[test]
fn the_default_identifier_is_not_a_property() {
    let mut model = model(&[]);
    let id = Property::new(["id"], "default_name");
    model.annotations_mut().properties.push(id);
    let expected = "1 annotation is not included [annotations-dropped]";
    assert_eq!(report(from_logical(&model, &permissive())), [expected]);
}

#[test]
fn different_initial_levels_of_a_variable_are_reported() {
    let state = |level: u32| {
        [biodivine_lib_io_ginsim::InitialState::new("", [("a", vec![level])]).unwrap()]
    };
    let read = |level: u32| {
        let mut file = parse(r#"<node id="a" maxvalue="1" input="true"/>"#);
        file.set_initial_states(state(0)).unwrap();
        file.set_initial_input_states(state(level)).unwrap();
        let converted = to_logical(&file).unwrap();
        let initial = converted.value().variables()[0].initial_level();
        assert_eq!(initial, Some(Level::new(level)));
        report(Ok(converted))
    };
    assert!(read(0).is_empty());
    let expected = "1 initial level is not included [initial-levels-dropped]";
    assert_eq!(read(1), [expected]);
}

#[test]
fn functions_are_changed_for_the_format() {
    let written = |terms: &[(u32, Condition)], default| {
        let model = regulated(terms, default);
        let written = write(&model);
        assert_same_behavior(&model, &read(&written));
        let base = written.find_variable("b").unwrap().base_level();
        (expressions(&written, "b"), base)
    };
    let (a, b) = (at_least("a", 1), at_least("b", 1));
    assert_eq!(
        written(&[(1, a.clone()), (2, b.clone())], 3).0,
        ["3: !a & !b", "2: b & !a", "1: a"]
    );
    // A term that never holds comes before the constant.
    let never = Condition::and([a.clone(), !a.clone()]);
    assert_eq!(written(&[(1, never)], 2), (vec![], Some(2)));
    assert_eq!(written(&[], 0), (vec![], Some(0)));
    assert_eq!(written(&[], 2), (vec![], Some(2)));
    let mut constant = regulated(&[], 2);
    add_regulation(&mut constant, "a", "b");
    assert_eq!(expressions(&write(&constant), "b"), ["2: a | !a"]);
    assert_same_behavior(&constant, &read(&write(&constant)));
}

#[test]
fn large_functions_with_calls_are_errors() {
    let calls = Condition::Or(vec![crate::tests::call("f", &[]); 2000]);
    let original = model(&[("a", 1, Some(crate::UpdateFunction::boolean(calls)))]);
    let error = from_logical(&original, &ConversionOptions::default()).unwrap_err();
    assert_eq!(error.reasons()[0].code(), "function-not-expressible");
}

#[test]
fn large_functions_are_written_as_parameters() {
    let names = ["a", "b", "c", "d"];
    let mut variables = names.map(|name| (name, 2, None)).to_vec();
    // The function counts the variables with the level 1, and the parts are listed many times.
    let part = |index: usize| {
        let parts = names.iter().enumerate();
        Condition::and(parts.map(|(position, name)| match (index >> position) % 2 {
            0 => !equal(name, 1),
            _ => equal(name, 1),
        }))
    };
    let repeated = |ones: u32| {
        let indices = (0..240usize).filter(|it| (it % 16).count_ones() == ones);
        Condition::or(indices.map(part))
    };
    variables.push((
        "x",
        3,
        Some(function(&[(3, repeated(3)), (2, repeated(2))], 1)),
    ));
    let mut original = model(&variables);
    original.turn_unknown_constants_into_inputs();
    let written = write(&original);
    let x = written.find_variable("x").unwrap();
    assert_eq!(x.expression_terms().count(), 0);
    assert_eq!(x.parameters().count(), 80);
    assert_eq!(x.base_level(), Some(1));
    assert_same_behavior(&original, &read(&written));
}

#[test]
fn inputs_have_no_edges() {
    let mut original = regulated(&[(1, at_least("a", 1))], 0);
    add_regulation(&mut original, "a", "a");
    let written = from_logical(&original, &ConversionOptions::default()).unwrap();
    assert_eq!(codes(written.report()), ["regulations-added"]);
    assert!(written.value().find_variable("a").unwrap().is_input());
    assert_eq!(edges(written.value()), ["a:b - - Unknown"]);

    // The format could not express this regulation of an input.
    add_regulation(&mut original, "b", "a");
    let written = write(&original);
    assert!(!written.find_variable("a").unwrap().is_input());
    assert_same_behavior(&original, &read(&written));

    let unknown = model(&[("a", 1, None)]);
    let written = from_logical(&unknown, &ConversionOptions::default()).unwrap();
    assert_eq!(codes(written.report()), ["unknown-constant-as-input"]);
    assert!(read(written.value()).variables()[0].is_input());
}

#[test]
fn losses_of_writing_are_reported() {
    let mut original = model(&[
        ("a", 1, Some(function(&[(1, at_least("a", 1))], 0))),
        ("b", 1, None),
    ]);
    let regulation = Regulation::new(name("a"), name("b"));
    let mut itself = Regulation::new(name("a"), name("a"));
    itself.annotations_mut().notes.push("lost".to_owned());
    original.regulations = vec![
        itself,
        regulation.with_essentiality(Essentiality::Essential),
    ];
    let variable = &mut original.variables[0];
    variable.set_display_name(Some("\u{1}".to_owned()));
    let annotations = variable.annotations_mut();
    annotations.links = ["x", "\u{1}"].map(|it| Annotation::new("is", it)).to_vec();
    annotations.notes = vec!["one".to_owned(), "two".to_owned()];
    let annotations = original.annotations_mut();
    annotations.links = vec![Annotation::new("link", "y")];
    annotations.notes = vec!["\u{1}".to_owned()];
    let properties = [("id", "a b"), ("key", "value")];
    annotations.properties = properties
        .map(|(key, value)| Property::new([key], value))
        .to_vec();
    original.set_name(Some("Name".to_owned()));
    original.history_mut().creators = vec![Person::default()];
    original.history_mut().created = Some("2020".to_owned());
    let written = from_logical(&original, &ConversionOptions::default());
    assert_eq!(
        report(written),
        [
            "1 annotation is not included [annotations-dropped]",
            "`b`: the variable has no update function, so GINsim keeps it at the level 0 \
             [missing-update-function]",
            "the name of the model is not included: `Name` [model-name-dropped]",
            "2 history items are not included [history-dropped]",
            "1 essentiality statement is not included [essentiality-dropped]",
            "4 annotations are not included [annotations-dropped]",
            "1 display name is not included [display-names-dropped]",
            "1 qualifier is not included [qualifiers-dropped]",
            "2 notes are merged into comments [notes-merged]",
        ]
    );
    let again = read(&write(&original));
    assert_eq!(again.variables()[0].annotations().notes, ["one\n\ntwo"]);
    assert_eq!(again.annotations().links, [Annotation::new("link", "y")]);
}

#[test]
fn names_are_changed_only_with_permission() {
    let original = model(&[("NF-kB", 1, None), ("a b", 1, None)]);
    let expected = "`a b`: the format does not allow this name [invalid-name]";
    assert_eq!(
        reasons(from_logical(&original, &ConversionOptions::default())),
        [expected]
    );
    let written = from_logical(&original, &permissive()).unwrap();
    let model = read(written.value());
    let names = model
        .variables()
        .iter()
        .map(|it| (it.name().as_str(), it.display_name()));
    assert_eq!(
        names.collect::<Vec<_>>(),
        [("NF-kB", None), ("a_b", Some("a b"))]
    );
    check_multi_valued_errors(from_logical);
}

#[test]
fn the_deepest_function_is_converted() {
    for expression in [deepest_function("!", ""), deepest_mixed_function()] {
        let expression = expression.replace('&', "&amp;");
        let model = read(&parse(&format!(
            r#"<node id="a" maxvalue="1"><value val="1"><exp str="{expression}"/></value></node>
            <edge id="a:a" from="a" to="a"/>"#
        )));
        assert_eq!(read(&write(&model)), model);
    }
}

#[test]
fn levels_of_functions_and_conditions_are_written_if_possible() {
    check_level_expressions(from_logical);
}
