use super::super::random::Random;
use super::super::{at_least, equal, function, model, name};
use super::{
    add_regulation, assert_same_behavior, check_level_expressions, check_multi_valued_errors,
    deepest_function, deepest_mixed_function, permissive, reasons, report,
};
use crate::tabular_qual::{from_logical, to_logical};
use crate::{
    Annotation, Annotations, Condition, ConversionOptions, Essentiality, Level, LogicalModel,
    ModelHistory, Person, Property, Regulation, Sign,
};
use biodivine_lib_io_tabular_qual::TabularQualModel;

/// Reads the sheets *Species* and *Transitions* without their header.
fn parse(species: &str, transitions: &str) -> TabularQualModel {
    parse_sheets(&[
        (
            "Species.csv",
            &format!("Species_ID,Name,MaxLevel\n{species}"),
        ),
        (
            "Transitions.csv",
            &format!("Target,Level,Rule\n{transitions}"),
        ),
    ])
}

fn parse_sheets(files: &[(&str, &str)]) -> TabularQualModel {
    let model = TabularQualModel::read_parts(files.iter().copied());
    model.unwrap_or_else(|error| panic!("{error}")).into_value()
}

/// Writes the files of the model and reads them again.
fn reread(file: &TabularQualModel) -> TabularQualModel {
    let again = TabularQualModel::read_parts(file.write_parts());
    again.unwrap_or_else(|error| panic!("{error}")).into_value()
}

fn read(file: &TabularQualModel) -> LogicalModel {
    to_logical(file).expect("it can be converted").into_value()
}

fn write(model: &LogicalModel) -> TabularQualModel {
    let written = from_logical(model, &ConversionOptions::default());
    written.expect("it can be converted").into_value()
}

/// The targets, levels and rules of the transitions.
fn rules(model: &TabularQualModel) -> Vec<String> {
    let dialect = biodivine_lib_io_tabular_qual::dialect();
    let rules = model.transitions().iter().map(|it| {
        let rule = dialect.print_expression(it.rule());
        format!("{} {} {rule}", it.target(), it.level())
    });
    rules.collect()
}

#[test]
fn a_model_is_the_same_after_writing_and_reading() {
    for seed in 0..500 {
        let original = Random::new(seed).model_without_calls();
        let written = write(&original);
        let again = reread(&written);
        assert_eq!(again, written);
        assert_same_behavior(&original, &read(&again));
    }
}

#[test]
fn rules_are_translated() {
    let file = parse(
        "a,A,2\nb,,\n,x y,1\n",
        "a,1,\"b & \"\"x y\"\"\"\na,2,a:2 | b = 0 | a != 1\nb,1,!(a >= 2) & a <= 1 & a > 0 & a < 2\n\
         x y,1,3\n",
    );
    let conversion = to_logical(&file).unwrap();
    assert_eq!(conversion.report(), []);
    let model = conversion.into_value();
    let compare = |operator, level| Condition::comparison(name("a"), operator, Level::new(level));
    let high = Condition::or([at_least("a", 2), equal("b", 0), !equal("a", 1)]);
    let low = Condition::and([at_least("b", 1), at_least("x y", 1)]);
    let b = Condition::and([
        !at_least("a", 2),
        compare(crate::ComparisonOperator::LessOrEqual, 1),
        compare(crate::ComparisonOperator::Greater, 0),
        compare(crate::ComparisonOperator::Less, 2),
    ]);
    let functions: Vec<_> = model
        .variables()
        .iter()
        .map(|it| it.update_function())
        .collect();
    let expected = [
        function(&[(2, high), (1, low)], 0),
        function(&[(1, b)], 0),
        function(&[(1, Condition::True)], 0),
    ];
    assert_eq!(functions, expected.iter().map(Some).collect::<Vec<_>>());
    assert_eq!(model.variables()[0].display_name(), Some("A"));

    // The official parser reads `!a >= 2` in a different way.
    assert_eq!(
        rules(&write(&{
            let mut model = model.clone();
            model.variables.truncate(2);
            let function = function(&[(1, at_least("a", 2))], 0);
            model.variables[0]
                .set_update_function(Some(function))
                .unwrap();
            model
        })),
        ["a 1 a >= 2", "b 1 a < 2 & a <= 1 & a > 0 & a < 2"]
    );
}

