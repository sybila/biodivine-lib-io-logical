use super::random::Random;
use super::{
    at_least, call, equal, evaluate, function, function_name, model, name, selected, states,
};
use crate::{
    Annotation, Annotations, Condition, Essentiality, FunctionName, FunctionSymbol, Level,
    LevelKind, LogicalModel, ModelError, Property, Regulation, Sign, UpdateFunction, Variable,
};
use std::collections::BTreeMap;

fn too_high(kind: LevelKind, level: u32, maximum: u32) -> ModelError {
    ModelError::LevelTooHigh {
        kind,
        level: Level::new(level),
        maximum: Level::new(maximum),
    }
}

#[test]
fn conditions_are_simplified() {
    let [a, b, c] = ["a", "b", "c"].map(|name| at_least(name, 1));
    let nested = Condition::and([a.clone(), Condition::and([b.clone(), c.clone()])]);
    assert_eq!(
        nested,
        Condition::And(vec![a.clone(), b.clone(), c.clone()])
    );
    assert_eq!(nested.children().len(), 3);
    let nested = Condition::or([Condition::or([a.clone(), b.clone()]), c.clone()]);
    assert_eq!(nested, Condition::Or(vec![a.clone(), b.clone(), c]));

    assert_eq!(Condition::and([]), Condition::True);
    assert_eq!(Condition::or([]), Condition::False);
    assert_eq!(Condition::and([Condition::True, a.clone()]), a);
    assert_eq!(Condition::or([a.clone(), Condition::False]), a);
    assert_eq!(
        Condition::and([a.clone(), Condition::False]),
        Condition::False
    );
    assert_eq!(Condition::or([Condition::True, a.clone()]), Condition::True);
    assert_eq!(!!a.clone(), a);
    assert_eq!(!Condition::True, Condition::False);
    assert_eq!(!Condition::False, Condition::True);
    assert_eq!((!a.clone()).children(), [a]);
    // The arguments of a function are not parts of the condition.
    assert_eq!(call("f", std::slice::from_ref(&b)).children(), []);
}

#[test]
fn comparisons_of_conditions_are_simplified() {
    use crate::ComparisonOperator::{Equal, Less, LessOrEqual};
    let a = at_least("a", 1);
    let compare = |operator, level| Condition::comparison(a.clone(), operator, Level::new(level));
    assert_eq!(compare(Equal, 1), a);
    assert_eq!(compare(Less, 1), !a.clone());
    assert_eq!(compare(LessOrEqual, 1), Condition::True);
    assert_eq!(compare(Equal, 2), Condition::False);
}

#[test]
fn a_function_can_select_the_value_of_an_expression() {
    let function = UpdateFunction::from_expression(name("x"), Level::new(2)).unwrap();
    let expected = super::function(&[(2, at_least("x", 2)), (1, equal("x", 1))], 0);
    assert_eq!(function, expected);
    for level in 1..=2 {
        let condition = function.selects_at_least(Level::new(level));
        assert_eq!(condition, at_least("x", level));
    }
    assert_eq!(function.selects_at_least(Level::ZERO), Condition::True);
    assert_eq!(function.selects_at_least(Level::new(3)), Condition::False);
    let constant = UpdateFunction::from_expression(name("x"), Level::ZERO).unwrap();
    assert_eq!(constant, super::function(&[], 0));
    let error = UpdateFunction::from_expression(name("x"), Level::new(u32::MAX));
    assert_eq!(error, Err(too_high(LevelKind::Maximum, u32::MAX, 100)));
}

