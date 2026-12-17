//! The SBML-qual converter: the behaviour the specification and the run's rules fix, on
//! hand-written documents.
//!
//! Every test builds its document by hand (the small fixtures of `crates/io-logical/test-inputs`
//! and inline strings); none needs the corpus or the environment.

#![cfg(feature = "sbml")]

use biodivine_lib_io_logical::{
    ComparisonOperator, Condition, ConversionOptions, Level, LogicalModel, Regulation, Renaming,
    Sign, Term, UpdateFunction, Variable, VariableName, sbml,
};
use biodivine_lib_sbml::{Sbml, SbmlIssueSeverity};

/// A document shell whose model content is the given fragment.
fn document(model_content: &str) -> Sbml {
    Sbml::read_str(&format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<sbml xmlns="http://www.sbml.org/sbml/level3/version1/core" level="3" version="1"
      xmlns:qual="http://www.sbml.org/sbml/level3/version1/qual/version1" qual:required="true">
  <model>{model_content}</model>
</sbml>"#
    ))
    .expect("a well-formed document")
}

/// One compartment and two species, `signal` (max 1) and `target` (max 2).
const TWO_SPECIES: &str = r#"
  <listOfCompartments><compartment id="cell" constant="true"/></listOfCompartments>
  <qual:listOfQualitativeSpecies>
    <qual:qualitativeSpecies qual:id="target" qual:compartment="cell" qual:maxLevel="2"
                             qual:constant="false"/>
    <qual:qualitativeSpecies qual:id="signal" qual:compartment="cell" qual:maxLevel="1"
                             qual:constant="false"/>
  </qual:listOfQualitativeSpecies>"#;

/// The codes of a conversion report.
fn codes(report: &biodivine_lib_io_logical::ConversionReport) -> Vec<String> {
    report
        .entries()
        .iter()
        .map(|entry| entry.code().to_owned())
        .collect()
}

/// The specification's section 3.6.6: whenever several terms hold together, their levels must be
/// equal. Two terms that can hold with different levels are a warning, not an error, and the
/// terms keep the order the document writes them in.
#[test]
fn conflicting_terms_are_a_warning_and_the_document_order_is_kept() {
    // The level-1 term is written first on purpose: the document order, not descending level, is
    // what the model keeps.
    let document = document(&format!(
        "{TWO_SPECIES}
  <qual:listOfTransitions>
    <qual:transition>
      <qual:listOfInputs>
        <qual:input qual:qualitativeSpecies=\"signal\" qual:transitionEffect=\"none\"/>
      </qual:listOfInputs>
      <qual:listOfOutputs>
        <qual:output qual:qualitativeSpecies=\"target\" qual:transitionEffect=\"assignmentLevel\"/>
      </qual:listOfOutputs>
      <qual:listOfFunctionTerms>
        <qual:defaultTerm qual:resultLevel=\"0\"/>
        <qual:functionTerm qual:resultLevel=\"1\">
          <math xmlns=\"http://www.w3.org/1998/Math/MathML\">
            <apply><eq/><ci>signal</ci><cn type=\"integer\">1</cn></apply>
          </math>
        </qual:functionTerm>
        <qual:functionTerm qual:resultLevel=\"2\">
          <math xmlns=\"http://www.w3.org/1998/Math/MathML\">
            <apply><eq/><ci>signal</ci><cn type=\"integer\">1</cn></apply>
          </math>
        </qual:functionTerm>
      </qual:listOfFunctionTerms>
    </qual:transition>
  </qual:listOfTransitions>"
    ));
    let conversion = sbml::to_logical(&document).expect("the conflict is a warning, not an error");
    assert!(
        codes(conversion.report()).contains(&"conflicting-terms".to_owned()),
        "the report holds the conflicting terms: {:?}",
        conversion.report()
    );
    let target = conversion
        .value()
        .find_variable(&VariableName::new("target").unwrap())
        .expect("the target");
    let terms = target.update_function().terms().expect("the terms");
    assert_eq!(terms.len(), 2);
    // Document order: the level-1 term stays first even though the level-2 term could sort
    // before it.
    assert_eq!(terms[0].level(), Level::new(1));
    assert_eq!(terms[1].level(), Level::new(2));
}