#[test]
fn exclusive_or_is_replaced() {
    let species = "a,,\nb,,\n";
    let file = parse(species, "a,1,a ^ b\n");
    let expected = parse(species, "a,1,(a & !b) | (!a & b)\n");
    assert_eq!(read(&file), read(&expected));
    let entry = "`a`: `and`, `or` and `not` replace the other operators [operators-replaced]";
    assert_eq!(report(to_logical(&file)), [entry]);

    let long = vec!["a"; 40].join(" ^ ");
    let file = parse(species, &format!("a,1,{long}\n"));
    assert_eq!(
        to_logical(&file).unwrap_err().reasons()[0].code(),
        "function-too-large"
    );
}

#[test]
fn species_can_have_only_a_name() {
    // The id `A_2` is used by another species, and the first `A` is the one that rules mean.
    let file = parse(",A,1\n,A,1\nA_2,,1\n", "A,1,A_1 & A_2\n");
    let model = read(&file);
    let names = model
        .variables()
        .iter()
        .map(|it| (it.name().as_str(), it.display_name()));
    assert_eq!(
        names.collect::<Vec<_>>(),
        [("A", None), ("A_3", Some("A")), ("A_2", None)]
    );
    let expected = function(
        &[(1, Condition::and([at_least("A_3", 1), at_least("A_2", 1)]))],
        0,
    );
    assert_eq!(model.variables()[0].update_function(), Some(&expected));
    let entry = "`A_3`: the name `A` is already used by another species [renamed]";
    assert_eq!(report(to_logical(&file)), [entry]);
}

#[test]
fn levels_above_the_maximum_raise_it() {
    let species = "Species_ID,MaxLevel,InitialLevel\na,1,\nb,1,3\n";
    let transitions = "Target,Level,Rule\na,2,b\n";
    let sheets = [("Species.csv", species), ("Transitions.csv", transitions)];
    let file = parse_sheets(&sheets);
    assert_eq!(
        report(to_logical(&file)),
        [
            "`a`: the variable uses the level 2, so its maximum level is 2 instead of 1 \
             [maximum-level-raised]",
            "`b`: the variable uses the level 3, so its maximum level is 3 instead of 1 \
             [maximum-level-raised]",
        ]
    );
    assert_eq!(
        read(&file).variables()[1].initial_level(),
        Some(Level::new(3))
    );
    let file = parse("a,,1\n", "a,101,a\n");
    assert_eq!(
        to_logical(&file).unwrap_err().reasons()[0].code(),
        "too-many-levels"
    );
}

#[test]
fn functions_are_changed_for_the_format() {
    let written = |terms: &[(u32, Condition)], default| {
        let function = function(terms, default);
        rules(&write(&model(&[("a", 3, Some(function)), ("b", 1, None)])))
    };
    let (a, b) = (at_least("a", 2), at_least("b", 1));
    // Terms that are already in the right order do not change, even when they overlap.
    assert_eq!(
        written(&[(2, a.clone()), (2, b.clone()), (1, b.clone())], 0),
        ["a 2 a >= 2", "a 2 b", "a 1 b"]
    );
    assert_eq!(
        written(&[(1, a.clone()), (2, b.clone())], 0),
        ["a 2 b & a < 2", "a 1 a >= 2"]
    );
    assert_eq!(written(&[(3, a.clone())], 1), ["a 3 a >= 2", "a 1 TRUE"]);
    assert_eq!(written(&[(0, a.clone())], 3), ["a 3 a < 2"]);
    assert_eq!(written(&[], 0), ["a 0 FALSE"]);
    assert_eq!(written(&[(2, at_least("a", 4))], 0), ["a 0 FALSE"]);
    assert_eq!(written(&[(1, at_least("a", 0)), (3, b)], 0), ["a 1 TRUE"]);
    // The official converter uses the number in the rule as the level.
    assert_eq!(written(&[], 3), ["a 3 3"]);
    let double = Condition::Not(Box::new(Condition::Not(Box::new(equal("a", 1)))));
    assert_eq!(
        written(&[(1, !equal("a", 1)), (1, double)], 0),
        ["a 1 a != 1", "a 1 a = 1"]
    );
}