#[test]
fn a_function_is_expressed_as_conditions() {
    for seed in 0..200 {
        let model = Random::new(seed).model();
        for variable in model.variables() {
            let Some(function) = variable.update_function() else {
                continue;
            };
            for level in 0..=variable.max_level().value() + 1 {
                let level = Level::new(level);
                let condition = function.selects_at_least(level);
                for state in states(&model) {
                    let expected = selected(variable, &state) >= level;
                    assert_eq!(evaluate(&condition, &state), expected);
                }
            }
        }
    }
    let [a, b, c] = ["a", "b", "c"].map(|name| at_least(name, 1));
    let function = function(&[(1, a.clone()), (0, b.clone()), (0, c.clone())], 1);
    let otherwise = !Condition::or([b, c]);
    let expected = Condition::or([a, otherwise]);
    assert_eq!(function.selects_at_least(Level::ONE), expected);
}

#[test]
fn functions_with_many_terms_are_not_deep() {
    fn depth(condition: &Condition) -> usize {
        1 + condition.children().iter().map(depth).max().unwrap_or(0)
    }
    // The first term for the level of `x` gives the parity of the level.
    let terms: Vec<_> = (0..1000)
        .map(|level| (level % 2, equal("x", level)))
        .collect();
    let function = function(&terms, 1);
    let condition = function.selects_at_least(Level::ONE);
    assert!(depth(&condition) < 60);
    for level in 0..=1000 {
        let state = [(name("x"), Level::new(level))].into();
        assert_eq!(
            evaluate(&condition, &state),
            level % 2 == 1 || level == 1000
        );
    }
}

#[test]
fn levels_of_a_variable_are_consistent() {
    let mut variable = Variable::new(name("x"));
    assert_eq!(
        variable.set_initial_level(Some(Level::new(2))),
        Err(too_high(LevelKind::Initial, 2, 1))
    );
    for function in [
        function(&[(2, Condition::True)], 0),
        function(&[(0, Condition::True)], 2),
    ] {
        assert_eq!(
            variable.set_update_function(Some(function.clone())),
            Err(too_high(LevelKind::Function, 2, 1))
        );
        let mut variable = variable.clone();
        variable.set_max_level(Level::new(2)).unwrap();
        variable.set_update_function(Some(function)).unwrap();
        assert_eq!(
            variable.set_max_level(Level::ONE),
            Err(too_high(LevelKind::Function, 2, 1))
        );
    }
    variable.set_max_level(Level::new(2)).unwrap();
    variable.set_initial_level(Some(Level::new(2))).unwrap();
    assert_eq!(
        variable.set_max_level(Level::ONE),
        Err(too_high(LevelKind::Initial, 2, 1))
    );
    assert_eq!(
        variable.set_max_level(Level::new(101)),
        Err(too_high(LevelKind::Maximum, 101, 100))
    );
    variable.set_initial_level(None).unwrap();
    variable.set_max_level(Level::ZERO).unwrap();
}

#[test]
fn variables_are_added_and_removed() {
    let mut model = model(&[("b", 1, None), ("a", 1, None), ("c", 1, None)]);
    let error = model.add_variable(Variable::new(name("a"))).unwrap_err();
    assert_eq!(error.to_string(), "the model already has a variable `a`");
    for (source, target) in [("a", "b"), ("b", "c"), ("c", "a"), ("c", "b")] {
        let regulation = Regulation::new(name(source), name(target));
        model.add_regulation(regulation).unwrap();
    }
    let removed = model.remove_variable(&name("a")).unwrap();
    assert_eq!(removed.name(), &name("a"));
    assert_eq!(model.remove_variable(&name("a")), None);
    let names: Vec<_> = model
        .variables()
        .iter()
        .map(|it| it.name().as_str())
        .collect();
    assert_eq!(names, ["b", "c"]);
    let describe = |it: &Regulation| format!("{} -> {}", it.source(), it.target());
    let regulations: Vec<_> = model.regulations().iter().map(describe).collect();
    assert_eq!(regulations, ["b -> c", "c -> b"]);
    let (b, c) = (name("b"), name("c"));
    assert!(model.remove_regulation(&b, &c).is_some());
    assert_eq!(model.remove_regulation(&b, &c), None);
    assert_eq!(model.regulations_of(&name("b")).count(), 1);
    assert_eq!(model.regulations_of(&name("c")).count(), 0);
    let error = model.set_update_function(&name("a"), None).unwrap_err();
    assert_eq!(error.to_string(), "the model has no variable `a`");
}