/// The export makes overlapping terms disjoint (specification section 3.6.6): the classic
/// overlapping definition of `Cro` by a decreasing condition chain — `3: CI < 1`, `2: CI < 2`,
/// `1: CI < 3`, all three holding at `CI = 0` — comes back with every condition conjoined with
/// the negation of the earlier ones that can hold together with it, and already-disjoint terms
/// unchanged. The re-read model equals the disjointed one, and selects the same level in every
/// state.
#[test]
fn overlapping_terms_are_made_disjoint_and_re_read_equal() {
    let ci = VariableName::new("CI").unwrap();
    let cro = VariableName::new("Cro").unwrap();
    let mut model = LogicalModel::new();
    let mut ci_variable = Variable::new(ci.clone());
    ci_variable.set_max_level(Level::new(3)).unwrap();
    model.add_variable(ci_variable).unwrap();
    let mut cro_variable = Variable::new(cro.clone());
    cro_variable.set_max_level(Level::new(3)).unwrap();
    model.add_variable(cro_variable).unwrap();
    model
        .set_update_function(
            &cro,
            UpdateFunction::Specified {
                terms: vec![
                    Term::new(
                        Level::new(3),
                        Condition::comparison(ci.clone(), ComparisonOperator::Less, Level::new(1)),
                    ),
                    Term::new(
                        Level::new(2),
                        Condition::comparison(ci.clone(), ComparisonOperator::Less, Level::new(2)),
                    ),
                    Term::new(
                        Level::new(1),
                        Condition::comparison(ci, ComparisonOperator::Less, Level::new(3)),
                    ),
                ],
                default_level: Level::new(0),
            },
        )
        .unwrap();

    let conversion = sbml::from_logical(&model, &ConversionOptions::default()).expect("converts");
    let issues = conversion.value().validate().expect("validate");
    let errors: Vec<_> = issues
        .iter()
        .filter(|issue| matches!(issue.severity(), SbmlIssueSeverity::Error))
        .collect();
    assert!(
        errors.is_empty(),
        "the exported document validates: {errors:?}"
    );

    let read = Sbml::read_str(&conversion.value().to_xml_string().expect("serialize")).unwrap();
    let re_read = sbml::to_logical(&read).expect("the export reads back");

    // The expected disjoint conditions: `CI < 1`; `CI < 2` conjoined with its negation (the two
    // can hold together at `CI = 0` and `1`); `CI < 3` conjoined with both negations.
    let not = |condition: Condition| Condition::Not(Box::new(condition));
    let c1 = Condition::comparison(
        VariableName::new("CI").unwrap(),
        ComparisonOperator::Less,
        Level::new(1),
    );
    let c2 = Condition::comparison(
        VariableName::new("CI").unwrap(),
        ComparisonOperator::Less,
        Level::new(2),
    );
    let c3 = Condition::comparison(
        VariableName::new("CI").unwrap(),
        ComparisonOperator::Less,
        Level::new(3),
    );
    let expected = UpdateFunction::Specified {
        terms: vec![
            Term::new(Level::new(3), c1.clone()),
            Term::new(
                Level::new(2),
                Condition::And(vec![c2.clone(), not(c1.clone())]),
            ),
            Term::new(
                Level::new(1),
                Condition::And(vec![c3.clone(), not(c1.clone()), not(c2)]),
            ),
        ],
        default_level: Level::new(0),
    };
    let cro = re_read
        .value()
        .find_variable(&VariableName::new("Cro").unwrap())
        .expect("the Cro variable");
    assert_eq!(
        cro.update_function(),
        &expected,
        "the exported terms are exactly the disjointed ones"
    );

    // The re-read model equals the disjointed model in every update function.
    let disjointed = model.disjoint_update_functions();
    for variable in disjointed.variables() {
        let other = re_read
            .value()
            .find_variable(variable.identifier())
            .expect("the same variables");
        assert_eq!(
            variable.update_function(),
            other.update_function(),
            "`{}` re-reads as the disjointed function",
            variable.identifier()
        );
    }

    // And the levels are the ones the specification's example intends: at `CI = 0` the first
    // term holds and selects 3; at `CI = 1` only the second holds and selects 2; at `CI = 2`
    // only the third holds and selects 1; otherwise the default 0.
    let selects = |value: u32| {
        let terms = cro.update_function().terms().expect("the terms");
        // The conditions are comparisons and conjunctions of them over `CI`; the first matching
        // term wins, and the default is the level 0.
        terms
            .iter()
            .find(|term| condition_holds_at(term.condition(), value))
            .map_or(0, |term| term.level().value())
    };
    assert_eq!(selects(0), 3);
    assert_eq!(selects(1), 2);
    assert_eq!(selects(2), 1);
    assert_eq!(selects(3), 0);
}

