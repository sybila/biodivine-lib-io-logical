use super::super::random::Random;
use super::super::{at_least, call, equal, function, model, name};
use super::{
    add_regulation, assert_same_behavior, check_level_expressions, model_with_overlaps, permissive,
    reasons, report,
};
use crate::ComparisonOperator::{Greater, Less, LessOrEqual};
use crate::sbml::{from_logical, to_logical};
use crate::{
    Annotation, Annotations, Condition, ConversionOptions, Essentiality, Level, LogicalModel,
    ModelHistory, Person, Property, Regulation, Sign, Term, UpdateFunction,
};
use biodivine_lib_sbml::Sbml;

const MATH: &str = r#"<math xmlns="http://www.w3.org/1998/Math/MathML">"#;

fn parse(text: &str) -> Sbml {
    Sbml::read_str(text).unwrap_or_else(|error| panic!("{error}\n{text}"))
}

/// A document with the given content of the model. `$` stands for the prefix of the package.
fn document(content: &str) -> Sbml {
    let content = content
        .replace("</$", "</qual:")
        .replace("<$", "<qual:")
        .replace(" $", " qual:")
        .replace("<math>", MATH);
    parse(&format!(
        r#"<sbml xmlns="http://www.sbml.org/sbml/level3/version1/core" level="3" version="1"
            xmlns:qual="http://www.sbml.org/sbml/level3/version1/qual/version1" qual:required="true">
            <model>{content}</model></sbml>"#
    ))
}