#[test]
fn regulations_are_checked() {
    let mut model = model(&[("a", 2, None), ("b", 1, None)]);
    let regulation = |source: &str, target: &str| Regulation::new(name(source), name(target));
    for (source, target) in [("a", "c"), ("c", "a")] {
        let error = model.add_regulation(regulation(source, target));
        assert_eq!(error, Err(ModelError::UnknownVariable { name: name("c") }));
    }
    let valid = regulation("a", "b")
        .with_sign(Sign::Dual)
        .with_essentiality(Essentiality::Essential);
    model.add_regulation(valid.clone()).unwrap();
    assert_eq!(model.regulations(), std::slice::from_ref(&valid));
    assert_eq!(valid.sign(), Sign::Dual);
    assert_eq!(valid.essentiality(), Essentiality::Essential);
}

#[test]
fn regulations_have_different_variables() {
    let mut model = model(&[("a", 2, None), ("b", 1, None)]);
    let (a, b) = (name("a"), name("b"));
    let forward = Regulation::new(a.clone(), b.clone()).with_sign(Sign::Positive);
    let back = Regulation::new(b.clone(), a.clone());
    model.add_regulation(forward.clone()).unwrap();
    model.add_regulation(back.clone()).unwrap();
    // The sign is not important.
    let again = forward.clone().with_sign(Sign::Negative);
    let error = model.add_regulation(again).unwrap_err();
    let message = "the model already has a regulation of `b` by `a`";
    assert_eq!(error.to_string(), message);
    assert_eq!(model.regulations(), [forward.clone(), back]);
    assert_eq!(model.find_regulation(&a, &b), Some(&forward));
    assert_eq!(model.find_regulation(&a, &a), None);
}

#[test]
fn variables_are_renamed_everywhere() {
    let a = UpdateFunction::boolean(Condition::and([!at_least("a", 1), equal("b", 0)]));
    let b = UpdateFunction::boolean(call("a", &[at_least("a", 1)]));
    let mut model = model(&[("a", 1, Some(a)), ("b", 1, Some(b))]);
    model
        .add_regulation(Regulation::new(name("a"), name("b")))
        .unwrap();
    let names = |pairs: &[(&str, &str)]| -> BTreeMap<_, _> {
        pairs
            .iter()
            .map(|(old, new)| (name(old), name(new)))
            .collect()
    };
    let original = model.clone();
    let error = model.rename_variables(&names(&[("a", "b")])).unwrap_err();
    assert_eq!(error, ModelError::DuplicateVariable { name: name("b") });
    assert_eq!(model, original);

    // The names are exchanged. The name of the function is not changed.
    model
        .rename_variables(&names(&[("a", "b"), ("b", "a")]))
        .unwrap();
    let b = UpdateFunction::boolean(Condition::and([!at_least("b", 1), equal("a", 0)]));
    let a = UpdateFunction::boolean(call("a", &[at_least("b", 1)]));
    let mut expected = super::model(&[("b", 1, Some(b)), ("a", 1, Some(a))]);
    expected
        .add_regulation(Regulation::new(name("b"), name("a")))
        .unwrap();
    assert_eq!(model, expected);
}