/// Evaluates the fixture's conditions by hand: they are comparisons of `CI` with a constant,
/// negations, and conjunctions of them.
fn condition_holds_at(condition: &Condition, ci: u32) -> bool {
    match condition {
        Condition::Comparison {
            operator, level, ..
        } => match operator {
            ComparisonOperator::Less => ci < level.value(),
            ComparisonOperator::LessOrEqual => ci <= level.value(),
            ComparisonOperator::Equal => ci == level.value(),
            ComparisonOperator::GreaterOrEqual => ci >= level.value(),
            ComparisonOperator::Greater => ci > level.value(),
        },
        Condition::Not(inner) => !condition_holds_at(inner, ci),
        Condition::And(children) => children.iter().all(|child| condition_holds_at(child, ci)),
        Condition::Or(children) => children.iter().any(|child| condition_holds_at(child, ci)),
        Condition::True => true,
        Condition::False => false,
        Condition::Call { .. } => false,
    }
}

/// The specification's identifier rules: a `<ci>` that names an input of the transition
/// represents its `thresholdLevel` (section 3.6.1), so a comparison of it with the threshold
/// itself holds, and a comparison with another number does not. An input without a
/// `thresholdLevel` has no value to represent and is an error.
#[test]
fn ci_naming_an_input_resolves_to_its_threshold_level() {
    let document = document(&format!(
        "{TWO_SPECIES}
  <qual:listOfTransitions>
    <qual:transition>
      <qual:listOfInputs>
        <qual:input qual:id=\"in_signal\" qual:qualitativeSpecies=\"signal\"
                    qual:thresholdLevel=\"1\" qual:transitionEffect=\"none\"/>
      </qual:listOfInputs>
      <qual:listOfOutputs>
        <qual:output qual:qualitativeSpecies=\"target\" qual:transitionEffect=\"assignmentLevel\"/>
      </qual:listOfOutputs>
      <qual:listOfFunctionTerms>
        <qual:defaultTerm qual:resultLevel=\"0\"/>
        <qual:functionTerm qual:resultLevel=\"1\">
          <math xmlns=\"http://www.w3.org/1998/Math/MathML\">
            <apply><eq/><ci>in_signal</ci><cn type=\"integer\">1</cn></apply>
          </math>
        </qual:functionTerm>
        <qual:functionTerm qual:resultLevel=\"2\">
          <math xmlns=\"http://www.w3.org/1998/Math/MathML\">
            <apply><eq/><ci>in_signal</ci><cn type=\"integer\">2</cn></apply>
          </math>
        </qual:functionTerm>
      </qual:listOfFunctionTerms>
    </qual:transition>
  </qual:listOfTransitions>"
    ));
    let conversion = sbml::to_logical(&document).expect("the document reads");
    let target = conversion
        .value()
        .find_variable(&VariableName::new("target").unwrap())
        .expect("the target");
    let terms = target.update_function().terms().expect("the terms");
    // The threshold is 1: the first comparison holds, the second does not.
    assert_eq!(terms[0].level(), Level::new(1));
    assert!(matches!(terms[0].condition(), Condition::True));
    assert_eq!(terms[1].level(), Level::new(2));
    assert!(matches!(terms[1].condition(), Condition::False));
}

/// An input without a `thresholdLevel` carries no value for its identifier (specification
/// section 3.6.1: the threshold "is incorporated into the FunctionTerm using a number"), so a
/// formula that names it is an error.
#[test]
fn ci_naming_an_input_without_a_threshold_is_an_error() {
    let document = document(&format!(
        "{TWO_SPECIES}
  <qual:listOfTransitions>
    <qual:transition>
      <qual:listOfInputs>
        <qual:input qual:id=\"in_signal\" qual:qualitativeSpecies=\"signal\"
                    qual:transitionEffect=\"none\"/>
      </qual:listOfInputs>
      <qual:listOfOutputs>
        <qual:output qual:qualitativeSpecies=\"target\" qual:transitionEffect=\"assignmentLevel\"/>
      </qual:listOfOutputs>
      <qual:listOfFunctionTerms>
        <qual:defaultTerm qual:resultLevel=\"0\"/>
        <qual:functionTerm qual:resultLevel=\"1\">
          <math xmlns=\"http://www.w3.org/1998/Math/MathML\">
            <apply><eq/><ci>in_signal</ci><cn type=\"integer\">1</cn></apply>
          </math>
        </qual:functionTerm>
      </qual:listOfFunctionTerms>
    </qual:transition>
  </qual:listOfTransitions>"
    ));
    let error = sbml::to_logical(&document).expect_err("the input has no threshold");
    assert!(
        error
            .entries()
            .iter()
            .any(|entry| entry.code() == "input-threshold-missing"),
        "the error names the missing threshold: {error}"
    );
}

