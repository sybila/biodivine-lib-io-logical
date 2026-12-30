//! Tests of the conversions. This module has the functions that they share; the tests of each format
//! are in the other modules.

mod aeon;
mod bma;
mod bnet;
mod booleannet;
mod ginsim;
mod maboss;
mod sbml;
mod tabular_qual;

use super::{name, selected, states};
use crate::{
    Annotation, ComparisonOperator, Condition, Conversion, ConversionError, ConversionOptions,
    Dynamics, Level, LevelExpression, LogicalModel, Person, Property, Regulation, Renaming,
    ReportEntry,
};

/// The options that allow every change.
fn permissive() -> ConversionOptions {
    ConversionOptions::default()
        .with_dynamics(Dynamics::Change)
        .with_renaming(Renaming::Allow)
}

fn describe(entries: &[ReportEntry]) -> Vec<String> {
    entries.iter().map(ToString::to_string).collect()
}

/// The report of a successful conversion.
fn report<T>(result: Result<Conversion<T>, ConversionError>) -> Vec<String> {
    let conversion = result.unwrap_or_else(|error| panic!("{error}"));
    describe(conversion.report())
}

/// The reasons why a conversion failed.
fn reasons<T>(result: Result<Conversion<T>, ConversionError>) -> Vec<String> {
    describe(result.err().expect("the conversion fails").reasons())
}

/// Checks that the variables of `original` are updated in the same way in both models.
fn assert_same_behavior(original: &LogicalModel, converted: &LogicalModel) {
    assert_eq!(original.variables().len(), converted.variables().len());
    for state in states(original) {
        for variable in original.variables() {
            let same = converted.find_variable(variable.name()).expect("it exists");
            let [expected, actual] = [variable, same].map(|it| selected(it, &state));
            assert_eq!(actual, expected, "{original:#?}\n{converted:#?}");
        }
    }
}

/// Adds everything that Boolean text formats cannot express.
fn add_descriptions(model: &mut LogicalModel) {
    let variable = &mut model.variables[0];
    variable.set_display_name(Some("Gene A".to_owned()));
    variable.set_initial_level(Some(Level::ONE)).unwrap();
    let note = "note".to_owned();
    variable.annotations_mut().notes.push(note.clone());
    let annotations = model.annotations_mut();
    annotations.links.push(Annotation::new("is", "x"));
    annotations.properties.push(Property::new(["key"], "value"));
    model.history_mut().creators.push(Person::default());
    model.history_mut().modified = Some(note);
    model.set_name(Some("Model".to_owned()));
}

/// Checks the errors that all Boolean formats have in common.
fn check_common_errors<T>(
    convert: impl Fn(&LogicalModel, &ConversionOptions) -> Result<Conversion<T>, ConversionError>,
) {
    let strict = ConversionOptions::default();
    let high = super::model(&[("x", 2, None), ("a b", 1, None), ("y", 100, None)]);
    assert_eq!(
        reasons(convert(&high, &strict)),
        [
            "`x`: the variable has levels up to 2, but the format is Boolean \
             [multi-valued-variable]",
            "`y`: the variable has levels up to 100, but the format is Boolean \
             [multi-valued-variable]",
        ]
    );
    assert!(convert(&high, &permissive()).is_ok());

    let names = super::model(&[("a b", 1, None)]);
    let expected = "`a b`: the format does not allow this name [invalid-name]";
    assert_eq!(reasons(convert(&names, &strict)), [expected]);

    let function = super::function(&[(1, super::at_least("u", 1))], 0);
    let unknown = super::model(&[("a", 1, Some(function))]);
    let expected = "`a`: the update function of `a` uses `u`, which is not in the model \
                    [unknown-variable]";
    assert_eq!(reasons(convert(&unknown, &strict)), [expected]);

    // The depth of the function is too large.
    let [a, b] = ["a", "b"].map(|name| super::at_least(name, 1));
    let nest = |inner: Condition, _| Condition::and([a.clone(), Condition::or([b.clone(), inner])]);
    let function = super::function(&[(1, (0..260).fold(!a.clone(), nest))], 0);
    let deep = super::model(&[("a", 1, None), ("b", 1, None), ("c", 1, Some(function))]);
    let error = convert(&deep, &strict).err().expect("it is too deep");
    assert_eq!(error.reasons()[0].code(), "function-not-expressible");
    assert_eq!(error.reasons()[0].variable(), Some(&name("c")));
}

/// Checks that a format without uninterpreted functions reports each missing update function. The new
/// functions of the Boolean encoding are not mentioned.
fn check_missing_functions<T>(
    convert: impl Fn(&LogicalModel, &ConversionOptions) -> Result<Conversion<T>, ConversionError>,
) {
    for max_level in [1, 2] {
        let mut model = super::model(&[("x", max_level, None), ("a", 1, None)]);
        add_regulation(&mut model, "x", "a");
        let expected = "`a`: the variable is regulated, but it has no update function \
                        [missing-update-function]";
        assert_eq!(reasons(convert(&model, &permissive())), [expected]);
    }
    let mut model = super::model(&[("a b", 1, None)]);
    add_regulation(&mut model, "a b", "a b");
    let expected = [
        "`a b`: the variable is regulated, but it has no update function \
         [missing-update-function]",
        "`a b`: the format does not allow this name [invalid-name]",
    ];
    let options = ConversionOptions::default();
    assert_eq!(reasons(convert(&model, &options)), expected);
}