#[test]
fn functions_are_renamed_everywhere() {
    let create = |f: &str, g: &str| {
        // The variable `f` is not a function.
        let function = UpdateFunction::boolean(!call(f, &[call(g, &[]), at_least("f", 1)]));
        model(&[("f", 1, Some(function))])
    };
    let names = |pairs: &[(&str, &str)]| -> BTreeMap<_, _> {
        let pairs = pairs.iter();
        let pairs = pairs.map(|(old, new)| (function_name(old), function_name(new)));
        pairs.collect()
    };
    let mut model = create("f", "g");
    let error = model.rename_functions(&names(&[("f", "g")])).unwrap_err();
    let name = function_name("g");
    assert_eq!(error, ModelError::DuplicateFunction { name });
    assert_eq!(model, create("f", "g"));
    model
        .rename_functions(&names(&[("f", "g"), ("g", "f")]))
        .unwrap();
    assert_eq!(model, create("g", "f"));
}

#[test]
fn functions_are_declared_once() {
    let b = UpdateFunction::boolean(!call("f", &[call("g", &[])]));
    let mut model = model(&[("a", 1, None), ("b", 1, Some(b))]);
    model.turn_unknown_constants_into_inputs();
    let [f, g] = [("f", 1), ("g", 0)]
        .map(|(name, arity)| FunctionSymbol::boolean(function_name(name), arity));
    assert_eq!(model.functions(), [f.clone(), g.clone()]);
    assert_eq!(model.find_function(&function_name("g")), Some(&g));
    assert_eq!(model.boolean_encoding().functions(), model.functions());

    let error = model.add_function(FunctionSymbol::boolean(function_name("f"), 3));
    let name = function_name("f");
    assert_eq!(error, Err(ModelError::DuplicateFunction { name }));
    assert_eq!(model.remove_function(&function_name("f")), Some(f));
    assert_eq!(model.remove_function(&function_name("f")), None);
    assert_eq!(model.functions(), [g]);
    assert_eq!(FunctionName::new(""), Err(ModelError::EmptyName));
    let error = FunctionSymbol::new(function_name("f"), [Level::new(101)], Level::ONE);
    assert_eq!(error, Err(too_high(LevelKind::Maximum, 101, 100)));

    // The update function of `b` uses `f` and `g`.
    let specified = model.variables().iter().map(Variable::is_fully_specified);
    assert_eq!(specified.collect::<Vec<_>>(), [true, false]);
    assert!(!model.is_fully_specified());
}

#[test]
fn unknown_constants_can_be_inputs() {
    let mut model = model(&[("x", 2, None), ("y", 1, None), ("z", 0, None)]);
    let regulation = |source, target| Regulation::new(name(source), name(target));
    let inessential =
        |source, target| regulation(source, target).with_essentiality(Essentiality::Inessential);
    model.add_regulation(regulation("x", "y")).unwrap();
    model.add_regulation(inessential("y", "x")).unwrap();
    let original = model.clone();
    model.add_regulation(inessential("x", "x")).unwrap();
    for variable in model.variables() {
        assert!(!variable.is_fully_specified() && !variable.is_input());
    }

    model.turn_unknown_constants_into_inputs();
    // The variable `y` has a regulator, so it is not a constant.
    let inputs = model.variables().iter().map(Variable::is_input);
    assert_eq!(inputs.collect::<Vec<_>>(), [true, false, true]);
    let specified = model.variables().iter().map(Variable::is_fully_specified);
    assert_eq!(specified.collect::<Vec<_>>(), [true, false, true]);
    assert!(!model.is_fully_specified() && LogicalModel::new().is_fully_specified());
    assert_eq!(model.validate(), Ok(vec![]));
    // An input depends on itself.
    assert_eq!(model.regulations(), original.regulations());
    for state in states(&model) {
        for variable in [&model.variables()[0], &model.variables()[2]] {
            assert_eq!(selected(variable, &state), state[variable.name()]);
        }
    }
    model.add_regulation(regulation("x", "x")).unwrap();
    model.turn_inputs_into_unknown_constants();
    assert_eq!(model, original);
}