/// The `consumption` and `production` effects change levels outside the term structure the
/// common model holds; a document with either is refused with its own code.
#[test]
fn consumption_and_production_effects_are_refused() {
    let consumption = document(&format!(
        "{TWO_SPECIES}
  <qual:listOfTransitions>
    <qual:transition>
      <qual:listOfInputs>
        <qual:input qual:qualitativeSpecies=\"signal\" qual:transitionEffect=\"consumption\"/>
      </qual:listOfInputs>
      <qual:listOfOutputs>
        <qual:output qual:qualitativeSpecies=\"target\" qual:transitionEffect=\"assignmentLevel\"/>
      </qual:listOfOutputs>
      <qual:listOfFunctionTerms>
        <qual:defaultTerm qual:resultLevel=\"0\"/>
      </qual:listOfFunctionTerms>
    </qual:transition>
  </qual:listOfTransitions>"
    ));
    let error = sbml::to_logical(&consumption).expect_err("consumption is refused");
    assert!(
        error
            .entries()
            .iter()
            .any(|entry| entry.code() == "consumption-effect"),
        "the error names the effect: {error}"
    );

    let production = document(&format!(
        "{TWO_SPECIES}
  <qual:listOfTransitions>
    <qual:transition>
      <qual:listOfInputs>
        <qual:input qual:qualitativeSpecies=\"signal\" qual:transitionEffect=\"none\"/>
      </qual:listOfInputs>
      <qual:listOfOutputs>
        <qual:output qual:qualitativeSpecies=\"target\" qual:transitionEffect=\"production\"/>
      </qual:listOfOutputs>
      <qual:listOfFunctionTerms>
        <qual:defaultTerm qual:resultLevel=\"0\"/>
      </qual:listOfFunctionTerms>
    </qual:transition>
  </qual:listOfTransitions>"
    ));
    let error = sbml::to_logical(&production).expect_err("production is refused");
    assert!(
        error
            .entries()
            .iter()
            .any(|entry| entry.code() == "production-effect"),
        "the error names the effect: {error}"
    );
}