/// A model with all annotations that the format has.
fn annotated() -> LogicalModel {
    let mut model = model(&[("a", 1, None), ("b", 2, None)]);
    let link = |(qualifier, resource)| Annotation::new(qualifier, resource);
    let variable = &mut model.variables[0];
    let identity = variable.identity();
    variable.set_update_function(Some(identity)).unwrap();
    variable.set_display_name(Some("Gene, A".to_owned()));
    variable.set_initial_level(Some(Level::ONE)).unwrap();
    variable.annotations_mut().links = [("is", "x:1"), ("is", "x:2"), ("own", "y")]
        .map(link)
        .to_vec();
    variable.annotations_mut().notes = vec!["one".to_owned(), "two".to_owned()];
    let person = |parts: [&str; 4]| {
        let [family, given, organization, email] =
            parts.map(|part| (!part.is_empty()).then(|| part.to_owned()));
        Person {
            family,
            given,
            organization,
            email,
        }
    };
    let links = [
        ("is", "m"),
        ("isDescribedBy", "p:1"),
        ("isDescribedBy", "p:2"),
        ("isDerivedFrom", "o"),
        ("hasTaxon", "t"),
        ("isVersionOf", "g"),
    ];
    *model.annotations_mut() = Annotations {
        links: links.map(link).to_vec(),
        notes: vec!["note".to_owned()],
        properties: vec![Property::new(["id"], "m1"), Property::new(["version"], "2")],
    };
    model.set_name(Some("Model".to_owned()));
    *model.history_mut() = ModelHistory {
        creators: vec![
            person(["Doe", "Kim", "Lab, City", "kim@example.org"]),
            person(["Doe", "", "", ""]),
            person(["", "", "Lab", ""]),
        ],
        contributors: vec![person(["Roe", "Jo", "", "jo@example.org"])],
        created: Some("2020-01-02".to_owned()),
        modified: Some("2021-01-02".to_owned()),
    };
    model
}

#[test]
fn annotations_are_kept() {
    let mut original = annotated();
    for (source, target, sign) in [
        ("a", "b", Sign::Positive),
        ("b", "b", Sign::Negative),
        ("b", "a", Sign::Dual),
        ("a", "a", Sign::Unrestricted),
    ] {
        let mut regulation = Regulation::new(name(source), name(target)).with_sign(sign);
        let annotations = regulation.annotations_mut();
        annotations.links.push(Annotation::new("is", source));
        annotations.notes.push("note".to_owned());
        original.regulations.push(regulation);
    }
    let written = from_logical(&original, &ConversionOptions::default()).unwrap();
    assert_eq!(written.report(), []);
    let read = reread(written.value());
    let again = to_logical(&read).unwrap();
    assert_eq!(again.report(), []);
    assert_eq!(again.value(), &original);
}

#[test]
fn people_can_have_several_forms() {
    let creator = |text: &str| {
        let sheet = format!("Creator1,\"{}\"\n", text.replace('"', "\"\""));
        let mut result = read(&parse_sheets(&[
            ("Species.csv", "Species_ID\na\n"),
            ("Transitions.csv", "Target,Level,Rule\n"),
            ("Model.csv", &sheet),
        ]));
        let person = result.history_mut().creators.remove(0);
        let parts = [
            person.family,
            person.given,
            person.organization,
            person.email,
        ];
        parts.map(Option::unwrap_or_default)
    };
    let expected = ["Doe", "Kim", "Lab, City", "k@x.org"];
    assert_eq!(creator("Doe, Kim, \"Lab, City\", k@x.org"), expected);
    assert_eq!(creator("Doe,Kim,Lab, City,k@x.org"), expected);
    assert_eq!(creator("Doe"), ["Doe", "", "", ""]);
    assert_eq!(creator("Doe, Kim, Lab"), ["Doe", "Kim", "Lab", ""]);
}

