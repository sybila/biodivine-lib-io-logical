//! The round-trip guarantee of 3.3: for every model `m`, `parse(m.to_string()) == m`.

use biodivine_lib_io_aeon::{
    AeonModel, Annotation, Regulation, Sign, UpdateFunction, VariableName,
};
use biodivine_lib_io_core::{Expression, Span};

fn id(name: &str) -> Expression {
    Expression::identifier(name, Span::new(0, name.len()))
}

fn check_round_trip(source: &str) {
    let model = AeonModel::parse(source)
        .unwrap_or_else(|error| panic!("`{source:?}` must parse: {}", error.first()))
        .into_value();
    let printed = model.to_string();
    let again = AeonModel::parse(&printed)
        .unwrap_or_else(|error| panic!("the printing `{printed:?}` must parse: {}", error.first()))
        .into_value();
    assert_eq!(
        again, model,
        "the round trip of {source:?} gave a different model"
    );
    // Printing is canonical: printing the printing changes nothing.
    assert_eq!(again.to_string(), printed);
}

#[test]
fn round_trip_of_varied_models() {
    let sources = [
        "",
        "\n",
        "\n\n",
        "a -> b\n",
        "a -| b\nb -?? c\nc ->? a\n",
        "$a: b & !c | a{1} & β\n",
        "# a comment\n#! layout : a : 1,2\na -> b\n$b: a\n# another\n",
        "  a   ->   b  \n  $a:   b  \n",
        "$a: p(a, b) & !q()\n$ b : p ( a , b )\n",
        "$a: ((((a)))) & (b)\n",
        "$a: a <=> b => c | d & e ^ f\n",
        "$a: True & False\n",
        "$a: 1 & 0 | true & false\n",
        "123 -> 456\n$123: 456\n",
        "a{1} -> b{2}\n$a{1}: b{2} & f(c{3})\n",
        "β -> γ\n$β: γ & !δ\n",
        "$a: f(a, g(b, c)) => !h(i(j(k)))\n",
        // CRLF line ends: positions stay exact, the printing uses LF.
        "a -> b\r\n$b: a\r\n",
        // A byte-order mark is removed (defect D2 of the shared layer).
        "\u{feff}a -> b\n$b: a\n",
    ];
    for source in sources {
        check_round_trip(source);
    }
}

#[test]
fn round_trip_of_a_model_built_by_editing() {
    let mut model = AeonModel::new();
    let a: VariableName = "a".parse().unwrap();
    let b: VariableName = "b".parse().unwrap();
    let c: VariableName = "c".parse().unwrap();
    model
        .add_regulation(Regulation::new(a.clone(), b.clone(), Sign::Positive))
        .unwrap();
    model
        .add_regulation(Regulation::unobservable(
            b.clone(),
            c.clone(),
            Sign::Negative,
        ))
        .unwrap();
    model
        .add_update_function(UpdateFunction::new(
            a.clone(),
            Expression::infix(id("b"), "&", Expression::prefix("!", id("c"))),
        ))
        .unwrap();
    model
        .add_update_function(UpdateFunction::new(b.clone(), id("a")))
        .unwrap();
    model.add_comment(" built by hand").unwrap();
    model.add_annotation(
        Annotation::new(vec!["note".to_owned()], "a colon: value".to_owned()).unwrap(),
    );

    let printed = model.to_string();
    assert_eq!(
        printed,
        "\
a -> b
b -|? c
$a: b & !c
$b: a
# built by hand
#!note:#`a colon: value`#
"
    );
    let again = AeonModel::parse(&printed)
        .expect("still valid")
        .into_value();
    assert_eq!(again, model);
}

#[test]
fn round_trip_keeps_the_file_order() {
    // Comments and annotations sit between the lines they interrupt; the element order of the
    // model — and so the printing — keeps them there.
    let source = "a -> b\n# one\n$b: a\n#! key : value\n# two\nb -> a\n";
    check_round_trip(source);
    let model = AeonModel::parse(source).expect("valid").into_value();
    let printed = model.to_string();
    let lines: Vec<_> = printed.lines().collect();
    assert_eq!(lines.len(), 6);
    assert_eq!(lines[1], "# one");
    assert_eq!(lines[4], "# two");
}