/// A small multi-valued model survives the round trip: levels, initial levels, names, notes,
/// terms and default come back, the document validates, and the re-read model equals the
/// disjointed one in every variable.
#[test]
fn multi_valued_round_trip_preserves_everything_the_common_model_holds() {
    let document = document(&format!(
        "{TWO_SPECIES}
  <qual:listOfTransitions>
    <qual:transition>
      <qual:notes><body xmlns=\"http://www.w3.org/1999/xhtml\"><p>the target note</p></body></qual:notes>
      <qual:listOfInputs>
        <qual:input qual:qualitativeSpecies=\"signal\" qual:sign=\"negative\"
                    qual:transitionEffect=\"none\"/>
      </qual:listOfInputs>
      <qual:listOfOutputs>
        <qual:output qual:qualitativeSpecies=\"target\" qual:transitionEffect=\"assignmentLevel\"/>
      </qual:listOfOutputs>
      <qual:listOfFunctionTerms>
        <qual:defaultTerm qual:resultLevel=\"0\"/>
        <qual:functionTerm qual:resultLevel=\"2\">
          <math xmlns=\"http://www.w3.org/1998/Math/MathML\">
            <apply><geq/><ci>signal</ci><cn type=\"integer\">1</cn></apply>
          </math>
        </qual:functionTerm>
      </qual:listOfFunctionTerms>
    </qual:transition>
  </qual:listOfTransitions>"
    ));
    let first = sbml::to_logical(&document).expect("the document reads");
    let target = first
        .value()
        .find_variable(&VariableName::new("target").unwrap())
        .expect("the target");
    assert_eq!(target.max_level(), Level::new(2));
    assert_eq!(
        target.annotations().notes(),
        ["the target note"],
        "the transition's note joins the variable's notes"
    );
    let signal = first
        .value()
        .find_variable(&VariableName::new("signal").unwrap())
        .expect("the signal");
    assert!(signal.update_function().is_unknown());

    let conversion =
        sbml::from_logical(first.value(), &ConversionOptions::default()).expect("the model writes");
    let issues = conversion.value().validate().expect("validate");
    let errors: Vec<_> = issues
        .iter()
        .filter(|issue| matches!(issue.severity(), SbmlIssueSeverity::Error))
        .collect();
    assert!(
        errors.is_empty(),
        "the exported document validates: {errors:?}"
    );

    let read = Sbml::read_str(&conversion.value().to_xml_string().expect("serialize")).unwrap();
    let second = sbml::to_logical(&read).expect("the export reads back");
    let disjointed = first.value().disjoint_update_functions();
    for variable in disjointed.variables() {
        let other = second
            .value()
            .find_variable(variable.identifier())
            .expect("the same variables");
        assert_eq!(
            variable,
            other,
            "`{}` survives the round trip",
            variable.identifier()
        );
    }
    // The initial level and the display name of a hand-built model survive too.
    let mut named = LogicalModel::new();
    let mut variable = Variable::new(VariableName::new("x").unwrap());
    variable.set_display_name("Xed");
    variable.set_initial_level(Level::new(1)).unwrap();
    named.add_variable(variable).unwrap();
    let conversion = sbml::from_logical(&named, &ConversionOptions::default()).expect("writes");
    let read = Sbml::read_str(&conversion.value().to_xml_string().unwrap()).unwrap();
    let back = sbml::to_logical(&read).expect("reads back");
    let x = back
        .value()
        .find_variable(&VariableName::new("x").unwrap())
        .expect("x");
    assert_eq!(x.display_name(), Some("Xed"));
    assert_eq!(x.initial_level(), Some(Level::new(1)));
}

/// A species that no transition outputs is an input: its update function is unknown, and the
/// written document keeps it as a species that nothing assigns.
#[test]
fn inputs_survive_the_round_trip() {
    let document = document(&format!(
        "{TWO_SPECIES}
  <qual:listOfTransitions>
    <qual:transition>
      <qual:listOfInputs>
        <qual:input qual:qualitativeSpecies=\"signal\" qual:sign=\"positive\"
                    qual:transitionEffect=\"none\"/>
      </qual:listOfInputs>
      <qual:listOfOutputs>
        <qual:output qual:qualitativeSpecies=\"target\" qual:transitionEffect=\"assignmentLevel\"/>
      </qual:listOfOutputs>
      <qual:listOfFunctionTerms>
        <qual:defaultTerm qual:resultLevel=\"0\"/>
        <qual:functionTerm qual:resultLevel=\"1\">
          <math xmlns=\"http://www.w3.org/1998/Math/MathML\">
            <apply><geq/><ci>signal</ci><cn type=\"integer\">1</cn></apply>
          </math>
        </qual:functionTerm>
      </qual:listOfFunctionTerms>
    </qual:transition>
  </qual:listOfTransitions>"
    ));
    let first = sbml::to_logical(&document).expect("reads");
    let signal = first
        .value()
        .find_variable(&VariableName::new("signal").unwrap())
        .expect("the signal");
    assert!(signal.update_function().is_unknown());
    assert!(
        first
            .value()
            .is_input(&VariableName::new("signal").unwrap())
    );

    let conversion =
        sbml::from_logical(first.value(), &ConversionOptions::default()).expect("writes");
    let read = Sbml::read_str(&conversion.value().to_xml_string().unwrap()).unwrap();
    let second = sbml::to_logical(&read).expect("reads back");
    let signal = second
        .value()
        .find_variable(&VariableName::new("signal").unwrap())
        .expect("the signal");
    assert!(signal.update_function().is_unknown());
    // The regulation survives as the input of the transition.
    assert_eq!(second.value().regulations().len(), 1);
    assert_eq!(second.value().regulations()[0].sign(), Sign::Positive);
}