/// A function with the highest depth that the formats allow.
fn deepest_function(open: &str, close: &str) -> String {
    let depth = biodivine_lib_io_core::Expression::MAX_DEPTH - 1;
    format!("{}a{}", open.repeat(depth), close.repeat(depth))
}

fn codes(entries: &[ReportEntry]) -> Vec<&str> {
    entries.iter().map(ReportEntry::code).collect()
}

/// Checks the errors that the multi-valued formats have in common.
/// A model in which `a` has 400 large terms with the given levels. Each of them holds in some states
/// of all earlier ones, but also in other states.
fn model_with_overlaps(level: impl Fn(u32) -> u32) -> LogicalModel {
    let names: Vec<_> = (0..400).map(|it| format!("x{it}")).collect();
    let condition = |name: &String| {
        let repeated = (0..30).map(|_| super::at_least("y", 1));
        let either = Condition::or(repeated.chain([super::at_least("z", 1)]));
        Condition::and([super::at_least(name, 1), either])
    };
    let terms = (0..).zip(&names);
    let terms: Vec<_> = terms
        .map(|(index, name)| (level(index), condition(name)))
        .collect();
    let function = super::function(&terms, 0);
    let mut variables = vec![("a", 2, Some(function)), ("y", 1, None), ("z", 1, None)];
    variables.extend(names.iter().map(|name| (name.as_str(), 1, None)));
    super::model(&variables)
}

fn check_multi_valued_errors<T: std::fmt::Debug>(
    convert: impl Fn(&LogicalModel, &ConversionOptions) -> Result<Conversion<T>, ConversionError>,
) {
    let strict = ConversionOptions::default();
    let function = super::function(&[(1, super::call("f", &[]))], 0);
    let calls = super::model(&[("a", 1, Some(function))]);
    let expected = "`a`: the format has no uninterpreted functions, such as `f` \
                    [function-not-expressible]";
    assert_eq!(reasons(convert(&calls, &strict)), [expected]);

    let function = super::function(&[(1, super::at_least("u", 1))], 0);
    let unknown = super::model(&[("a b", 1, Some(function))]);
    let error = convert(&unknown, &strict).unwrap_err();
    assert_eq!(codes(error.reasons()), ["unknown-variable"]);

    // The conditions are too large when each one is repeated in all others.
    let large = model_with_overlaps(|index| index % 2 + 1);
    let error = convert(&large, &strict).unwrap_err();
    assert_eq!(codes(error.reasons()), ["function-too-large"]);

    let terms = [(1, super::at_least("a", 1)), (2, super::at_least("a", 2))];
    let overlapping = super::model(&[("a", 2, Some(super::function(&terms, 0)))]);
    let trigger = cancel_this::CancelAtomic::new();
    trigger.cancel();
    let error: cancel_this::Cancellable<_> =
        cancel_this::on_trigger(trigger, || Ok(convert(&overlapping, &strict)));
    let error = error.expect("the conversion handles it").unwrap_err();
    assert_eq!(codes(error.reasons()), ["cancelled"]);
}

/// A function of `a` that is as deep as the formats allow, and that cannot be simplified.
fn deepest_mixed_function() -> String {
    let depth = biodivine_lib_io_core::Expression::MAX_DEPTH / 2 - 1;
    format!("{}a{}", "!(a & ".repeat(depth), ")".repeat(depth))
}

/// Adds a regulation that does not have any details.
fn add_regulation(model: &mut LogicalModel, source: &str, target: &str) {
    let regulation = Regulation::new(name(source), name(target));
    model.add_regulation(regulation).unwrap();
}

/// Checks level expressions that are not variables, for the formats with multi-valued variables.
fn check_level_expressions<T>(
    convert: impl Fn(&LogicalModel, &ConversionOptions) -> Result<Conversion<T>, ConversionError>,
) {
    let write = |expression: LevelExpression| {
        // Unlike the method, this does not simplify the condition.
        let condition = Condition::Comparison {
            expression,
            operator: ComparisonOperator::Equal,
            level: Level::ONE,
        };
        let a = super::function(&[(1, condition)], 0);
        let model = super::model(&[("a", 1, Some(a)), ("x", 2, None)]);
        convert(&model, &permissive())
    };
    // The variable `x` is used only as an argument.
    let call = write(LevelExpression::call(
        super::function_name("m"),
        [name("x").into(), name("a").into()],
    ));
    let expected = "`a`: the format has no uninterpreted functions, such as `m` \
                    [function-not-expressible]";
    assert_eq!(reasons(call), [expected]);
    assert!(write(super::at_least("x", 2).into()).is_ok());
}