#[test]
fn losses_of_reading_are_reported() {
    let file = parse_sheets(&[
        (
            "Model.csv",
            "Model_ID,m\nVersion,1\nOrigin_publication,p\nOrigin_model,q\nComments,c\nExtra,x\n",
        ),
        (
            "Species.csv",
            "Species_ID,Type,Compartment,Constant,Comments,Extra\na,Internal,c,TRUE,c,x\nb,,,,,\n",
        ),
        (
            "Transitions.csv",
            "Transitions_ID,Name,Target,Level,Rule,Relation1,Identifier1,Comments,Notes1\n\
             t,n,a,1,b,is,x,c,note\n",
        ),
        (
            "Interactions.csv",
            "Target,Source,Sign,Notes1,Comments\na,b,,note,c\na,b,Positive,other,\n",
        ),
        ("Other.csv", "x\n1\n"),
    ]);
    assert_eq!(
        report(to_logical(&file)),
        [
            "`a`: several regulations by `b` are one regulation [regulations-merged]",
            "annotations of transitions are added to their targets (2) [annotations-moved]",
            "`Origin_model` and `Origin_publication` have the same qualifier [origins-merged]",
            "1 model field is not included [model-fields-dropped]",
            "1 compartment is not included [compartments-dropped]",
            "1 species type is not included [species-types-dropped]",
            "1 constant species mark is not included [constants-dropped]",
            "2 transition labels are not included [transition-names-dropped]",
            "4 comments are not included [comments-dropped]",
            "1 unknown cell is not included [unknown-content-dropped]",
            "1 unknown sheet is not included [unknown-content-dropped]",
        ]
    );
    let model = read(&file);
    let annotations = model.variables()[0].annotations();
    assert_eq!(annotations.links, [Annotation::new("is", "x")]);
    assert_eq!(annotations.notes, ["note"]);
    let [regulation] = model.regulations() else {
        panic!("there is one regulation")
    };
    assert_eq!(regulation.sign(), Sign::Unrestricted);
    assert_eq!(regulation.annotations().notes, ["note", "other"]);
}

#[test]
fn losses_of_writing_are_reported() {
    let mut original = annotated();
    add_regulation(&mut original, "a", "b");
    let regulation = &mut original.regulations[0];
    *regulation = regulation
        .clone()
        .with_essentiality(Essentiality::Essential);
    let annotations = original.variables[1].annotations_mut();
    annotations.links = vec![Annotation::new("is", "a,b"), Annotation::new("is", " ")];
    annotations.properties = vec![Property::new(["id"], "b")];
    let annotations = original.annotations_mut();
    annotations.links.push(Annotation::new("unknown", "x"));
    annotations.links.push(Annotation::new("is", "a,b"));
    for (key, value) in [("id", "m2"), ("other", "x")] {
        annotations.properties.push(Property::new([key], value));
    }
    let history = original.history_mut();
    history.creators.push(Person::default());
    let family = Some("\"".to_owned());
    history.contributors.push(Person {
        family,
        ..Person::default()
    });
    assert_eq!(
        report(from_logical(&original, &ConversionOptions::default())),
        [
            "1 essentiality statement is not included [essentiality-dropped]",
            "2 history items are not included [history-dropped]",
            "7 annotations are not included [annotations-dropped]",
        ]
    );
}

#[test]
fn names_are_changed_only_with_permission() {
    let mut original = model(&[("NF-kB", 1, None), ("true", 1, None), ("1a", 1, None)]);
    original.variables[1].set_display_name(Some("T".to_owned()));
    let codes = reasons(from_logical(&original, &ConversionOptions::default()));
    assert_eq!(codes.len(), 3);
    assert_eq!(
        codes[0],
        "`NF-kB`: the format does not allow this name [invalid-name]"
    );
    let written = from_logical(&original, &permissive()).unwrap();
    let read = to_logical(written.value()).unwrap().into_value();
    let names = read
        .variables()
        .iter()
        .map(|it| (it.name().as_str(), it.display_name()));
    assert_eq!(
        names.collect::<Vec<_>>(),
        [
            ("NF_kB", Some("NF-kB")),
            ("_true", Some("T")),
            ("_1a", Some("1a"))
        ]
    );
    check_multi_valued_errors(from_logical);
}

#[test]
fn the_deepest_function_is_converted() {
    for rule in [deepest_function("!", ""), deepest_mixed_function()] {
        let model = read(&parse("a,,1\n", &format!("a,1,{rule}\n")));
        assert_eq!(read(&write(&model)), model);
    }
}

#[test]
fn constants_can_have_any_case() {
    for (text, expected) in [
        ("FALSE", 0),
        ("False", 0),
        ("false", 0),
        ("true", 1),
        ("True", 1),
    ] {
        let model = read(&parse("a,,1\n", &format!("a,1,{text}\n")));
        let function = model.variables()[0].update_function().unwrap();
        let level = super::super::selected(&model.variables()[0], &super::super::State::new());
        assert_eq!(level, Level::new(expected), "{text}: {function:?}");
    }
}

#[test]
fn levels_of_functions_and_conditions_are_written_if_possible() {
    check_level_expressions(from_logical);
}