/// A name that is not a valid SBML identifier is refused by default and rewritten injectively
/// when renaming is allowed.
#[test]
fn invalid_names_are_refused_or_rewritten() {
    let mut model = LogicalModel::new();
    model
        .add_variable(Variable::new(VariableName::new("a b").unwrap()))
        .unwrap();
    let error = sbml::from_logical(&model, &ConversionOptions::default())
        .expect_err("the name is not a valid identifier");
    assert!(
        error
            .entries()
            .iter()
            .any(|entry| entry.code() == "invalid-name"),
        "the error names the name: {error}"
    );

    let options = ConversionOptions::default().with_renaming(Renaming::Allow);
    let conversion = sbml::from_logical(&model, &options).expect("renaming is allowed");
    assert!(codes(conversion.report()).contains(&"renamed".to_owned()));
    let read = Sbml::read_str(&conversion.value().to_xml_string().unwrap()).unwrap();
    let back = sbml::to_logical(&read).expect("reads back");
    assert!(
        back.value()
            .find_variable(&VariableName::new("a_b").unwrap())
            .is_some()
    );
}

/// A species marked `constant` is reported: the common model has no place for the mark, and the
/// variable keeps its level through an unknown update function.
#[test]
fn constant_species_is_reported() {
    let document = document(
        r#"
  <listOfCompartments><compartment id="cell" constant="true"/></listOfCompartments>
  <qual:listOfQualitativeSpecies>
    <qual:qualitativeSpecies qual:id="fixed" qual:compartment="cell" qual:maxLevel="1"
                             qual:constant="true" qual:initialLevel="1"/>
  </qual:listOfQualitativeSpecies>"#,
    );
    let conversion = sbml::to_logical(&document).expect("reads");
    assert!(codes(conversion.report()).contains(&"constant-species".to_owned()));
    let fixed = conversion
        .value()
        .find_variable(&VariableName::new("fixed").unwrap())
        .expect("the species");
    assert!(fixed.update_function().is_unknown());
    assert_eq!(fixed.initial_level(), Some(Level::new(1)));
}

/// A species that more than one transition with terms outputs: the first one wins and the rest
/// are reported.
#[test]
fn several_transitions_per_species_keep_the_first_and_report() {
    let document = document(&format!(
        "{TWO_SPECIES}
  <qual:listOfTransitions>
    <qual:transition>
      <qual:listOfInputs>
        <qual:input qual:qualitativeSpecies=\"signal\" qual:transitionEffect=\"none\"/>
      </qual:listOfInputs>
      <qual:listOfOutputs>
        <qual:output qual:qualitativeSpecies=\"target\" qual:transitionEffect=\"assignmentLevel\"/>
      </qual:listOfOutputs>
      <qual:listOfFunctionTerms>
        <qual:defaultTerm qual:resultLevel=\"0\"/>
        <qual:functionTerm qual:resultLevel=\"1\">
          <math xmlns=\"http://www.w3.org/1998/Math/MathML\">
            <apply><geq/><ci>signal</ci><cn type=\"integer\">1</cn></apply>
          </math>
        </qual:functionTerm>
      </qual:listOfFunctionTerms>
    </qual:transition>
    <qual:transition>
      <qual:listOfInputs/>
      <qual:listOfOutputs>
        <qual:output qual:qualitativeSpecies=\"target\" qual:transitionEffect=\"assignmentLevel\"/>
      </qual:listOfOutputs>
      <qual:listOfFunctionTerms>
        <qual:defaultTerm qual:resultLevel=\"0\"/>
        <qual:functionTerm qual:resultLevel=\"2\">
          <math xmlns=\"http://www.w3.org/1998/Math/MathML\">
            <apply><geq/><ci>signal</ci><cn type=\"integer\">1</cn></apply>
          </math>
        </qual:functionTerm>
      </qual:listOfFunctionTerms>
    </qual:transition>
  </qual:listOfTransitions>"
    ));
    let conversion = sbml::to_logical(&document).expect("reads");
    assert!(codes(conversion.report()).contains(&"multiple-transitions".to_owned()));
    let target = conversion
        .value()
        .find_variable(&VariableName::new("target").unwrap())
        .expect("the target");
    let terms = target.update_function().terms().expect("the terms");
    assert_eq!(terms[0].level(), Level::new(1), "the first transition wins");
}