#[test]
fn values_have_a_text_form() {
    use crate::ComparisonOperator::{Equal, Greater, GreaterOrEqual, Less, LessOrEqual};
    let operators = [Less, LessOrEqual, Equal, GreaterOrEqual, Greater];
    assert_eq!(
        operators.map(|it| it.to_string()),
        ["<", "<=", "=", ">=", ">"]
    );
    use LevelKind::{Function, Initial, Maximum};
    assert_eq!(
        [Maximum, Initial, Function].map(|it| it.to_string()),
        [
            "maximum level",
            "initial level",
            "level in the update function",
        ]
    );
    let link = Annotation::new("is", "x");
    assert_eq!((link.qualifier(), link.resource()), ("is", "x"));
}

#[test]
fn models_and_their_parts_have_annotations() {
    let mut model = model(&[("x", 1, None)]);
    assert!(model.annotations().is_empty());
    assert_eq!(model.name(), None);
    model.set_name(Some("A model".to_owned()));
    assert_eq!(model.name(), Some("A model"));
    assert!(model.history().is_empty());
    model.history_mut().created = Some("2020-01-01".to_owned());
    assert!(!model.history().is_empty());
    assert!(model.annotations().is_empty());
    model.annotations_mut().notes.push("note".to_owned());
    assert!(!model.annotations().is_empty());
    let x = name("x");
    let annotations = model.variable_annotations_mut(&x).unwrap();
    annotations.notes.push("note".to_owned());
    let property = Property::new(["layout", "a"], "10,20");
    annotations.properties.push(property.clone());
    model.set_display_name(&x, Some("X".to_owned())).unwrap();
    assert_eq!(model.variable_annotations_mut(&name("y")), None);
    assert_eq!(
        model.set_display_name(&name("y"), None),
        Err(ModelError::UnknownVariable { name: name("y") })
    );
    assert_eq!(
        model.set_max_level(&name("y"), 2),
        Err(ModelError::UnknownVariable { name: name("y") })
    );
    assert_eq!(
        model.set_initial_level(&name("y"), Some(Level::ONE)),
        Err(ModelError::UnknownVariable { name: name("y") })
    );
    model.set_max_level(&x, 2).unwrap();
    model.set_initial_level(&x, Some(Level::new(2))).unwrap();
    assert_eq!(model.variables()[0].max_level(), Level::new(2));
    assert_eq!(model.variables()[0].initial_level(), Some(Level::new(2)));
    assert_eq!(model.variables()[0].annotations().notes, ["note"]);
    assert_eq!(model.variables()[0].annotations().properties, [property]);
    assert_eq!(model.variables()[0].display_name(), Some("X"));
    assert_eq!(
        Annotations::new(),
        LogicalModel::new().annotations().clone()
    );

    let regulation = Regulation::new(x.clone(), x.clone());
    model.add_regulation(regulation).unwrap();
    let annotations = model.regulation_annotations_mut(&x, &x).unwrap();
    annotations.notes.push("binds the promoter".to_owned());
    assert_eq!(model.regulation_annotations_mut(&x, &name("y")), None);
    let new_names = BTreeMap::from([(name("x"), name("y"))]);
    model.rename_variables(&new_names).unwrap();
    let regulation = &model.regulations()[0];
    assert_eq!(regulation.source(), &name("y"));
    assert_eq!(regulation.annotations().notes, ["binds the promoter"]);

    let f = function_name("f");
    model
        .add_function(FunctionSymbol::boolean(f.clone(), 1))
        .unwrap();
    let annotations = model.function_annotations_mut(&f).unwrap();
    annotations.notes.push("a cofactor".to_owned());
    assert_eq!(model.functions()[0].annotations().notes, ["a cofactor"]);
    assert_eq!(model.function_annotations_mut(&function_name("g")), None);
}

#[test]
fn names_cannot_be_empty() {
    assert_eq!(
        "".parse::<crate::VariableName>(),
        Err(ModelError::EmptyName)
    );
    assert_eq!("a b".parse(), Ok(name("a b")));
    assert_eq!(name("a b").to_string(), "a b");
}