/// The species `a` and `b` with levels up to 3, and `c` with levels up to 2.
fn species() -> String {
    let species = |id: &str, max_level: u32| {
        format!(r#"<$qualitativeSpecies $id="{id}" $maxLevel="{max_level}" $constant="false"/>"#)
    };
    let all = [species("a", 3), species("b", 3), species("c", 2)].concat();
    format!("<$listOfQualitativeSpecies>{all}</$listOfQualitativeSpecies>")
}

/// A transition `t` with the output `c`.
fn transition(inputs: &str, terms: &str) -> String {
    format!(
        r#"<$transition $id="t">
            <$listOfInputs>{inputs}</$listOfInputs>
            <$listOfOutputs>
              <$output $id="out" $qualitativeSpecies="c" $transitionEffect="assignmentLevel"/>
            </$listOfOutputs>
            <$listOfFunctionTerms>{terms}</$listOfFunctionTerms>
        </$transition>"#
    )
}

/// A term with the result 1 and a default term.
fn term(formula: &str) -> String {
    format!(
        r#"<$defaultTerm $resultLevel="0"/>
           <$functionTerm $resultLevel="1"><math>{formula}</math></$functionTerm>"#
    )
}

fn with_transitions(transitions: &str) -> Sbml {
    let species = species();
    document(&format!(
        "{species}<$listOfTransitions>{transitions}</$listOfTransitions>"
    ))
}

const INPUT: &str =
    r#"<$input $id="in" $qualitativeSpecies="a" $transitionEffect="none" $thresholdLevel="2"/>"#;

/// A model in which `c` has the formula. The identifier `in` stands for the level 2, and `out` too.
fn with_formula(formula: &str) -> Sbml {
    let output = r#"$id="out" $outputLevel="2""#;
    with_transitions(&transition(INPUT, &term(formula)).replace(r#"$id="out""#, output))
}

fn write(model: &LogicalModel) -> String {
    let written = from_logical(model, &ConversionOptions::default());
    let written = written.unwrap_or_else(|error| panic!("{error}"));
    written.value().to_xml_string().unwrap()
}

/// The model after it is written and read.
fn convert(model: &LogicalModel) -> LogicalModel {
    to_logical(&parse(&write(model))).unwrap().into_value()
}

#[test]
fn a_model_is_the_same_after_writing_and_reading() {
    for seed in 0..500 {
        let original = Random::new(seed).model_without_calls();
        let converted = to_logical(&parse(&write(&original))).unwrap();
        assert_same_behavior(&original, converted.value());
        // The terms are disjoint now, so nothing changes any more, and nothing is reported.
        assert!(converted.report().is_empty());
        let converted = converted.into_value();
        assert_eq!(convert(&converted).variables(), converted.variables());
    }
}

#[test]
fn written_documents_are_valid() {
    let a = function(
        &[
            (1, at_least("b", 1)),
            (2, Condition::and([equal("b", 0), at_least("c", 1)])),
        ],
        0,
    );
    let mut model = model(&[("a", 2, Some(a)), ("b", 1, None), ("c", 1, None)]);
    super::add_descriptions(&mut model);
    add_regulation(&mut model, "b", "a");
    let document = parse(&write(&model));
    assert_eq!(document.validate().unwrap(), []);
    assert_eq!(parse(&write(&LogicalModel::new())).validate().unwrap(), []);
}

#[test]
fn everything_is_kept() {
    let person = |family: Option<&str>, given: Option<&str>| Person {
        family: family.map(str::to_owned),
        given: given.map(str::to_owned),
        organization: Some("A & B".to_owned()),
        email: Some("x@example.org".to_owned()),
    };
    let annotations = Annotations {
        links: vec![
            Annotation::new("isDescribedBy", "https://identifiers.org/pubmed/1"),
            Annotation::new("hasTaxon", "https://identifiers.org/taxonomy/9606"),
            Annotation::new("is", "pubmed:18508746"),
        ],
        notes: vec!["One <1>.".to_owned(), "Two\nlines.".to_owned()],
        properties: ["created", "modified"]
            .map(|it| Property::new([it], "2020"))
            .to_vec(),
    };
    let history = ModelHistory {
        creators: vec![person(Some("Family"), Some("Given")), person(None, None)],
        contributors: vec![person(Some("Family"), None)],
        created: Some("2020-01-01T00:00:00Z".to_owned()),
        modified: Some("2021-01-01T00:00:00Z".to_owned()),
    };
    let c = function(&[(2, at_least("a", 2)), (1, equal("a", 1))], 0);
    let mut model = model(&[("a", 3, None), ("b", 1, None), ("c", 2, Some(c))]);
    *model.annotations_mut() = Annotations {
        properties: [("id", "model"), ("version", "2")]
            .map(|(key, value)| Property::new([key], value))
            .to_vec(),
        ..annotations.clone()
    };
    *model.history_mut() = history;
    model.set_name(Some("A <model>".to_owned()));
    let variable = &mut model.variables[0];
    *variable.annotations_mut() = annotations.clone();
    let identity = variable.identity();
    variable.set_update_function(Some(identity)).unwrap();
    variable.set_display_name(Some("Gene\n\t\"A\" &amp;".to_owned()));
    variable.set_initial_level(Some(Level::new(2))).unwrap();
    let mut add = |source, target, sign| {
        let mut regulation = Regulation::new(name(source), name(target)).with_sign(sign);
        *regulation.annotations_mut() = annotations.clone();
        model.add_regulation(regulation).unwrap();
    };
    add("a", "b", Sign::Dual);
    add("b", "b", Sign::Negative);
    add("a", "c", Sign::Positive);
    add("b", "c", Sign::Unrestricted);
    assert_eq!(convert(&model), model);
    let expected = "`b`: the variable has no update function, so its transition has no terms, \
                    which the format requires; some tools cannot read this [transition-without-terms]";
    let strict = ConversionOptions::default();
    assert_eq!(report(from_logical(&model, &strict)), [expected]);
}

#[test]
fn formulas_are_translated() {
    let [a, b] = ["a", "b"].map(|name| at_least(name, 1));
    let [a_text, b_text] = ["a", "b"]
        .map(|name| format!("<apply><geq/><ci> {name} </ci><cn type=\"integer\"> 1 </cn></apply>"));
    let compare = |operator, level| Condition::comparison(name("a"), operator, Level::new(level));
    let apply = |content: &str| format!("<apply>{content}</apply>");
    let both = |operator: &str| apply(&format!("<{operator}/>{a_text}{b_text}"));
    let equivalence = Condition::iff(a.clone(), b.clone());
    let exclusive_or = Condition::or([
        Condition::and([a.clone(), !b.clone()]),
        Condition::and([!a.clone(), b.clone()]),
    ]);
    let cases = [
        ("<true/>".to_owned(), Condition::True),
        ("<false/>".to_owned(), Condition::False),
        (both("and"), Condition::and([a.clone(), b.clone()])),
        (both("or"), Condition::or([a.clone(), b.clone()])),
        (both("xor"), exclusive_or.clone()),
        (both("neq"), exclusive_or.clone()),
        (both("eq"), equivalence),
        // Only one side has to be a condition that is not a comparison.
        (apply(&format!("<neq/>{a_text}<true/>")), !a.clone()),
        (both("implies"), Condition::or([!a.clone(), b.clone()])),
        (apply(&format!("<not/>{a_text}")), !a.clone()),
        (apply("<and/>"), Condition::True),
        (apply("<or/>"), Condition::False),
        (apply("<lt/><ci>a</ci><cn>1</cn>"), compare(Less, 1)),
        (apply("<gt/><ci>a</ci><cn>1</cn>"), compare(Greater, 1)),
        (apply("<neq/><ci>a</ci><cn>1</cn>"), !equal("a", 1)),
        (apply("<lt/><cn>1</cn><ci>a</ci>"), compare(Greater, 1)),
        (apply("<leq/><cn>1</cn><ci>a</ci>"), at_least("a", 1)),
        (apply("<eq/><cn>1</cn><ci>a</ci>"), equal("a", 1)),
        (apply("<geq/><cn>1</cn><ci>a</ci>"), compare(LessOrEqual, 1)),
        (apply("<gt/><cn>1</cn><ci>a</ci>"), compare(Less, 1)),
        // The threshold of the input, and the level of the output.
        (apply("<geq/><ci>a</ci><ci>in</ci>"), at_least("a", 2)),
        (apply("<eq/><ci>a</ci><ci>out</ci>"), equal("a", 2)),
        (apply("<lt/><cn>1</cn><cn>2</cn>"), Condition::True),
        (apply("<gt/><cn>1</cn><cn>2</cn>"), Condition::False),
        // Each argument is compared with the next one.
        (
            apply("<leq/><cn>1</cn><ci>a</ci><cn>2</cn>"),
            Condition::and([at_least("a", 1), compare(LessOrEqual, 2)]),
        ),
    ];
    for (formula, expected) in cases {
        let model = to_logical(&with_formula(&formula)).unwrap().into_value();
        let function = model.find_variable(&name("c")).unwrap().update_function();
        let expected = UpdateFunction::new(vec![Term::new(Level::ONE, expected)], Level::ZERO);
        assert_eq!(function, Some(&expected), "{formula}");
    }
}

#[test]
fn unsupported_formulas_are_errors() {
    let comparison = "<geq/><ci>a</ci>";
    let many = format!(
        "<apply><xor/>{}</apply>",
        "<apply><eq/><ci>a</ci><cn>1</cn></apply>".repeat(40)
    );
    let cases = [
        ("", "the `math` element does not have a single formula"),
        (
            "<ci>a</ci>",
            "the level `a` is used as a truth value; it must be compared with a number",
        ),
        (
            "<piecewise/>",
            "the element `piecewise` is not supported as a truth value",
        ),
        ("<apply/>", "an `apply` element has no operator"),
        (
            "<apply><plus/></apply>",
            "the operator `plus` is not supported",
        ),
        ("<apply><not/></apply>", "`not` cannot have 0 arguments"),
        (
            "<apply><and><true/></and><true/></apply>",
            "the operator `and` has content",
        ),
        (
            "<apply><and/><apply><and><true/></and><true/></apply></apply>",
            "the operator `and` has content",
        ),
        (
            &format!("<apply>{comparison}<ci>b<sep/></ci></apply>"),
            "the element `ci` is not supported in a comparison",
        ),
        (
            "<apply><eq/><true/><ci>a</ci></apply>",
            "the level `a` is used as a truth value; it must be compared with a number",
        ),
        (
            "<apply><eq/><true/><true/><true/></apply>",
            "the element `true` is not supported in a comparison",
        ),
        (
            &format!("<apply>{comparison}</apply>"),
            "`geq` cannot have 1 arguments",
        ),
        (
            &format!("<apply>{comparison}<cn>-1</cn></apply>"),
            "the number `-1` is not a level",
        ),
        (
            &format!("<apply>{comparison}<cn>1<sep/>2</cn></apply>"),
            "the element `cn` is not supported in a comparison",
        ),
        (
            &format!("<apply>{comparison}<ci>b</ci></apply>"),
            "the variables `a` and `b` are compared; the common model can only compare a variable \
             with a level",
        ),
        (
            &format!("<apply>{comparison}<ci>empty</ci></apply>"),
            "`empty` stands for the level of an input or an output, but that has none",
        ),
        (
            &many,
            "it is too large without the operators that the common model does not have",
        ),
    ];
    let input = r#"<$input $id="empty" $qualitativeSpecies="b" $transitionEffect="none"/>"#;
    for (formula, expected) in cases {
        let document = with_transitions(&transition(input, &term(formula)));
        let reasons = reasons(to_logical(&document));
        let start = format!("`c`: term 2 of the transition `t`: {expected} [");
        assert_eq!(reasons.len(), 1);
        assert!(
            reasons[0].starts_with(&start) || formula == many,
            "{reasons:?}"
        );
    }
    let unknown = with_formula(&format!("<apply>{comparison}<ci>u</ci></apply>"));
    let expected = "`c`: term 2 of the transition `t`: `u` is not a species, an input or an \
                    output [unknown-variable]";
    assert_eq!(reasons(to_logical(&unknown)), [expected]);
}

#[test]
fn transitions_are_translated() {
    let outputs = r#"<$output $qualitativeSpecies="b" $transitionEffect="assignmentLevel"/>
                     <$output $id="out""#;
    let input = INPUT.replace("$id=", "$sign=\"negative\" $essential=\"true\" $id=");
    let missing = r#"<$input $qualitativeSpecies="b" $transitionEffect="none" $sign="unknown"
                       essential="false"/>"#;
    let terms = r#"<$functionTerm $resultLevel="2"><math><true/></math></$functionTerm>"#;
    let text =
        transition(&format!("{input}{missing}"), terms).replace("<$output $id=\"out\"", outputs);
    let converted = to_logical(&with_transitions(&text)).unwrap();
    let model = converted.value();
    let expected = function(&[(2, Condition::True)], 0);
    for target in ["b", "c"] {
        let variable = model.find_variable(&name(target)).unwrap();
        assert_eq!(variable.update_function(), Some(&expected));
    }
    let first = Regulation::new(name("a"), name("b"))
        .with_sign(Sign::Negative)
        .with_essentiality(Essentiality::Essential);
    let second = Regulation::new(name("b"), name("b"));
    assert_eq!(model.regulations()[..2], [first, second]);
    assert_eq!(model.regulations().len(), 4);
    let expected = "`b`: the transition has no default term, so the default level is 0 \
                    [default-level-assumed]";
    // The function does not depend on `a`.
    let threshold = |target: &str| {
        format!(
            "`{target}`: the threshold of the input `a` is not a level that the update function \
             uses, so it is not included [thresholds-dropped]"
        )
    };
    let expected = [expected.to_owned(), threshold("b"), threshold("c")];
    assert_eq!(report(Ok(converted)), expected);
}

#[test]
fn a_missing_maximum_level_is_the_highest_level_in_the_document() {
    let text = species()
        .replace("$maxLevel=\"3\"", "")
        .replace("$maxLevel=\"2\"", "$initialLevel=\"4\"");
    let terms = term("<apply><not/><apply><geq/><ci>b</ci><cn>3</cn></apply></apply>");
    let transition = transition(INPUT, &terms);
    let text = format!("{text}<$listOfTransitions>{transition}</$listOfTransitions>");
    let converted = to_logical(&document(&text)).unwrap();
    let levels = converted
        .value()
        .variables()
        .iter()
        .map(|it| it.max_level().value());
    assert_eq!(levels.collect::<Vec<_>>(), [2, 3, 4]);
    assert_eq!(
        report(Ok(converted))[0],
        "`a`: the document does not give the maximum level; it is 2, the highest level that is \
         mentioned [maximum-level-assumed]"
    );
}

#[test]
fn reports_describe_what_is_not_read() {
    let both = |level: u32| {
        format!(r#"<$functionTerm $resultLevel="{level}"><math><true/></math></$functionTerm>"#)
    };
    let terms = format!(r#"<$defaultTerm $resultLevel="0"/>{}{}"#, both(1), both(2));
    let text = format!(
        r#"<!-- One. --><notes><p xmlns="http://www.w3.org/1999/xhtml">A <b>bold</b> note.</p></notes>
        <listOfParameters/><listOfCompartments><compartment id="x" size="1"/></listOfCompartments>
        {}<$listOfTransitions><unknown/>{}<$transition/></$listOfTransitions>"#,
        species().replace("$id=\"a\"", "$id=\"a\" $name=\"a\" sboTerm=\"SBO:1\""),
        transition("", &terms)
            .replace(
                "$id=\"t\">",
                "$id=\"t\"><notes><p xmlns=\"http://www.w3.org/1999/xhtml\">Moved.</p></notes>"
            )
            .replace("$id=\"out\"", "$id=\"out\" $outputLevel=\"2\""),
    );
    let converted = to_logical(&document(&text)).unwrap();
    let model = converted.value();
    assert_eq!(model.annotations().notes, ["A bold note."]);
    assert_eq!(model.variables()[0].display_name(), None);
    assert_eq!(model.variables()[2].annotations().notes, ["Moved."]);
    assert_eq!(
        report(Ok(converted)),
        [
            "the transition number 2 has no output, so it is not included [transition-dropped]",
            "`c`: terms 1 and 2 of `c` have different levels, but both hold in every state \
             [conflicting-terms]",
            "1 `listOfCompartments` element is not included [elements-dropped]",
            "1 `listOfParameters` element is not included [elements-dropped]",
            "1 `unknown` element is not included [elements-dropped]",
            "1 `output outputLevel` attribute is not included [attributes-dropped]",
            "1 `qualitativeSpecies sboTerm` attribute is not included [attributes-dropped]",
            "the formatting of notes is not included (elements with notes: 1) \
             [formatting-dropped]",
            "the variables have the annotations of their transitions, outputs and terms \
             (count: 1) [annotations-moved]",
            "1 comment is not included [comments-dropped]",
        ]
    );
}

#[test]
fn annotations_in_other_vocabularies_are_read() {
    let rdf = r##"<notes><body xmlns="http://www.w3.org/1999/xhtml">Text.<p>More.</p></body></notes>
      <annotation><other xmlns="http://example.org"/>
      <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"
          xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:dcterms="http://purl.org/dc/terms/"
          xmlns:v="http://www.w3.org/2006/vcard/ns#"
          xmlns:bqbiol="http://biomodels.net/biology-qualifiers/">
        <rdf:Other/>
        <rdf:Description rdf:about="#x">
          <dc:creator><rdf:Bag><rdf:li rdf:parseType="Resource">
            <v:hasName rdf:parseType="Resource"><v:family-name>F</v:family-name>
              <v:given-name>G</v:given-name></v:hasName>
            <v:organization-name>O</v:organization-name><v:hasEmail>E</v:hasEmail><v:hasEmail>2</v:hasEmail>
            <v:title>T</v:title><v:note/>
          </rdf:li></rdf:Bag></dc:creator>
          <dc:title>Title</dc:title>
          <bqbiol:is rdf:resource="one"/>
          <bqbiol:is><y/></bqbiol:is>
          <bqbiol:is><rdf:Bag><rdf:li rdf:resource="two"><x/></rdf:li><rdf:li/></rdf:Bag></bqbiol:is>
        </rdf:Description></rdf:RDF></annotation>"##;
    let converted = to_logical(&document(rdf)).unwrap();
    let text = |text: &str| Some(text.to_owned());
    let annotations = Annotations {
        links: ["one", "two"].map(|it| Annotation::new("is", it)).to_vec(),
        notes: vec!["Text.More.".to_owned()],
        properties: Vec::new(),
    };
    let history = ModelHistory {
        creators: vec![Person {
            family: text("F"),
            given: text("G"),
            organization: text("O"),
            email: text("E"),
        }],
        ..ModelHistory::default()
    };
    assert_eq!(converted.value().annotations(), &annotations);
    assert_eq!(converted.value().history(), &history);
    assert_eq!(
        report(Ok(converted)),
        [
            "1 `dc:title` element is not included [elements-dropped]",
            "1 `other` element is not included [elements-dropped]",
            "1 `rdf:Other` element is not included [elements-dropped]",
            "1 `rdf:li` element is not included [elements-dropped]",
            "1 `v:hasEmail` element is not included [elements-dropped]",
            "1 `v:title` element is not included [elements-dropped]",
            "1 `x` element is not included [elements-dropped]",
            "1 `y` element is not included [elements-dropped]",
            "the formatting of notes is not included (elements with notes: 1) \
             [formatting-dropped]",
        ]
    );
}

#[test]
fn invalid_documents_are_errors() {
    let message = |document: &Sbml| reasons(to_logical(document));
    let empty = parse(r#"<sbml xmlns="http://www.sbml.org/sbml/level3/version1/core"/>"#);
    let expected = "the document has 0 models instead of one [invalid-document]";
    assert_eq!(message(&empty), [expected]);

    let species = r#"<$listOfQualitativeSpecies>
        <$qualitativeSpecies/>
        <$qualitativeSpecies $id="a" $maxLevel="x"/>
        <$qualitativeSpecies $id="b" $maxLevel="101"/>
        <$qualitativeSpecies $id="c" $maxLevel="1" $initialLevel="2" $constant="true"/>
        </$listOfQualitativeSpecies>"#;
    let input = r#"<$input $qualitativeSpecies="u" $transitionEffect="consumption"/>
                   <$input $qualitativeSpecies="a" $sign="plus"/>"#;
    let terms =
        r#"<$defaultTerm $resultLevel="2"/><$defaultTerm/><$functionTerm $resultLevel="0"/>"#;
    let first = transition(input, terms);
    let second = transition("", "").replace("assignmentLevel", "production");
    let text = format!("{species}<$listOfTransitions>{first}{second}</$listOfTransitions>");
    assert_eq!(
        message(&document(&text)),
        [
            "the qualitativeSpecies number 1 does not have the attribute `id` [invalid-document]",
            "`x` is not a valid value of `maxLevel` in the qualitativeSpecies `a` \
             [invalid-document]",
            "`b`: the maximum level is 101, but it can be at most 100 [invalid-document]",
            "`c`: the initial level is 2, but it can be at most 1 [invalid-document]",
            "the input number 1 of the transition `t` consumes its species, as in a Petri net; \
             the common model cannot express this [effect-not-supported]",
            "the input number 1 of the transition `t` uses `u`, which is not a species \
             [unknown-variable]",
            "the input number 2 of the transition `t` does not have the attribute \
             `transitionEffect` [invalid-document]",
            "`plus` is not a valid value of `sign` in the input number 2 of the transition `t` \
             [invalid-document]",
            "term 2 of the transition `t` does not have the attribute `resultLevel` \
             [invalid-document]",
            "`c`: term 3 of the transition `t` does not have exactly one `math` element \
             [invalid-document]",
            "`c`: the transition `t` has several default terms [invalid-document]",
            "`c`: the variable is constant, but the transition `t` changes it \
             [invalid-document]",
            "`c`: the level in the update function is 2, but it can be at most 1 \
             [invalid-document]",
            "the output `out` of the transition `t` adds to the level of its species, as in a \
             Petri net; the common model cannot express this [effect-not-supported]",
            "`c`: the transition `t` is not the only one that changes the variable \
             [repeated-target]",
            "`c`: the variable is constant, but the transition `t` changes it \
             [invalid-document]",
        ]
    );
    let twice = document(&self::species().replace("\"b\"", "\"a\""));
    assert_eq!(
        message(&twice),
        ["there is more than one species `a` [invalid-document]"]
    );
    // Without a valid output, there is no variable that the errors of the terms belong to.
    let output = transition("", "").replace("\"c\"", "\"u\"");
    let expected = "the output `out` of the transition `t` uses `u`, which is not a species \
                    [unknown-variable]";
    assert_eq!(message(&with_transitions(&output)), [expected]);
}

#[test]
fn reports_describe_what_is_not_written() {
    let a = function(&[(1, at_least("b-1", 1)), (2, at_least("c", 1))], 0);
    let mut model = model(&[("a", 2, Some(a)), ("b-1", 1, None), ("c", 1, None)]);
    let regulation = Regulation::new(name("c"), name("a"));
    model
        .add_regulation(regulation.with_essentiality(Essentiality::Essential))
        .unwrap();
    let c = &mut model.variables[2];
    c.set_update_function(Some(c.identity())).unwrap();
    let annotations = model.variables[1].annotations_mut();
    annotations.links.push(Annotation::new("related to", "x"));
    annotations.notes.push("Bell \u{7}".to_owned());

    let written = from_logical(&model, &permissive()).unwrap();
    let converted = to_logical(written.value()).unwrap().into_value();
    let variable = &converted.variables()[1];
    assert_eq!(variable.name(), &name("b_1"));
    assert_eq!(variable.display_name(), Some("b-1"));
    assert_eq!(
        variable.annotations().links,
        [Annotation::new("unknownQualifier", "x")]
    );
    assert_eq!(
        report(Ok(written)),
        [
            "`b-1`: the new name is `b_1` [renamed]",
            "`b_1`: the variable is an unknown constant, which the format cannot express, so \
             it is written as an input [unknown-constant-as-input]",
            "`a`: conditions are changed so that only one term holds in each state \
             [terms-changed]",
            "`a`: the update function uses `b_1` without a regulation [regulations-added]",
            "1 essentiality statement is not included \
             [essentiality-dropped]",
            "an XML document cannot contain some control characters (removed characters: 1) \
             [characters-removed]",
            "the format does not have the qualifiers of some links, so they are written as \
             `unknownQualifier` (affected links: 1) [qualifier-changed]",
        ]
    );
    let strict = ConversionOptions::default();
    let expected = "`b-1`: the format does not allow this name [invalid-name]";
    assert_eq!(reasons(from_logical(&model, &strict)), [expected]);
}

#[test]
fn errors_describe_what_cannot_be_written() {
    let strict = ConversionOptions::default();
    let write = |condition: Condition| {
        let c = function(&[(1, condition)], 0);
        reasons(from_logical(
            &model(&[("a", 1, None), ("c", 1, Some(c))]),
            &strict,
        ))
    };
    assert_eq!(
        write(call("f", &[])),
        ["`c`: the format has no uninterpreted functions, such as `f` [function-not-expressible]"]
    );
    assert_eq!(
        write((0..500).fold(at_least("a", 1), |it, _| Condition::Not(Box::new(it)))),
        ["`c`: the update function has more than 500 levels [function-not-expressible]"]
    );
    assert_eq!(
        write(at_least("u", 1)),
        ["`c`: the update function of `c` uses `u`, which is not in the model [unknown-variable]"]
    );
    // Each of the terms can hold together with the ones before it.
    // Terms that have the same level can be merged.
    let merged = convert(&model_with_overlaps(|_| 1));
    let merged = merged.variables()[0].update_function().unwrap();
    assert_eq!(merged.terms().len(), 1);
    let large = model_with_overlaps(|index| index % 2);
    let expected = "`a`: the terms of the update function can hold at the same time, and the \
                    function is too large to change this [function-too-large]";
    assert_eq!(reasons(from_logical(&large, &strict)), [expected]);
}

#[test]
fn conversions_can_be_cancelled() {
    let c = function(&[(1, at_least("a", 1)), (0, at_least("a", 2))], 0);
    let model = model(&[("a", 2, None), ("c", 1, Some(c))]);
    let document = with_transitions(&transition(
        "",
        r#"<$functionTerm $resultLevel="1"><math><true/></math></$functionTerm>
           <$functionTerm $resultLevel="2"><math><true/></math></$functionTerm>"#,
    ));
    let trigger = cancel_this::CancelAtomic::default();
    trigger.cancel();
    let expected = ["the conversion was cancelled [cancelled]"];
    let written = cancel_this::on_trigger(trigger.clone(), || {
        Ok::<_, cancel_this::Cancelled>(reasons(from_logical(
            &model,
            &ConversionOptions::default(),
        )))
    });
    assert_eq!(written.unwrap(), expected);
    let read = cancel_this::on_trigger(trigger, || {
        Ok::<_, cancel_this::Cancelled>(reasons(to_logical(&document)))
    });
    assert_eq!(read.unwrap(), expected);
}

#[test]
fn the_deepest_functions_are_converted() {
    let comparison = "<apply><geq/><ci>a</ci><cn>1</cn></apply>";
    let nest = |open: &str, count: usize| {
        let (open, close) = (open.repeat(count), "</apply>".repeat(count));
        with_formula(&format!("{open}{comparison}{close}"))
    };
    for open in ["<apply><not/>", "<apply><xor/>"] {
        let model = to_logical(&nest(open, 499)).unwrap().into_value();
        assert_same_behavior(&model, &convert(&model));
        let error = to_logical(&nest(open, 500)).unwrap_err();
        assert_eq!(error.reasons()[0].code(), "formula-not-supported");
    }
    // An implication on the left side becomes a negation in an "or".
    let nest = |count: usize| {
        let open = "<apply><implies/>".repeat(count);
        let close = format!("{comparison}</apply>").repeat(count);
        with_formula(&format!("{open}{comparison}{close}"))
    };
    let model = to_logical(&nest(249)).unwrap().into_value();
    assert_same_behavior(&model, &convert(&model));
    let error = to_logical(&nest(250)).unwrap_err();
    assert_eq!(error.reasons()[0].code(), "formula-not-supported");
    // Long chains of the same operator are often written in this way.
    let open = format!("<apply><and/>{comparison}").repeat(5000);
    let close = "</apply>".repeat(5000);
    let model = to_logical(&with_formula(&format!("{open}{comparison}{close}")));
    assert_same_behavior(
        &convert(model.as_ref().unwrap().value()),
        model.unwrap().value(),
    );
}

#[test]
fn many_elements_are_converted() {
    let names: Vec<_> = (0..5000).map(|it| format!("x{it}")).collect();
    let function = || Some(function(&[(1, at_least("x0", 1))], 0));
    let variables: Vec<_> = names
        .iter()
        .map(|it| (it.as_str(), 1, function()))
        .collect();
    let mut model = model(&variables);
    // The variable `x0` is an input.
    for name in &names[1..] {
        add_regulation(&mut model, "x0", name);
    }
    assert_eq!(convert(&model), model);

    // Each output has a copy of the function, so their number is limited.
    let output = r#"<$output $qualitativeSpecies="a" $transitionEffect="assignmentLevel"/>"#;
    let or = format!(
        "<apply><or/>{}</apply>",
        "<apply><eq/><ci>a</ci><cn>1</cn></apply>".repeat(1000)
    );
    let text = transition("", &term(&or))
        .replace("<$output ", &format!("{}<$output ", output.repeat(1100)));
    let error = to_logical(&with_transitions(&text)).unwrap_err();
    let last = error.reasons().last().unwrap();
    assert_eq!(last.code(), "function-too-large");
}

#[test]
fn dates_and_formulas_without_a_place_are_reported() {
    let dates = r##"<annotation><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"
        xmlns:dcterms="http://purl.org/dc/terms/"><rdf:Description rdf:about="#x">
        <dcterms:created>1</dcterms:created><dcterms:modified>2</dcterms:modified>
        </rdf:Description></rdf:RDF></annotation>"##;
    let created = dates.replace("<dcterms:modified>2</dcterms:modified>", "");
    let species = species().replace(
        "$id=\"c\" $maxLevel=\"2\" $constant=\"false\"/>",
        &format!("$id=\"c\" $maxLevel=\"2\">{created}</$qualitativeSpecies>"),
    );
    let terms = r#"<$defaultTerm $resultLevel="0"><math><true/></math></$defaultTerm>"#;
    let transition = transition("", terms).replace("$id=\"t\">", &format!("$id=\"t\">{dates}"));
    let text = format!("{species}<$listOfTransitions>{transition}</$listOfTransitions>");
    let converted = to_logical(&document(&text)).unwrap();
    let annotations = converted.value().variables()[2].annotations();
    let expected = [("created", "1"), ("modified", "2")];
    let expected = expected.map(|(key, value)| Property::new([key], value));
    assert_eq!(annotations.properties, expected);
    assert_eq!(
        report(Ok(converted)),
        [
            "1 `math` element is not included [elements-dropped]",
            "the variables have the annotations of their transitions, outputs and terms \
             (count: 2) [annotations-moved]",
            "1 transition date is not included [annotations-dropped]",
        ]
    );
}

#[test]
fn levels_of_functions_and_conditions_are_written_if_possible() {
    check_level_expressions(from_logical);
}

#[test]
fn inputs_of_the_same_species_are_one_regulation() {
    let input = |sign: &str, threshold: u32| {
        format!(
            r#"<$input $qualitativeSpecies="a" $transitionEffect="none" $sign="{sign}"
                $thresholdLevel="{threshold}">
                <notes><p xmlns="http://www.w3.org/1999/xhtml">{sign}</p></notes></$input>"#
        )
    };
    let formula = term("<apply><eq/><ci>a</ci><cn>1</cn></apply>");
    let read = |last: u32| {
        let inputs = [input("positive", 1), input("negative", last)].concat();
        to_logical(&with_transitions(&transition(&inputs, &formula))).unwrap()
    };
    let converted = read(2);
    let [regulation] = converted.value().regulations() else {
        panic!("there is one regulation")
    };
    assert_eq!(regulation.sign(), Sign::Dual);
    assert_eq!(regulation.annotations().notes, ["positive", "negative"]);
    let merged = "`c`: several regulations by `a` are one regulation [regulations-merged]";
    assert_eq!(report(Ok(converted)), [merged]);
    // The function changes only at the levels 1 and 2.
    let expected = "`c`: the threshold of the input `a` is not a level that the update function \
                    uses, so it is not included [thresholds-dropped]";
    assert_eq!(report(Ok(read(3))), [merged, expected]);
}

#[test]
fn properties_without_a_place_are_reported() {
    let mut model = model(&[("a", 1, None), ("b", 1, None)]);
    // The first two are not valid identifiers of the model.
    let properties = [("id", "a"), ("id", "1 2"), ("version", " "), ("key", "x")];
    let properties = properties.map(|(key, value)| Property::new([key], value));
    model.annotations_mut().properties = properties.to_vec();
    let of_variable = &mut model.variables[0].annotations_mut().properties;
    of_variable.extend(["1", "2"].map(|it| Property::new(["modified"], it)));
    let written = from_logical(&model, &permissive()).unwrap();
    let again = to_logical(written.value()).unwrap().into_value();
    assert_eq!(again.annotations(), &Annotations::new());
    let modified = Property::new(["modified"], "1");
    assert_eq!(again.variables()[0].annotations().properties, [modified]);
    let expected = "5 annotations are not included [annotations-dropped]";
    assert_eq!(report(Ok(written)).last().unwrap(), expected);
}

#[test]
fn annotations_of_outputs_belong_to_their_variables() {
    let output = |id: &str| {
        format!(
            r#"<$output $qualitativeSpecies="{id}" $transitionEffect="assignmentLevel">
                <notes><p xmlns="http://www.w3.org/1999/xhtml">{id}</p></notes></$output>"#
        )
    };
    let outputs = [output("a"), output("b")].concat();
    let terms = r#"<$defaultTerm $resultLevel="0"/>"#;
    let text = transition("", terms).replace("<$output ", &format!("{outputs}<$output "));
    let converted = to_logical(&with_transitions(&text)).unwrap();
    let variables = converted.value().variables().iter();
    let notes: Vec<_> = variables
        .map(|it| it.annotations().notes.concat())
        .collect();
    assert_eq!(notes, ["a", "b", ""]);
}

#[test]
fn the_last_note_with_a_version_is_the_version() {
    let mut model = model(&[]);
    let annotations = model.annotations_mut();
    annotations.notes = vec!["Version: 1".to_owned(), "Text".to_owned()];
    annotations.properties = vec![Property::new(["version"], "2")];
    assert_eq!(convert(&model).annotations(), model.annotations());
}