/// A condition can nest as deeply as the model holds it, and no build may overflow the stack: a
/// chain of a hundred thousand negations is written and read back on the default stack.
#[test]
fn a_deep_condition_chain_does_not_overflow_the_stack() {
    let x = VariableName::new("x").unwrap();
    let mut condition =
        Condition::comparison(x.clone(), ComparisonOperator::GreaterOrEqual, Level::new(1));
    for _ in 0..100_000 {
        condition = Condition::Not(Box::new(condition));
    }
    let mut model = LogicalModel::new();
    let mut variable = Variable::new(x);
    variable
        .set_update_function(UpdateFunction::Specified {
            terms: vec![Term::new(Level::new(1), condition)],
            default_level: Level::new(0),
        })
        .unwrap();
    model.add_variable(variable).unwrap();

    let conversion = sbml::from_logical(&model, &ConversionOptions::default()).expect("writes");
    let read = Sbml::read_str(&conversion.value().to_xml_string().unwrap()).unwrap();
    let back = sbml::to_logical(&read).expect("reads back");
    let x = back
        .value()
        .find_variable(&VariableName::new("x").unwrap())
        .expect("x");
    assert_eq!(
        x.update_function(),
        model.variables()[0].update_function(),
        "the deep chain survives"
    );
}

/// A regulation whose target has no update function has no transition to attach it to, and is
/// reported; a regulation with a threshold or an essentiality is reported as well.
#[test]
fn unattachable_regulations_and_metadata_are_reported() {
    let a = VariableName::new("a").unwrap();
    let b = VariableName::new("b").unwrap();
    let mut model = LogicalModel::new();
    let mut a_variable = Variable::new(a.clone());
    a_variable.set_max_level(Level::new(3)).unwrap();
    model.add_variable(a_variable).unwrap();
    let mut b_variable = Variable::new(b.clone());
    b_variable.set_max_level(Level::new(3)).unwrap();
    model.add_variable(b_variable).unwrap();
    model
        .add_regulation(
            Regulation::new(a, b.clone())
                .with_sign(Sign::Negative)
                .with_threshold(Level::new(2)),
        )
        .unwrap();
    // `b` has no update function: the regulation has nowhere to go, and its threshold has no
    // attribute either.
    let conversion = sbml::from_logical(&model, &ConversionOptions::default()).expect("writes");
    let codes = codes(conversion.report());
    assert!(
        codes.contains(&"regulation-dropped".to_owned()),
        "{codes:?}"
    );
    assert!(codes.contains(&"threshold-dropped".to_owned()), "{codes:?}");
}

/// One transition with several outputs: the specification says the referenced species share the
/// same regulators and the same logical rule, and every output species gets the transition's
/// terms.
#[test]
fn several_outputs_of_one_transition_share_the_rule() {
    let document = document(
        r#"
  <listOfCompartments><compartment id="cell" constant="true"/></listOfCompartments>
  <qual:listOfQualitativeSpecies>
    <qual:qualitativeSpecies qual:id="a" qual:compartment="cell" qual:maxLevel="1"
                             qual:constant="false"/>
    <qual:qualitativeSpecies qual:id="b" qual:compartment="cell" qual:maxLevel="1"
                             qual:constant="false"/>
    <qual:qualitativeSpecies qual:id="c" qual:compartment="cell" qual:maxLevel="1"
                             qual:constant="false"/>
  </qual:listOfQualitativeSpecies>
  <qual:listOfTransitions>
    <qual:transition>
      <qual:listOfInputs>
        <qual:input qual:qualitativeSpecies="a" qual:transitionEffect="none"/>
      </qual:listOfInputs>
      <qual:listOfOutputs>
        <qual:output qual:qualitativeSpecies="b" qual:transitionEffect="assignmentLevel"/>
        <qual:output qual:qualitativeSpecies="c" qual:transitionEffect="assignmentLevel"/>
      </qual:listOfOutputs>
      <qual:listOfFunctionTerms>
        <qual:defaultTerm qual:resultLevel="0"/>
        <qual:functionTerm qual:resultLevel="1">
          <math xmlns="http://www.w3.org/1998/Math/MathML">
            <apply><geq/><ci>a</ci><cn type="integer">1</cn></apply>
          </math>
        </qual:functionTerm>
      </qual:listOfFunctionTerms>
    </qual:transition>
  </qual:listOfTransitions>"#,
    );
    let conversion = sbml::to_logical(&document).expect("reads");
    for name in ["b", "c"] {
        let variable = conversion
            .value()
            .find_variable(&VariableName::new(name).unwrap())
            .expect("the species");
        let terms = variable.update_function().terms().expect("the terms");
        assert_eq!(terms.len(), 1, "`{name}` carries the shared rule");
        assert_eq!(terms[0].level(), Level::new(1));
    }
    // Both outputs regulate-referenced: the input `a` is one regulation of each.
    assert_eq!(conversion.value().regulations().len(), 2);
}
